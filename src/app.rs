//! Здесь живёт состояние окна, а внешний вид вынесен в app/ui.rs.
//! Все клики и сочетания клавиш приводят к одной и той же команде Cmd.
mod playroom;
mod store;
mod ui;
mod widgets;
use crate::{
    audio::Recorder,
    download,
    editor::Editor,
    gigaam,
    player::Player,
    themes::{Colors, THEMES},
    worker::*,
};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
/// Общий код для перехода со старого флага Graphite и новых имён тем.
fn preferred_theme(prefs: &Value) -> usize {
    let fallback = if prefs["graphite"] == true { 1 } else { 0 };
    prefs["theme"]
        .as_str()
        .and_then(|name| THEMES.iter().position(|t| t.name == name))
        .unwrap_or(fallback)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Text,
    Timeline,
    Compare,
    Bench,
    History,
    Models,
    Arcade,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cmd {
    Open,
    Demo,
    Mic,
    Run,
    Cancel,
    Copy,
    Save,
    Srt,
    Wav,
    Unload,
    Report,
    Panel,
    Themes,
    ApplyTheme(usize),
    Palette,
    Close,
    Min,
    Max,
    Page(Page),
    Game(playroom::PlayCmd),
    Model(Mode),
    Lang(&'static str),
    Threads(usize),
    Beam(usize),
    Result(usize),
    CompareNow,
    Source(download::Source),
    Install(&'static str),
    Confirm(&'static str),
    Dismiss,
    ForgetFile,
    Play,
    Seek(usize),
    Restore(usize),
    Clear,
    ConfirmClear,
    ConfirmClose,
    Folder,
}

/// Всё, что относится к текущему окну. Готовые записи хранятся только в ОЗУ.
/// В журнале не более 8 сеансов, крупные записи освобождаем раньше.
pub struct Studio {
    focus: FocusHandle,
    editor: Entity<Editor>,
    page: Page,
    panel: bool,
    narrow_panel: bool,
    theme: usize,
    menu: bool,
    query: String,
    themes_only: bool,
    cursor: usize,
    scroll: ScrollHandle,
    mode: Mode,
    language: &'static str,
    threads: usize,
    beam: usize,
    history: Vec<Entry>,
    cache: crate::cache::Cache,
    next_id: usize,
    mic_notice: Option<String>,
    selected: usize,
    result: usize,
    status: String,
    progress: Option<Arc<AtomicUsize>>,
    recorder: Option<Recorder>,
    started: Instant,
    levels: Vec<f32>,
    player: Option<Player>,
    position: f32,
    source: download::Source,
    ticket: Option<&'static str>,
    // До подтверждения загрузки выбранный режим и язык остаются рабочими.
    pending_pair: bool,
    pending_file: Option<PathBuf>,
    transfer: Option<store::Transfer>,
    ticker_running: bool,
    stats: Value,
    demo_present: bool,
    arcade: crate::arcade::Arcade,
    arcade_clock: bool,
    preview: Option<(usize, String, bool)>,
}
impl Studio {
    pub fn new(arg: Option<std::ffi::OsString>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let dir = crate::root();
        let read = |name: &str| {
            fs::read(dir.join(name))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or_default()
        };
        let prefs = read("settings.json");
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        // Alt+F4 и собственный крестик проходят одну и ту же проверку правок.
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| {
            let _ = weak.update(cx, |studio, cx| studio.handle(Cmd::Close, w, cx));
            false
        });
        let mut s = Self {
            arcade: Default::default(),
            arcade_clock: false,
            preview: None,
            themes_only: false,
            cursor: 0,
            scroll: ScrollHandle::new(),
            source: download::Source::HuggingFace,
            ticket: None,
            pending_pair: false,
            pending_file: None,
            transfer: None,
            ticker_running: false,
            editor: cx.new(Editor::new),
            focus,
            page: Page::Text,
            panel: prefs["panel"] != false,
            narrow_panel: false,
            theme: preferred_theme(&prefs),
            menu: false,
            query: String::new(),
            mode: match prefs["mode"].as_str() {
                Some("INT4") => Mode::Quick,
                Some("A/B") => Mode::Both,
                _ => Mode::Full,
            },
            language: match prefs["language"].as_str() {
                Some("en") => "en",
                Some("uk") => "uk",
                _ => "ru",
            },
            beam: match prefs["beam"].as_u64() {
                Some(1) => 1,
                Some(8) => 8,
                _ => 4,
            },
            threads: match prefs["threads"].as_u64() {
                Some(1) => 1,
                Some(2) => 2,
                Some(6) => 6,
                _ => 4,
            },
            history: vec![],
            cache: Default::default(),
            next_id: 0,
            mic_notice: None,
            selected: 0,
            result: 0,
            status: "Готово к работе".into(),
            progress: None,
            recorder: None,
            started: Instant::now(),
            levels: vec![],
            player: None,
            position: 0.,
            stats: read("results/summary.json"),
            demo_present: dir.join("bench/fleurs/0007.wav").is_file(),
        };
        if let Some(id) = prefs["external"].as_str() {
            let found = download::CATALOG
                .iter()
                .map(|m| m.id)
                .chain(gigaam::GIGA.iter().map(|x| x.0))
                .find(|&key| key == id);
            if let Some(key) = found
                && store::installed(key)
            {
                s.mode = Mode::Extra(key);
                let langs = languages(s.mode);
                s.language = langs
                    .iter()
                    .copied()
                    .find(|&l| Some(l) == prefs["language"].as_str())
                    .unwrap_or(langs[0]);
            }
        }
        // При первом запуске предлагаем выбрать пакет. Сеть не нужна
        // даже для открытия каталога. Пустую папку не создаём заранее.
        if !store::available(s.mode) {
            if let Some(mode) = store::first_available() {
                s.mode = mode;
                if !languages(mode).contains(&s.language) {
                    s.language = languages(mode)[0];
                }
            } else {
                s.mode = Mode::Quick;
                s.page = Page::Models;
                s.status = "Выберите и скачайте модель, чтобы начать".into();
            }
        }
        widgets::set_window_icon(w, s.theme);
        cx.observe_window_activation(w, |s, w, cx| {
            if !w.is_window_active() && s.page == Page::Arcade && s.arcade.ticking() {
                s.arcade.paused = true;
                cx.notify();
            }
        })
        .detach();
        // Редактор сам перерисовывает текст. Родителю тоже нужен сигнал,
        // чтобы обновить счётчик символов и доступность копирования.
        cx.observe(&s.editor, |_, _, cx| cx.notify()).detach();
        if let Some(arg) = arg {
            if arg == "--demo" {
                s.mode = Mode::Both;
                s.demo(cx);
            } else if arg == "--benchmark" && !s.stats["fleurs"].is_null() {
                s.page = Page::Bench
            } else if arg == "--arcade" {
                s.page = Page::Arcade
            } else if arg == "--models" {
                s.page = Page::Models
            } else if arg.to_string_lossy().starts_with("--") {
                s.status = "Неизвестная или недоступная команда".into();
            } else {
                s.start(Input::File(arg.into()), cx);
            }
        }
        s
    }
    /// Стрелки в палитре дают временный предпросмотр. Только Enter или
    /// клик записывает выбранную тему в настройки. Esc ничего не меняет.
    fn colors(&self) -> Colors {
        if self.menu
            && let Some((Cmd::ApplyTheme(index), _, _)) = self.commands().get(self.cursor)
        {
            return THEMES[*index];
        }
        THEMES[self.theme]
    }
    fn has_demo(&self) -> bool {
        self.demo_present
    }
    fn model_ready(&mut self, requested: Mode, cx: &mut Context<Self>) -> bool {
        if store::available(requested) {
            return true;
        }
        self.page = Page::Models;
        self.pending_pair = requested == Mode::Both;
        self.ticket = Some(if self.pending_pair && store::installed(download::FP32) {
            download::INT4
        } else {
            store::model_id(requested)
        });
        self.status = "Сначала установите выбранную модель".into();
        cx.notify();
        false
    }
    fn busy(&self) -> bool {
        self.progress.is_some() || self.recorder.is_some()
    }
    fn active(&self) -> Option<&Entry> {
        self.history.get(self.selected)
    }
    fn rec(&self) -> Option<&Recognition> {
        self.active()?.results.get(self.result)
    }
    fn preferences(&mut self) {
        let data = json!({"panel":self.panel,"theme":THEMES[self.theme].name,"mode":self.mode.label(),"external":if let Mode::Extra(id)=self.mode{Some(id)}else{None},"language":self.language,"threads":self.threads,"beam":self.beam});
        if fs::write(crate::root().join("settings.json"), data.to_string()).is_err() {
            self.status = "Не удалось сохранить настройки темы и модели".into();
        }
    }
    fn demo(&mut self, cx: &mut Context<Self>) {
        if !self.has_demo() {
            self.status = "Пример не установлен. Откройте свою запись.".into();
            cx.notify();
            return;
        }
        // Эталонный отрывок остаётся на диске вместе с тестом. Файл
        // можно открывать снова после изменения ширины поиска или модели.
        if !languages(self.mode).contains(&"ru") {
            self.mode = Mode::Full;
        }
        self.language = "ru";
        self.start(Input::File(crate::root().join("bench/fleurs/0007.wav")), cx)
    }
    fn stop_sound(&mut self) {
        self.player = None;
        self.position = 0.;
    }
    fn remember(&mut self, cx: &App) {
        if let Some(clip) = self.history.get_mut(self.selected) {
            let text = self.editor.read(cx).text();
            clip.chosen = self.result;
            let row = &mut clip.results[self.result];
            row.edited = (text != row.text.text).then(|| text.to_string());
        }
    }
    fn restore(&mut self, index: usize, cx: &mut Context<Self>) {
        self.remember(cx);
        if index >= self.history.len() {
            return;
        }
        self.selected = index;
        let clip = &self.history[index];
        self.result = clip.chosen;
        let value = clip.results[self.result].display().to_string();
        self.editor.update(cx, |v, cx| v.set_text(value, cx));
        self.page = Page::Text;
    }
    fn start(&mut self, input: Input, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        if !self.model_ready(self.mode, cx) {
            // До установки не читаем содержимое и сохраняем путь только в памяти.
            if let Input::File(path) = input {
                self.pending_file = Some(path);
            }
            return;
        }
        self.pending_file = None;
        self.narrow_panel = false;
        self.preview = None;
        self.stop_sound();
        self.ticket = None;
        let progress = Arc::new(AtomicUsize::new(0));
        self.status = "Подготовка звука и модели…".into();
        self.progress = Some(progress.clone());
        self.started = Instant::now();
        self.next_id += 1;
        let mut cache = std::mem::take(&mut self.cache);
        let job = Job {
            id: self.next_id,
            input,
            mode: self.mode,
            lang: self.language,
            beam: self.beam,
            threads: self.threads,
            status: progress.clone(),
        };
        self.ticker(cx);
        // Декодер работает вне потока GPUI. Закрытое окно не удерживается задачей.
        let task = cx.background_spawn(async move {
            let outcome = job.run(&mut cache);
            (outcome, cache)
        });
        cx.spawn(async move |this, cx| {
            let (done, cache) = task.await;
            let _ = this.update(cx, |s, cx| {
                s.progress = None;
                s.cache = cache;
                if progress.load(Ordering::Relaxed) == CANCEL {
                    s.status = "Остановлено".into();
                } else {
                    match done {
                        Err(e) => s.status = e,
                        Ok(entry) => {
                            s.remember(cx);
                            s.result = entry.results.len() - 1;
                            let value = entry.results[s.result].text.text.clone();
                            s.page = if entry.results.len() == 2 {
                                Page::Compare
                            } else {
                                Page::Text
                            };
                            s.status = if value.trim().is_empty() {
                                "Речь не найдена. Проверьте язык и громкость.".into()
                            } else {
                                "Распознавание завершено".into()
                            };
                            s.editor.update(cx, |ed, cx| ed.set_text(value, cx));
                            // Только что созданная запись имела пустой результат.
                            // Заменяем заглушку, сохраняя любые уже внесённые правки.
                            if s.history.first().is_some_and(|e| {
                                e.id.checked_add(1) == Some(entry.id)
                                    && e.results[0].label == "Микрофон"
                                    && Arc::ptr_eq(&e.clip.samples, &entry.clip.samples)
                                    && !e.results.iter().any(Recognition::dirty)
                            }) {
                                s.history.remove(0);
                            }
                            s.history.insert(0, entry);
                            s.selected = 0;
                            // 30 минут моно при 16 кГц занимают около 110 МиБ.
                            while s.history.len() > 1
                                && (s.history.len() > 8
                                    || s.history
                                        .iter()
                                        .map(|e| e.clip.samples.len())
                                        .sum::<usize>()
                                        > 28_800_000)
                            {
                                // Никогда не вытесняем несохранённый ручной черновик.
                                if let Some(i) = (1..s.history.len())
                                    .rev()
                                    .find(|&i| !s.history[i].unsaved())
                                {
                                    s.history.remove(i);
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }
                if let Some(msg) = s.mic_notice.take() {
                    s.status = format!("{msg} Сохраните WAV из журнала.");
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    /// Таймер существует только пока что-то движется — в простое нет цикла рендеринга.
    fn ticker(&mut self, cx: &mut Context<Self>) {
        if self.ticker_running {
            return;
        }
        self.ticker_running = true;
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(65))
                    .await;
                if view
                    .update(cx, |s, cx| {
                        if let Some(m) = &s.recorder {
                            s.levels.push(m.level());
                            if s.levels.len() > 148 {
                                s.levels.remove(0);
                            }
                        }
                        if let Some(p) = &s.player {
                            s.position = p.position();
                            if p.finished() {
                                s.stop_sound();
                            }
                        }
                        cx.notify();
                        s.ticker_running = s.busy() || s.player.is_some();
                        s.ticker_running
                    })
                    .unwrap_or(false)
                    == false
                {
                    break;
                }
            }
        })
        .detach();
    }
    fn choose(&self, cx: &mut Context<Self>) {
        let task = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Открыть аудио или видео".into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut items))) = task.await
                && let Some(path) = items.pop()
            {
                let _ = view.update(cx, |s, cx| s.start(Input::File(path), cx));
            }
        })
        .detach();
    }
    /// Выбираем окончательный путь до подтверждения перезаписи. Windows
    /// иногда возвращает имя без расширения. Системный диалог ещё не знает,
    /// что рядом может существовать запись с добавленным нами суффиксом.
    fn save(&mut self, kind: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.active() else { return };
        let run_id = entry.id;
        let index = self.result;
        let ext = match kind {
            Cmd::Srt => "srt",
            Cmd::Wav => "wav",
            _ => "txt",
        };
        let text = match kind {
            Cmd::Srt => self.rec().map(|r| srt(&r.text)).unwrap_or_default(),
            Cmd::Wav => String::new(),
            _ => self.editor.read(cx).text().to_string(),
        };
        if kind != Cmd::Wav && text.trim().is_empty() {
            self.status = "Пока нечего сохранять".into();
            return;
        }
        let mut name = PathBuf::from(&entry.clip.name);
        name.set_extension(ext);
        if kind == Cmd::Wav {
            // Не подставляем исходный WAV как путь нового экспорта.
            name = PathBuf::from(format!(
                "{}-16k.wav",
                name.file_stem().unwrap_or_default().to_string_lossy()
            ));
        }
        let audio = entry.clip.samples.clone();
        let recording = entry.clip.recording.clone();
        let folder = crate::root().join("exports");
        if fs::create_dir_all(&folder).is_err() {
            self.status = "Папка экспорта недоступна".into();
            return;
        }
        let destination = cx.prompt_for_new_path(&folder, name.to_str());
        cx.spawn_in(w, async move |view, cx| {
            let Ok(Ok(Some(mut path))) = destination.await else {
                return;
            };
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            {
                let mut filename = path.into_os_string();
                filename.push(format!(".{ext}"));
                path = PathBuf::from(filename);
            }
            let replace = path.exists();
            if replace {
                let Ok(confirm) = view.update_in(cx, |_, w, cx| {
                    w.prompt(
                        PromptLevel::Warning,
                        "Заменить существующий файл?",
                        Some(&path.display().to_string()),
                        &["Отмена", "Заменить"],
                        cx,
                    )
                }) else {
                    return;
                };
                if !matches!(confirm.await, Ok(1)) {
                    return;
                }
            }
            let Ok(task) = view.update(cx, |_, cx| {
                cx.background_spawn(async move {
                    let result = if kind == Cmd::Wav {
                        crate::exports::write_wav(&path, &audio, replace)
                    } else {
                        crate::exports::write_text(&path, &text, replace)
                    };
                    (result, path, text)
                })
            }) else {
                return;
            };
            let (result, path, text) = task.await;
            let _ = view.update(cx, |s, cx| {
                if result.is_ok() {
                    if kind == Cmd::Wav
                        && let Some(flag) = recording
                    {
                        flag.store(true, Ordering::Relaxed)
                    }
                    if kind == Cmd::Save
                        && let Some(r) = s
                            .history
                            .iter_mut()
                            .find(|e| e.id == run_id)
                            .and_then(|e| e.results.get_mut(index))
                    {
                        r.saved = Some(text);
                    }
                }
                s.status = match result {
                    Ok(()) => format!("Сохранено / {}", path.display()),
                    Err(e) => format!("Ошибка сохранения / {e}"),
                };
                cx.notify()
            });
        })
        .detach();
    }
    fn mic(&mut self, cx: &mut Context<Self>) {
        self.stop_sound();
        if let Some(mic) = self.recorder.take() {
            match mic.stop() {
                Ok((pcm, warning)) => {
                    self.remember(cx);
                    let mut clip = Clip::new("Запись с микрофона".into(), pcm);
                    clip.recording = Some(Arc::new(std::sync::atomic::AtomicBool::new(false)));
                    // Независимый идентификатор нужен даже если пользователь редактирует
                    // пустую запись до завершения фоновой задачи.
                    self.next_id += 1;
                    let id = self.next_id;
                    self.history
                        .insert(0, Entry::recording(id, clip.clone(), self.language));
                    self.selected = 0;
                    self.result = 0;
                    self.editor
                        .update(cx, |v, cx| v.set_text(String::new(), cx));
                    if store::available(self.mode) {
                        self.mic_notice = warning;
                        self.start(Input::Ready(clip), cx);
                    } else {
                        self.status="Модель недоступна. Запись в журнале, сохраните WAV или запустите снова.".into()
                    }
                }
                Err(e) => self.status = e,
            }
        } else {
            match Recorder::start() {
                Ok(r) => {
                    self.page = Page::Text;
                    self.recorder = Some(r);
                    self.levels.clear();
                    self.started = Instant::now();
                    self.status = "Запись с микрофона".into();
                    self.ticker(cx);
                }
                Err(e) => self.status = e,
            }
        }
    }
    fn play(&mut self, pcm: Arc<Vec<f32>>, from: f32, cx: &mut Context<Self>) {
        self.stop_sound();
        match Player::play(pcm, from) {
            Ok(p) => {
                self.player = Some(p);
                self.position = from;
                self.ticker(cx);
            }
            Err(e) => self.status = e,
        }
    }
    fn guard(&mut self, close: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.remember(cx);
        if self.history.iter().any(Entry::unsaved) || self.busy() {
            let q = w.prompt(
                PromptLevel::Warning,
                "Прервать работу и потерять несохранённые изменения?",
                Some("Перед выходом сохраните правки в TXT и нужные записи микрофона в WAV."),
                &["Вернуться", "Продолжить"],
                cx,
            );
            cx.spawn_in(w, async move |view, cx| {
                if let Ok(1) = q.await {
                    let _ = view.update_in(cx, |s, w, cx| {
                        s.handle(
                            if close {
                                Cmd::ConfirmClose
                            } else {
                                Cmd::ConfirmClear
                            },
                            w,
                            cx,
                        )
                    });
                }
            })
            .detach();
        } else {
            self.handle(
                if close {
                    Cmd::ConfirmClose
                } else {
                    Cmd::ConfirmClear
                },
                w,
                cx,
            )
        }
    }
    fn handle(&mut self, c: Cmd, w: &mut Window, cx: &mut Context<Self>) {
        use Cmd::*;
        if self.page == crate::app::Page::Arcade
            && matches!(c, Page(_) | Open | Mic | Demo | Run | Clear | Restore(_))
        {
            self.preview = None;
            if self.arcade.ticking() {
                self.arcade.paused = true
            }
        }
        if !matches!(c, Palette | Themes) {
            self.menu = false;
        }
        if self.busy()
            && !matches!(
                c,
                Cancel
                    | Close
                    | ConfirmClose
                    | Min
                    | Max
                    | Themes
                    | ApplyTheme(_)
                    | Panel
                    | Palette
            )
            && !(c == Mic && self.recorder.is_some())
        {
            return;
        }
        if (matches!(c, Open | Run) || (c == Mic && self.recorder.is_none()))
            && !self.model_ready(self.mode, cx)
        {
            return;
        }
        match c {
            Game(command) => self.game_cmd(command, cx),
            Open => self.choose(cx),
            Demo => self.demo(cx),
            Mic => self.mic(cx),
            Cancel => {
                if let Some(token) = &self.progress {
                    token.store(CANCEL, Ordering::Relaxed);
                    self.status = "Завершаю обработку…".into();
                }
            }
            Run => {
                if let Some(path) = self.pending_file.take() {
                    self.start(Input::File(path), cx)
                } else if let Some(e) = self.active() {
                    self.start(Input::Ready(e.clip.clone()), cx)
                } else {
                    self.choose(cx)
                }
            }
            Copy => {
                let text = self.editor.read(cx).text().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status = "Текст скопирован".into();
                }
            }
            Save | Srt | Wav => self.save(c, w, cx),
            Unload => {
                let old = std::mem::take(&mut self.cache);
                cx.background_spawn(async move { drop(old) }).detach();
                self.status = "Модели выгружены из памяти".into();
            }
            Report => {
                let path = crate::root().join("results/Benchmark.html");
                if path.exists() {
                    cx.open_with_system(&path)
                } else {
                    self.status = "Отчёт не найден в results".into();
                }
            }
            Folder => {
                let root = crate::root();
                let src = root.join("source/Cargo.toml");
                if src.is_file() {
                    cx.reveal_path(&src)
                } else if root.join("Cargo.toml").is_file() {
                    cx.reveal_path(&root.join("Cargo.toml"))
                } else {
                    cx.open_url("https://github.com/Gazyava-Technologies-LTD/teleGaz");
                }
            }
            Panel => {
                if f32::from(w.viewport_size().width) < 765. {
                    self.narrow_panel = !self.narrow_panel;
                } else {
                    self.panel = !self.panel
                }
            }
            ApplyTheme(index) => {
                if index < THEMES.len() {
                    self.theme = index;
                    widgets::set_window_icon(w, index);
                }
            }
            Palette | Themes => {
                self.menu = c == Themes || !self.menu;
                if self.menu && self.arcade.ticking() {
                    self.arcade.paused = true;
                }
                self.query.clear();
                self.themes_only = c == Themes;
                self.cursor = if self.themes_only { self.theme } else { 0 };
                self.scroll = ScrollHandle::new();
                self.focus.focus(w, cx);
            }
            Close | Clear => {
                self.guard(c == Close, w, cx);
                return;
            }
            ConfirmClose => {
                if let Some(token) = &self.progress {
                    token.store(CANCEL, Ordering::Relaxed);
                }
                w.remove_window();
                return;
            }
            Min => w.minimize_window(),
            Max => w.zoom_window(),
            Page(p) => {
                self.stop_sound();
                self.ticket = None;
                self.page = p;
                self.narrow_panel = false;
                self.focus.focus(w, cx);
            }
            Model(m) => {
                if !self.model_ready(m, cx) {
                    return;
                }
                self.pending_pair = false;
                self.mode = m;
                self.ticket = None;
                if !languages(m).contains(&self.language) {
                    self.language = languages(m)[0];
                }
                self.status = format!("Выбрано  {} / {}", m.label(), self.language.to_uppercase());
            }
            Source(source) => {
                self.source = source;
                self.ticket = None;
            }
            Install(id) => {
                if self.ticket != Some(id) {
                    self.pending_pair = false;
                }
                self.ticket = Some(id)
            }
            Confirm(id) => {
                if self.ticket == Some(id) {
                    self.fetch(id, cx);
                }
            }
            Dismiss => {
                self.ticket = None;
                self.pending_pair = false;
                self.status = if store::available(self.mode) {
                    format!("Выбрано  {}", self.mode.label())
                } else {
                    "Выберите модель, чтобы начать".into()
                };
            }
            ForgetFile => self.pending_file = None,
            Lang(l) => self.language = l,
            Threads(n) => self.threads = n,
            Beam(n) => self.beam = n,
            CompareNow => {
                self.handle(Model(Mode::Both), w, cx);
                if self.mode == Mode::Both && self.ticket.is_none() {
                    self.handle(Run, w, cx);
                }
            }
            Result(i) => {
                self.remember(cx);
                if let Some(e) = self.active()
                    && let Some(result) = e.results.get(i)
                {
                    if i != self.result {
                        let text = result.display().to_owned();
                        self.result = i;
                        self.editor.update(cx, |ed, cx| ed.set_text(text, cx));
                    }
                    self.page = crate::app::Page::Text;
                }
            }
            Restore(i) => {
                self.stop_sound();
                self.restore(i, cx);
            }
            Play => {
                if self.player.is_some() {
                    self.player = None;
                } else if let Some(e) = self.active() {
                    self.play(e.clip.samples.clone(), self.position, cx);
                }
            }
            Seek(i) => {
                if let (Some(e), Some(seg)) = (
                    self.active(),
                    self.rec().and_then(|r| r.text.segments.get(i)),
                ) {
                    self.play(e.clip.samples.clone(), seg.start, cx);
                }
            }
            ConfirmClear => {
                self.stop_sound();
                self.editor
                    .update(cx, |ed, cx| ed.set_text(String::new(), cx));
                self.history.clear();
                self.preview = None;
                self.cache = Default::default();
                self.pending_file = None;
                self.page = crate::app::Page::Text;
                self.status = "Журнал сеанса очищен".into();
            }
        }
        if matches!(
            c,
            Model(_) | Lang(_) | Threads(_) | Beam(_) | ApplyTheme(_) | Panel
        ) {
            self.preferences();
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{THEMES, json, preferred_theme};
    #[test]
    fn migrate_settings_and_keep_stable_theme_names() {
        assert_eq!(preferred_theme(&json!({"graphite":true})), 1);
        assert_eq!(preferred_theme(&json!({"theme":"missing"})), 0);
        for (index, t) in THEMES.iter().enumerate() {
            assert_eq!(
                preferred_theme(&json!({"theme":t.name,"graphite":true})),
                index
            );
        }
    }
}
