//! Здесь живёт состояние окна, а внешний вид вынесен в app/ui.rs.
//! Все клики и сочетания клавиш приводят к одной и той же команде Cmd.
mod batch;
mod file_tabs;
mod playroom;
use batch::{AudioTab, TabState};
mod export_ui;
use export_ui::ExportPlan;
mod settings;
mod store;
mod ui;
pub(crate) mod widgets;
use crate::{
    audio::Recorder,
    download,
    editor::Editor,
    gigaam,
    i18n::{tr, tr_format},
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
    Soda,
    Settings,
    About,
    Updates,
    Open,
    SelectTab(usize),
    CloseTab(usize),
    RetryTab(usize),
    NextTab(bool),
    PauseQueue,
    BatchFolder,
    BatchZip,
    CancelExport,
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
    Result(usize),
    CompareNow,
    Source(download::Source),
    Install(&'static str),
    Confirm(&'static str),
    Dismiss,
    ForgetFile,
    Play,
    Seek(usize),
    Clear,
    ConfirmClear,
    ConfirmClose,
    Folder,
}

/// Всё, что относится к текущему окну. Готовые записи хранятся только в ОЗУ.
/// Файлы получают устойчивый ID. Объём декодированного звука регулируется
/// отдельно от числа открытых текстов и не ограничивает размер очереди.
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
    files: Vec<AudioTab>,
    active_id: Option<usize>,
    running_id: Option<usize>,
    paused: bool,
    exporting: bool,
    pending_export: Option<ExportPlan>,
    // Каждой паре (запись, модель) принадлежит свой редактор с историей отмены.
    editors: std::collections::HashMap<(usize, usize), Entity<Editor>>,
    // При повторном запросе звука не проигрываем запоздалый результат.
    sound_request: usize,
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
    transfer: Option<store::Transfer>,
    ticker_running: bool,
    stats: Value,
    demo_present: bool,
    arcade: crate::arcade::Arcade,
    arcade_clock: bool,
    preview: Option<(usize, String, bool)>,
}
impl Studio {
    pub fn new(args: Vec<std::ffi::OsString>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let dir = crate::root();
        let read = |name: &str| {
            fs::read(dir.join(name))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .unwrap_or_default()
        };
        let prefs = read("settings.json");
        // До первого сообщения и создания редактора восстанавливаем язык окна.
        // Ключ language относится только к распознаванию аудио.
        crate::i18n::set_english(prefs["ui_language"].as_str() == Some("en"));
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
            files: vec![],
            active_id: None,
            running_id: None,
            paused: false,
            exporting: false,
            pending_export: None,
            editors: Default::default(),
            sound_request: 0,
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
            selected: usize::MAX,
            result: 0,
            status: tr("Готово к работе", "Ready").into(),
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
                s.status = tr(
                    "Выберите и скачайте модель, чтобы начать",
                    "Choose and download a model to get started",
                )
                .into();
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
        if let Some(arg) = args.first() {
            if matches!(
                arg.to_str(),
                Some("--soda" | "--settings" | "--about" | "--updates")
            ) {
                let cmd = match arg.to_str() {
                    Some("--settings") => Cmd::Settings,
                    Some("--about") => Cmd::About,
                    Some("--updates") => Cmd::Updates,
                    _ => Cmd::Soda,
                };
                let weak = cx.weak_entity();
                w.defer(cx, move |w, cx| {
                    let _ = weak.update(cx, |studio, cx| studio.handle(cmd, w, cx));
                });
            } else if arg == "--demo" {
                s.mode = Mode::Both;
                s.demo(cx);
            } else if arg == "--benchmark" && !s.stats["fleurs"].is_null() {
                s.page = Page::Bench
            } else if arg == "--arcade" {
                s.page = Page::Arcade
            } else if arg == "--models" {
                s.page = Page::Models
            } else if arg.to_string_lossy().starts_with("--") {
                s.status = tr(
                    "Неизвестная или недоступная команда",
                    "Unknown or unavailable command",
                )
                .into();
            } else {
                s.open_files(args.into_iter().map(PathBuf::from).collect(), cx);
            }
        }
        s
    }
    /// Стрелки в палитре дают временный предпросмотр. Только Enter или
    /// клик записывает выбранную тему в настройки. Esc ничего не меняет.
    pub(crate) fn theme_index(&self) -> usize {
        self.theme
    }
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
        self.status = tr(
            "Сначала установите выбранную модель",
            "Install the selected model first",
        )
        .into();
        cx.notify();
        false
    }
    fn busy(&self) -> bool {
        self.progress.is_some() || self.recorder.is_some()
    }
    fn active(&self) -> Option<&Entry> {
        self.history
            .get(self.selected)
            .filter(|e| self.active_id == Some(e.id))
    }
    fn rec(&self) -> Option<&Recognition> {
        self.active()?.results.get(self.result)
    }
    fn preferences(&mut self) {
        let data = json!({
            "ui_language": tr("ru", "en"),
            "panel": self.panel,
            "theme": THEMES[self.theme].name,
            "mode": self.mode.label(),
            "external": if let Mode::Extra(id) = self.mode { Some(id) } else { None },
            "language": self.language,
            "threads": self.threads,
            "beam": self.beam,
        });
        if fs::write(crate::root().join("settings.json"), data.to_string()).is_err() {
            self.status = tr("Не удалось сохранить настройки", "Could not save settings").into();
        }
    }
    fn demo(&mut self, cx: &mut Context<Self>) {
        if !self.has_demo() {
            self.status = tr(
                "Пример не установлен. Откройте свою запись.",
                "The sample is missing. Open your own recording.",
            )
            .into();
            cx.notify();
            return;
        }
        // Эталонный отрывок остаётся на диске вместе с тестом. Файл
        // можно открывать снова после изменения ширины поиска или модели.
        if !languages(self.mode).contains(&"ru") {
            self.mode = Mode::Full;
        }
        self.language = "ru";
        self.open_files(vec![crate::root().join("bench/fleurs/0007.wav")], cx)
    }
    fn stop_sound(&mut self) {
        self.sound_request = self.sound_request.wrapping_add(1);
        self.player = None;
        self.position = 0.;
    }
    fn remember(&mut self, cx: &App) {
        if let Some(clip) = self.history.get_mut(self.selected)
            && self.active_id == Some(clip.id)
            && self.result < clip.results.len()
        {
            let text = self.editor.read(cx).text();
            clip.chosen = self.result;
            let row = &mut clip.results[self.result];
            row.edited = (text != row.text.text).then(|| text.to_string());
        }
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
            multiple: true,
            prompt: Some(tr("Открыть аудио или видео", "Open audio or video").into()),
        });
        cx.spawn(async move |view, cx| {
            if let Ok(Ok(Some(items))) = task.await {
                let _ = view.update(cx, |s, cx| s.open_files(items, cx));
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
            self.status = tr("Пока нечего сохранять", "Nothing to save yet").into();
            return;
        }
        let mut name = PathBuf::from(entry.clip.display_name());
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
        let origin = self
            .files
            .iter()
            .find(|f| f.id == run_id)
            .and_then(|f| f.path.clone());
        let folder = crate::root().join("exports");
        if fs::create_dir_all(&folder).is_err() {
            self.status = tr("Папка экспорта недоступна", "Export folder unavailable").into();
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
                        tr("Заменить существующий файл?", "Replace the existing file?"),
                        Some(&path.display().to_string()),
                        &[tr("Отмена", "Cancel"), tr("Заменить", "Replace")],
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
                        if audio.is_empty() {
                            origin
                                .as_deref()
                                .ok_or_else(|| {
                                    tr("Звук недоступен", "Audio unavailable").to_string()
                                })
                                .and_then(|p| crate::audio::load(p, || true))
                                .and_then(|pcm| crate::exports::write_wav(&path, &pcm, replace))
                        } else {
                            crate::exports::write_wav(&path, &audio, replace)
                        }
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
                    Ok(()) => tr_format!("Сохранено / {}", "Saved / {}", path.display()),
                    Err(e) => tr_format!("Ошибка сохранения / {e}", "Could not save / {e}"),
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
                    let mut clip =
                        Clip::new(tr("Запись с микрофона", "Microphone recording").into(), pcm);
                    clip.recording = Some(Arc::new(std::sync::atomic::AtomicBool::new(false)));
                    self.mic_notice = warning;
                    self.add_recording(clip, cx);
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
                    self.status = tr("Запись с микрофона", "Microphone recording").into();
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
        if self.exporting {
            self.status = tr(
                "Дождитесь сохранения файлов",
                "Wait for the files to finish saving",
            )
            .into();
            cx.notify();
            return;
        }
        if self.history.iter().any(Entry::unsaved)
            || self.busy()
            || self.pending_export.is_some()
            || self
                .files
                .iter()
                .any(|f| matches!(f.state, TabState::Queued))
        {
            let q = w.prompt(
                PromptLevel::Warning,
                tr("Прервать работу и потерять несохранённые изменения?", "Stop and discard unsaved changes?"),
                Some(tr("Несохранённые правки, очередь и запланированный экспорт будут потеряны. Сохраните нужные записи микрофона в WAV.", "You’ll lose unsaved edits, queued files and the scheduled export. Save any microphone recordings you want to keep as WAV files.")),
                &[tr("Вернуться", "Go back"), tr("Продолжить", "Continue")],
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
            && matches!(
                c,
                Page(_) | Open | Mic | Demo | Run | Clear | NextTab(_) | SelectTab(_)
            )
        {
            self.preview = None;
            if self.arcade.ticking() {
                self.arcade.paused = true
            }
        }
        if !matches!(c, Palette | Themes) {
            self.menu = false;
        }
        if !self.allowed(c) {
            return;
        }
        if matches!(
            c,
            SelectTab(_) | CloseTab(_) | NextTab(_) | Result(_) | RetryTab(_)
        ) {
            self.focus.focus(w, cx);
        }
        if (c == Mic && self.recorder.is_none()) && !self.model_ready(self.mode, cx) {
            return;
        }
        match c {
            Settings | About | Updates => self.open_settings(c, w, cx),
            Soda => {
                let owner = cx.weak_entity();
                let theme = self.theme;
                cx.defer(move |cx| crate::soda::open(owner, theme, cx));
            }
            Game(command) => self.game_cmd(command, cx),
            Open => {
                self.focus.focus(w, cx);
                self.choose(cx)
            }
            SelectTab(id) => self.select_tab(id, cx),
            CloseTab(id) => self.close_tab(id, w, cx),
            RetryTab(id) => self.retry_tab(id, cx),
            NextTab(backwards) => self.cycle_tab(backwards, cx),
            PauseQueue => {
                self.paused = !self.paused;
                if self.paused {
                    self.status = tr(
                        "Очередь остановится после текущего файла",
                        "The queue will pause after the current file",
                    )
                    .into()
                } else {
                    self.advance(cx)
                }
            }
            BatchFolder | BatchZip => self.choose_export(c == BatchZip, w, cx),
            CancelExport => self.cancel_export(),
            Demo => self.demo(cx),
            Mic => self.mic(cx),
            Cancel => {
                if let Some(token) = &self.progress {
                    token.store(CANCEL, Ordering::Relaxed);
                    self.status = tr("Завершаю обработку…", "Finishing…").into();
                }
            }
            Run => {
                self.focus.focus(w, cx);
                self.run_active(cx)
            }
            Copy => {
                let text = self.editor.read(cx).text().to_string();
                if !text.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    self.status = tr("Текст скопирован", "Text copied").into();
                }
            }
            Save | Srt | Wav => self.save(c, w, cx),
            Unload => {
                let old = std::mem::take(&mut self.cache);
                cx.background_spawn(async move { drop(old) }).detach();
                self.status =
                    tr("Модели выгружены из памяти", "Models unloaded from memory").into();
            }
            Report => {
                let path = crate::root().join("results/Benchmark.html");
                if path.exists() {
                    cx.open_with_system(&path)
                } else {
                    self.status =
                        tr("Отчёт не найден в results", "No report found in results").into();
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
                if self.exporting {
                    self.status = tr(
                        "Дождитесь сохранения файлов",
                        "Wait for the files to finish saving",
                    )
                    .into();
                    cx.notify();
                    return;
                }
                if let Some(token) = &self.progress {
                    token.store(CANCEL, Ordering::Relaxed);
                }
                // Главная студия владеет служебными окнами. После подтверждения
                // выхода не оставляем игру или настройки без владельца.
                w.remove_window();
                cx.defer(|cx| cx.quit());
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
                self.status = tr_format!(
                    "Выбрано  {} / {}",
                    "Selected  {} / {}",
                    m.label(),
                    self.language.to_uppercase()
                );
                self.advance(cx);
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
                    tr_format!("Выбрано  {}", "Selected  {}", self.mode.label())
                } else {
                    tr(
                        "Выберите модель, чтобы начать",
                        "Choose a model to get started",
                    )
                    .into()
                };
            }
            ForgetFile => self.forget_waiting(cx),
            Lang(l) => self.language = l,
            CompareNow => {
                self.handle(Model(Mode::Both), w, cx);
                if self.mode == Mode::Both && self.ticket.is_none() {
                    self.handle(Run, w, cx);
                }
            }
            Result(i) => {
                self.remember(cx);
                if let Some(entry) = self.history.get_mut(self.selected)
                    && i < entry.results.len()
                {
                    entry.chosen = i;
                    let id = entry.id;
                    self.bind_editor(id, cx);
                    self.page = crate::app::Page::Text;
                }
            }
            Play => {
                if self.player.is_some() {
                    self.player = None;
                } else {
                    self.play_active(self.position, cx);
                }
            }
            Seek(i) => {
                if let Some(seg) = self.rec().and_then(|r| r.text.segments.get(i)) {
                    self.play_active(seg.start, cx);
                }
            }
            ConfirmClear => {
                self.stop_sound();
                self.editor = cx.new(Editor::new);
                self.history.clear();
                self.preview = None;
                self.cache = Default::default();
                self.files.clear();
                self.editors.clear();
                self.active_id = None;
                self.selected = usize::MAX;
                self.paused = false;
                self.pending_export = None;
                self.page = crate::app::Page::Text;
                self.status = tr("Журнал сеанса очищен", "Session history cleared").into();
            }
        }
        if matches!(c, Model(_) | Lang(_) | ApplyTheme(_) | Panel) {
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
