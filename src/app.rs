//! Здесь живёт состояние окна, а внешний вид вынесен в app/ui.rs.
//! Все клики и сочетания клавиш приводят к одной и той же команде Cmd.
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
    Report,
    Panel,
    Themes,
    ApplyTheme(usize),
    Palette,
    Close,
    Min,
    Max,
    Page(Page),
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
        // Редактор сам перерисовывает текст. Родителю тоже нужен сигнал,
        // чтобы обновить счётчик символов и доступность копирования.
        cx.observe(&s.editor, |_, _, cx| cx.notify()).detach();
        if let Some(arg) = arg {
            if arg == "--demo" {
                s.mode = Mode::Both;
                s.demo(cx);
            } else if arg == "--benchmark" && !s.stats["fleurs"].is_null() {
                s.page = Page::Bench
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
        self.stop_sound();
        self.ticket = None;
        let progress = Arc::new(AtomicUsize::new(0));
        self.status = "Подготовка звука и модели…".into();
        self.progress = Some(progress.clone());
        self.started = Instant::now();
        let job = Job {
            input,
            mode: self.mode,
            lang: self.language,
            beam: self.beam,
            threads: self.threads,
            status: progress.clone(),
        };
        self.ticker(cx);
        // Декодер работает вне потока GPUI. Закрытое окно не удерживается задачей.
        let task = cx.background_spawn(async move { job.run() });
        cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |s, cx| {
                s.progress = None;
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
                                    .find(|&i| !s.history[i].results.iter().any(Recognition::dirty))
                                {
                                    s.history.remove(i);
                                } else {
                                    break;
                                }
                            }
                        }
                    }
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
    fn save(&mut self, subtitles: bool, cx: &mut Context<Self>) {
        let value = if subtitles {
            self.rec().map(|r| srt(&r.text)).unwrap_or_default()
        } else {
            self.editor.read(cx).text().to_string()
        };
        if value.trim().is_empty() {
            self.status = "Пока нечего сохранять".into();
            return;
        }
        let mut name = PathBuf::from(self.active().map_or("teleGaz", |e| &e.clip.name));
        let ext = if subtitles { "srt" } else { "txt" };
        name.set_extension(ext);
        let audio = self.active().map(|e| e.clip.samples.clone());
        let index = self.result;
        let destination = cx.prompt_for_new_path(&crate::root(), name.to_str());
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(mut path))) = destination.await {
                if path.extension().is_none() {
                    path.set_extension(ext);
                }
                let result = fs::write(&path, &value);
                let _ = view.update(cx, |s, cx| {
                    if result.is_ok()
                        && !subtitles
                        && let Some(data) = audio
                        && let Some(e) = s
                            .history
                            .iter_mut()
                            .find(|e| Arc::ptr_eq(&e.clip.samples, &data))
                        && let Some(r) = e.results.get_mut(index)
                    {
                        r.saved = Some(value);
                    }
                    s.status = match result {
                        Ok(()) => format!("Сохранено / {}", path.display()),
                        Err(e) => format!("Ошибка сохранения / {e}"),
                    };
                    cx.notify()
                });
            }
        })
        .detach();
    }
    fn mic(&mut self, cx: &mut Context<Self>) {
        self.stop_sound();
        if let Some(mic) = self.recorder.take() {
            match mic.stop() {
                Ok(pcm) => self.start(
                    Input::Ready(Clip::new("Запись с микрофона".into(), pcm)),
                    cx,
                ),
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
        if self
            .history
            .iter()
            .any(|e| e.results.iter().any(Recognition::dirty))
            || self.busy()
        {
            let q = w.prompt(
                PromptLevel::Warning,
                "Прервать работу и потерять несохранённые изменения?",
                Some("Можно вернуться к расшифровке и сохранить её в TXT."),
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
            Save | Srt => self.save(c == Srt, cx),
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
            Panel => self.panel = !self.panel,
            ApplyTheme(index) => {
                if index < THEMES.len() {
                    self.theme = index;
                    widgets::set_window_icon(w, index);
                }
            }
            Palette | Themes => {
                self.menu = c == Themes || !self.menu;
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
