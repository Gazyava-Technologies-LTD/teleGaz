//! Отрисовка виджета. Заголовок перетаскивается, рабочая часть и правая
//! панель прокручиваются независимо. Нижняя строка остаётся на экране.
use super::{widgets::*, *};
use Cmd::{
    ApplyTheme, Cancel, Close, Copy, Demo, Folder, Lang, Max, Mic, Min, Model, Open, Palette,
    Panel, Play, Report, Run, Save, Seek, Srt, Themes,
};
/// Строим список в момент открытия палитры, чтобы поиск учитывал текущий
/// язык. Массив остаётся на стеке, порядок сочетаний клавиш не меняется.
fn menu_rows() -> impl Iterator<Item = (Cmd, &'static str, &'static str)> {
    [
        (
            Cmd::Page(Page::Models),
            tr("Каталог моделей", "Model catalog"),
            "",
        ),
        (Cmd::Settings, tr("Настройки", "Settings"), "Ctrl ,"),
        (Cmd::About, tr("О программе", "About teleGaz"), "F1"),
        (
            Cmd::Updates,
            tr("Проверить обновления", "Check for updates"),
            "",
        ),
        (Cmd::Soda, tr("Газировка 3D", "Soda 3D"), "Ctrl Shift G"),
        (Themes, tr("Выбрать тему", "Choose theme"), "Ctrl T"),
        (
            Cmd::Page(Page::Arcade),
            tr("Аркада / 42 игры", "Arcade / 42 games"),
            "Ctrl G",
        ),
        (Open, tr("Открыть файлы", "Open files"), "Ctrl O"),
        (
            Cmd::NextTab(false),
            tr("Следующая вкладка", "Next tab"),
            "Ctrl Tab",
        ),
        (
            Cmd::NextTab(true),
            tr("Предыдущая вкладка", "Previous tab"),
            "Ctrl Shift Tab",
        ),
        (
            Cmd::BatchFolder,
            tr("Все тексты в папку", "Export all transcripts to a folder"),
            "Ctrl Shift E",
        ),
        (
            Cmd::BatchZip,
            tr("Все тексты в ZIP", "Export all transcripts to ZIP"),
            "Ctrl Alt E",
        ),
        (
            Cmd::CancelExport,
            tr("Отменить отложенный экспорт", "Cancel scheduled export"),
            "",
        ),
        (
            Cmd::PauseQueue,
            tr("Пауза или продолжение очереди", "Pause or resume queue"),
            "",
        ),
        (
            Mic,
            tr("Начать или завершить запись", "Start or stop recording"),
            "Ctrl R",
        ),
        (
            Demo,
            tr("Распознать тестовую фразу", "Transcribe sample"),
            "",
        ),
        (
            Run,
            tr(
                "Повторить с текущими настройками",
                "Run again with current settings",
            ),
            "Ctrl Enter",
        ),
        (Copy, tr("Скопировать текст", "Copy text"), ""),
        (Save, tr("Сохранить текст", "Save text"), "Ctrl S"),
        (
            Srt,
            tr("Экспортировать субтитры SRT", "Export SRT subtitles"),
            "",
        ),
        (
            Cmd::Wav,
            tr("Сохранить звук в WAV", "Save audio as WAV"),
            "Ctrl Shift S",
        ),
        (
            Cmd::Unload,
            tr("Выгрузить модели из памяти", "Unload models from memory"),
            "",
        ),
        (
            Cmd::Page(Page::History),
            tr("Журнал файлов и очередь", "File history and queue"),
            "Ctrl H",
        ),
        (
            Cmd::Page(Page::Bench),
            tr("Показать бенчмарк", "Show benchmark"),
            "",
        ),
        (
            Panel,
            tr("Показать или скрыть панель", "Toggle sidebar"),
            "Ctrl B",
        ),
        (Folder, tr("Показать исходный код", "View source code"), ""),
    ]
    .into_iter()
}

impl Studio {
    fn chrome(&self, queue_visible: bool, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        row(32.)
            .bg(rgb(t.chrome))
            .border_b_1()
            .border_color(rgb(t.line))
            .px(px(4.))
            .child(
                row(31.)
                    .pl(px(5.))
                    .gap(px(8.))
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .window_control_area(WindowControlArea::Drag)
                    .child(logo(t, 19.))
                    .child(mono("teleGaz", 14.).font_weight(FontWeight::SEMIBOLD))
                    .when(self.recorder.is_some(), |d| {
                        d.child(mono(tr("Запись", "Recording"), 12.).text_color(rgb(CORAL)))
                    }),
            )
            .child(
                self.button(
                    "title",
                    Palette,
                    tr("Все команды / Ctrl+K", "All commands / Ctrl+K"),
                    cx,
                )
                .px(px(7.))
                .child(icon("M2 4L6 8L2 12M8 12H14", MUTE, 14.))
                .child(mono("Ctrl K", 11.).text_color(rgb(MUTE))),
            )
            .child(
                self.button(
                    "soda",
                    Cmd::Soda,
                    tr("Газировка 3D / Ctrl+Shift+G", "Soda 3D / Ctrl+Shift+G"),
                    cx,
                )
                .w(px(32.))
                .child(icon(crate::soda::CUP, t.accent, 16.)),
            )
            .child(self.tool(
                Cmd::Settings,
                "M1 4H5M8 4H15M1 12H9M12 12H15M5 2H8V6H5ZM9 10H12V14H9Z",
                tr("Настройки / Ctrl+,", "Settings / Ctrl+,"),
                cx,
            ))
            // С открытыми файлами эта команда уже есть рядом со счётчиком
            // очереди. В каталоге и Аркаде оставляем переход в заголовке.
            .when(!queue_visible, |d| {
                d.child(self.tool(
                    Cmd::Page(Page::History),
                    HISTORY,
                    tr(
                        "Все файлы и очередь / Ctrl+H",
                        "All files and queue / Ctrl+H",
                    ),
                    cx,
                ))
            })
            .child(
                self.button(
                    "themes",
                    Themes,
                    tr("Выбрать тему / Ctrl+T", "Choose theme / Ctrl+T"),
                    cx,
                )
                .w(px(30.))
                .child(icon(THEME, t.accent, 15.)),
            )
            .when(self.page != Page::Arcade, |d| {
                d.child(self.tool(
                    Panel,
                    PANEL,
                    tr("Боковая панель / Ctrl+B", "Sidebar / Ctrl+B"),
                    cx,
                ))
            })
            .child(self.tool(Min, "M3 9H13", tr("Свернуть", "Minimize"), cx))
            .child(self.tool(
                Max,
                "M3 3H13V13H3Z",
                tr("Развернуть или восстановить", "Maximize or restore"),
                cx,
            ))
            .child(self.tool(Close, "M3 3L13 13M13 3L3 13", tr("Закрыть", "Close"), cx))
    }
    fn tabs(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        row(36.)
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .px(px(5.))
            .children(
                [
                    (Page::Text, tr("Текст", "Text"), LINES),
                    (Page::Timeline, tr("По времени", "Timeline"), WAVE),
                    (Page::Compare, tr("Сравнить", "Compare"), VS),
                    (
                        Page::Models,
                        tr("Модели", "Models"),
                        "M1 4L8 1L15 4L8 7ZM1 8L8 11L15 8M1 12L8 15L15 12",
                    ),
                    (Page::Arcade, tr("Аркада", "Arcade"), playroom::PAD),
                    (
                        Page::Bench,
                        tr("Тесты", "Tests"),
                        "M2 2H14V14H2ZM2 6H14M2 10H14M6 6V14",
                    ),
                ]
                .into_iter()
                .filter(|(p, _, _)| *p != Page::Bench || !self.stats["fleurs"].is_null())
                .map(|(p, title, path)| {
                    let active = p == self.page;
                    self.button("tabs", Cmd::Page(p), title, cx)
                        .h(px(35.))
                        .px(px(if wide { 10. } else { 6. }))
                        .border_t_1()
                        .rounded_none()
                        .border_color(rgb(if active { t.accent } else { t.panel }))
                        .when(active, |d| d.bg(rgb(t.bg)))
                        .text_color(rgb(if active { TEXT } else { MUTE }))
                        .when(wide, |d| {
                            d.child(icon(path, if active { t.accent } else { MUTE }, 14.))
                        })
                        .child(title)
                }),
            )
            .child(space())
            .child(self.tool(Copy, COPY, tr("Копировать весь текст", "Copy all text"), cx))
            // В редакторе Ctrl+S уже подписан на кнопке TXT самой вкладки.
            .when(self.page != Page::Text, |d| {
                d.child(self.tool(
                    Save,
                    SAVE,
                    tr("Сохранить текст / Ctrl+S", "Save text / Ctrl+S"),
                    cx,
                ))
            })
    }
    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let heading = |label: &'static str| {
            plain(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(13.))
        };
        let section = || {
            col()
                .p(px(14.))
                .gap(px(9.))
                .border_b_1()
                .border_color(rgb(t.line))
                .flex_shrink_0()
        };
        let metric = |k: &'static str, value: String, c: u32| {
            row(21.)
                .child(dim(k))
                .child(space())
                .child(mono(value, 13.).text_color(rgb(c)))
        };
        let mode = self.mode;
        let codes = languages(mode);
        let mut language_picker = section().child(heading(tr("Язык записи", "Audio language")));
        for chunk in codes.chunks(4) {
            let labels = chunk.iter().map(|c| c.to_uppercase()).collect::<Vec<_>>();
            let items = chunk
                .iter()
                .zip(&labels)
                .map(|(&code, name)| (name.as_str(), Lang(code), code == self.language))
                .collect::<Vec<_>>();
            language_picker = language_picker.child(self.options(&items, cx));
        }
        let mut data = section().gap(px(3.)).child(
            row(28.)
                .child(heading(tr("Текущая вкладка", "Current tab")))
                .child(space())
                .child(icon(GRAPH, t.accent, 14.)),
        );
        if let (Some(e), Some(r)) = (self.active(), self.rec()) {
            let sec = r.text.seconds;
            data = data
                .child(metric(
                    tr("Модель", "Model"),
                    format!("{} / {}", r.display_label(), e.language.to_uppercase()),
                    t.accent,
                ))
                .child(metric(tr("Слов", "Words"), r.text.words.to_string(), TEXT))
                .when_some(r.load, |d, load| {
                    d.child(metric(
                        tr("Загрузка", "Load time"),
                        if load == 0. {
                            tr("Из памяти", "Cached").into()
                        } else {
                            tr_format!("{:.0} мс", "{:.0} ms", load * 1000.)
                        },
                        TEXT,
                    ))
                })
                .child(metric(
                    if r.load.is_some() {
                        tr("Распознавание", "Transcription")
                    } else {
                        tr("Вместе с запуском", "Including startup")
                    },
                    tr_format!("{sec:.2} с", "{sec:.2} s"),
                    TEXT,
                ))
                .child(metric(
                    tr("Скорость", "Speed"),
                    format!("{:.1}×", e.clip.duration() as f64 / sec.max(0.001)),
                    GREEN,
                ));
        } else {
            data = data
                .child(dim(tr("Здесь появятся время", "Processing time and")))
                .child(dim(tr("обработки и скорость.", "speed will appear here.")));
        }
        let inner = col()
            .flex_shrink_0()
            .child(
                section()
                    .child(
                        row(20.)
                            .child(heading(tr("Модель", "Model")))
                            .child(space())
                            .child(
                                mono(
                                    if native(mode) {
                                        "TinyASR"
                                    } else if matches!(
                                        mode,
                                        Mode::Extra("whisper-tiny" | "whisper-base")
                                    ) {
                                        "Whisper"
                                    } else {
                                        "GigaAM"
                                    },
                                    12.,
                                )
                                .text_color(rgb(t.accent)),
                            ),
                    )
                    .child(self.options(
                        &[
                            ("INT4", Model(Mode::Quick), mode == Mode::Quick),
                            ("FP32", Model(Mode::Full), mode == Mode::Full),
                            ("A/B", Model(Mode::Both), mode == Mode::Both),
                        ],
                        cx,
                    ))
                    .child(
                        self.button(
                            "models",
                            Cmd::Page(Page::Models),
                            tr("Открыть каталог моделей", "Open model catalog"),
                            cx,
                        )
                        .w_full()
                        .justify_between()
                        .px(px(3.))
                        .child(
                            dim(match mode {
                                Mode::Quick => tr("Быстрая / 38,3 МБ", "Fast / 38.3 MB"),
                                Mode::Full => {
                                    tr("Полные веса / 253,1 МБ", "Full weights / 253.1 MB")
                                }
                                Mode::Both => {
                                    tr("Две модели на одном файле", "Two models on the same file")
                                }
                                Mode::Extra(id) => {
                                    if native(mode) {
                                        id
                                    } else {
                                        mode.label()
                                    }
                                }
                            })
                            .truncate()
                            .min_w_0(),
                        )
                        .child("›"),
                    ),
            )
            .child(language_picker)
            .when(native(mode), |d| {
                // Общие регуляторы живут в окне настроек. Здесь видны
                // параметры следующего запуска и есть прямой переход к ним.
                d.child(
                    section()
                        .child(heading(tr("Параметры TinyASR", "TinyASR settings")))
                        .child(
                            self.button(
                                "asr-settings",
                                Cmd::Settings,
                                tr(
                                    "Потоки CPU и ширина поиска / Ctrl+,",
                                    "CPU threads and beam width / Ctrl+,",
                                ),
                                cx,
                            )
                            .w_full()
                            .justify_between()
                            .px(px(6.))
                            .bg(rgb(t.tint(12)))
                            .child(mono(
                                tr_format!(
                                    "CPU ×{}  ·  Поиск {}",
                                    "CPU ×{}  ·  Beam {}",
                                    self.threads,
                                    self.beam
                                ),
                                13.,
                            ))
                            .child(plain("›").text_color(rgb(t.accent))),
                        ),
                )
            })
            .when(!native(mode), |d| {
                d.child(
                    section()
                        .child(heading(tr("Внешняя модель", "External model")))
                        .child(dim(
                            if matches!(mode, Mode::Extra("whisper-tiny" | "whisper-base")) {
                                "Candle / CPU"
                            } else {
                                "GigaAM / PyTorch CPU"
                            },
                        )),
                )
            })
            .child(data);
        col()
            .w(px(227.))
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .border_l_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .id("side")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(inner),
            )
    }
    fn wave(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let recording = self.recorder.is_some();
        let header = if recording {
            tr("Запись с микрофона", "Microphone recording")
        } else {
            self.active()
                .map_or(tr("Аудиодорожка", "Audio track"), |e| {
                    e.clip.display_name()
                })
        };
        let duration = if recording {
            self.started.elapsed().as_secs_f32()
        } else {
            self.active().map_or(0., |e| e.clip.duration())
        };
        let values = if recording {
            self.levels.as_slice()
        } else {
            self.active()
                .map_or(&[] as &[f32], |e| e.clip.peaks.as_slice())
        };
        let n = values.len().max(1);
        let played = self.position / duration.max(0.01);
        let bars = row(60.)
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap(px(1.))
            .children(values.iter().enumerate().map(|(i, &v)| {
                let color = if recording || ((i as f32) / (n as f32)) < played {
                    t.accent
                } else {
                    0x75889f
                };
                div()
                    .flex_1()
                    .min_w(px(1.))
                    .h(px((v.sqrt() * 51.).clamp(2., 52.)))
                    .bg(rgb(color))
            }));
        col()
            .px(px(16.))
            .py(px(8.))
            .flex_shrink_0()
            .bg(rgb(t.bg))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                row(24.)
                    .gap(px(8.))
                    .child(icon(WAVE, t.accent, 16.))
                    .child(plain(header.to_string()).truncate().min_w_0())
                    .when(!recording, |d| {
                        d.child(
                            self.button(
                                "export-wave",
                                Cmd::Wav,
                                tr(
                                    "Сохранить звуковую дорожку / Ctrl+Shift+S",
                                    "Save audio track / Ctrl+Shift+S",
                                ),
                                cx,
                            )
                            .text_color(rgb(t.accent))
                            .px(px(6.))
                            .child("WAV"),
                        )
                    })
                    .child(space())
                    .child(
                        mono(
                            if recording {
                                stamp(duration)
                            } else {
                                format!("{} / {}", stamp(played * duration), stamp(duration))
                            },
                            13.,
                        )
                        .text_color(rgb(if recording {
                            CORAL
                        } else {
                            TEXT
                        })),
                    ),
            )
            .child(
                row(60.)
                    .gap(px(12.))
                    .when(!recording, |d| {
                        d.child(
                            self.button(
                                "audio",
                                Play,
                                tr("Воспроизвести или приостановить", "Play or pause"),
                                cx,
                            )
                            .size(px(34.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(t.line))
                            .bg(rgb(t.panel))
                            .child(icon(
                                if self.player.is_some() {
                                    "M5 3V13M11 3V13"
                                } else {
                                    PLAY
                                },
                                TEXT,
                                16.,
                            )),
                        )
                    })
                    .child(bars),
            )
    }
    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        if !store::available(self.mode) {
            return col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(logo(t, 48.))
                .child(
                    plain(tr(
                        "Выберите модель для распознавания",
                        "Select a speech recognition model",
                    ))
                    .text_size(px(20.))
                    .font_weight(FontWeight::SEMIBOLD),
                )
                .child(self.action(
                    "catalog-link",
                    Cmd::Page(Page::Models),
                    tr("Открыть каталог", "Open catalog"),
                    OPEN,
                    "",
                    cx,
                ));
        }
        // Приглашение открыть запись также служит свободной зоной для перетаскивания.
        // Контур из полос — декоративный знак до загрузки файла.
        let line = row(74.)
            .gap(px(3.))
            .justify_center()
            .children((0..63).map(|i| {
                let x = (i as f32 - 31.) / 31.;
                let h = (1. - x * x).powi(3)
                    * (0.35 + 0.65 * ((i as f32 * 1.76).sin()).abs())
                    * (0.62 + 0.38 * (x * 13.).cos().abs());
                div()
                    .w(px(3.))
                    .h(px(8. + h * 60.))
                    .rounded(px(1.5))
                    .bg(rgb(if (22..=40).contains(&i) {
                        t.accent
                    } else {
                        0x72869e
                    }))
                    .opacity(1. - 0.8 * x.abs())
            }));
        col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(line)
            .child(
                plain(tr("Перетащите аудиофайлы", "Drop audio files here"))
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                dim(tr(
                    "Каждый файл откроется в своей вкладке. Сохраните все TXT в папку или ZIP.",
                    "Each file opens in a separate tab. Save all TXT files to a folder or ZIP.",
                ))
                .text_size(px(13.)),
            )
            .child(
                dim("OGG   OPUS   WAV   MP3   FLAC   M4A   MP4")
                    .font_family("Consolas")
                    .text_size(px(13.)),
            )
            .child(
                row(40.)
                    .mt(px(8.))
                    .gap(px(10.))
                    .child(self.action(
                        "drop",
                        Open,
                        tr("Открыть файлы", "Open files"),
                        OPEN,
                        "Ctrl O",
                        cx,
                    ))
                    .when(self.has_demo(), |d| {
                        d.child(
                            self.button(
                                "sample",
                                Demo,
                                tr(
                                    "Распознать русскую фразу из FLEURS",
                                    "Transcribe a Russian sample from FLEURS",
                                ),
                                cx,
                            )
                            .h(px(33.))
                            .px(px(12.))
                            .border_1()
                            .border_color(rgb(t.line))
                            .child(icon(PLAY, t.accent, 13.))
                            .child(tr("Пример", "Sample")),
                        )
                    }),
            )
    }
    fn transcript(&self, cx: &mut Context<Self>) -> Div {
        if self.recorder.is_some() {
            return col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(15.))
                .child(
                    mono(stamp(self.started.elapsed().as_secs_f32()), 36.).text_color(rgb(CORAL)),
                )
                .child(tr(
                    "Говорите и нажмите «Стоп» для расшифровки",
                    "Speak, then press Stop to transcribe",
                ));
        }
        if self.active().is_none() {
            return self.empty(cx);
        }
        let ed = self.editor.read(cx);
        let count = ed.text().chars().count();
        let scroll = ed.scroll_handle();
        col()
            .flex_1()
            .child(
                row(37.)
                    .px(px(16.))
                    .gap(px(9.))
                    .child(dim(tr("Расшифровка", "Transcript")))
                    .when_some(self.rec(), |d, r| {
                        d.child(mono(r.display_label(), 12.).text_color(rgb(self.colors().accent)))
                    })
                    .child(space())
                    .child(
                        mono(tr_format!("{count} зн.", "{count} chars"), 12.).text_color(rgb(MUTE)),
                    )
                    .child(
                        self.button(
                            "save-tab",
                            Save,
                            tr(
                                "Сохранить текст этой вкладки / Ctrl+S",
                                "Save this tab’s text / Ctrl+S",
                            ),
                            cx,
                        )
                        .px(px(6.))
                        .text_color(rgb(self.colors().accent))
                        .child(icon(SAVE, self.colors().accent, 13.))
                        .child("TXT"),
                    ),
            )
            .child(
                div()
                    .id("editor")
                    .track_scroll(&scroll)
                    .flex_1()
                    .min_h_0()
                    .px(px(16.))
                    .pb(px(10.))
                    .overflow_y_scroll()
                    .child(self.editor.clone()),
            )
    }
    fn timeline(&self, cx: &mut Context<Self>) -> Div {
        let Some(r) = self.rec() else {
            return self.empty(cx);
        };
        let t = self.colors();
        let list = col().children(r.text.segments.iter().enumerate().map(|(i, s)| {
            let current =
                self.position >= s.start && self.position < s.end && self.player.is_some();
            self.button(
                "seek",
                Seek(i),
                tr("Воспроизвести с этой фразы", "Play from this phrase"),
                cx,
            )
            .h_auto()
            .w_full()
            .justify_start()
            .gap(px(16.))
            .whitespace_normal()
            .px(px(16.))
            .py(px(10.))
            .border_b_1()
            .border_color(rgb(t.line))
            .when(current, |d| d.bg(rgb(t.select)))
            .child(mono(stamp(s.start), 13.).text_color(rgb(t.accent)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .child(s.text.trim().to_string()),
            )
        }));
        col()
            .flex_1()
            .child(
                row(36.)
                    .px(px(14.))
                    .child(dim(tr(
                        "Исходные фразы / нажмите для прослушивания",
                        "Original phrases / click to play",
                    )))
                    .child(space())
                    .child(
                        self.button(
                            "time",
                            Srt,
                            tr(
                                "Сохранить субтитры без ручных правок",
                                "Save subtitles without manual edits",
                            ),
                            cx,
                        )
                        .px(px(6.))
                        .text_color(rgb(BLUE))
                        .child(tr("Сохранить SRT", "Save SRT")),
                    ),
            )
            .child(
                div()
                    .id(("segments", self.active_id.unwrap_or_default()))
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(list),
            )
    }
    fn comparison(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let Some(entry) = self.active().filter(|e| e.results.len() == 2) else {
            return col()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(11.))
                .child(mono("INT4  ×  FP32", 25.).text_color(rgb(t.accent)))
                .child(tr(
                    "Запустите обе модели на одной записи.",
                    "Run both models on the same recording.",
                ))
                .child(self.action(
                    "pair",
                    Cmd::CompareNow,
                    if self.active().is_some() {
                        tr("Сравнить на этой записи", "Compare on this recording")
                    } else {
                        tr("Выбрать файл для сравнения", "Choose a file to compare")
                    },
                    VS,
                    "",
                    cx,
                ));
        };
        let mut body = div().flex().flex_1().min_h_0();
        for (i, r) in entry.results.iter().enumerate() {
            let color = if i == 0 { BLUE } else { CORAL };
            body = body.child(
                col()
                    .flex_1()
                    .border_color(rgb(t.line))
                    .when(i == 0, |d| d.border_r_1())
                    .child(
                        row(43.)
                            .px(px(14.))
                            .gap(px(8.))
                            .child(mono(r.display_label(), 16.).text_color(rgb(color)))
                            .child(space())
                            .child(mono(
                                tr_format!("{:.0} мс", "{:.0} ms", r.text.seconds * 1000.),
                                13.,
                            )),
                    )
                    .child(
                        div()
                            .id((
                                if i == 0 {
                                    "compare-int4"
                                } else {
                                    "compare-fp32"
                                },
                                entry.id,
                            ))
                            .overflow_y_scroll()
                            .flex_1()
                            .min_h_0()
                            .px(px(14.))
                            .text_size(px(15.))
                            .line_height(px(22.))
                            .child(
                                StyledText::new(if r.text.text.is_empty() {
                                    tr("Речь не найдена", "No speech detected").to_owned()
                                } else {
                                    r.text.text.clone()
                                })
                                .with_highlights(
                                    r.highlight.iter().cloned().map(|range| {
                                        (
                                            range,
                                            HighlightStyle {
                                                color: Some(rgb(color).into()),
                                                font_weight: Some(FontWeight::SEMIBOLD),
                                                ..Default::default()
                                            },
                                        )
                                    }),
                                ),
                            ),
                    )
                    .child(
                        row(46.)
                            .px(px(12.))
                            .child(dim(tr_format!("{} слов", "{} words", r.text.words)))
                            .child(space())
                            .child(
                                self.button(
                                    "pick",
                                    Cmd::Result(i),
                                    tr(
                                        "Выбрать для редактора и экспорта TXT",
                                        "Use in the editor and TXT exports",
                                    ),
                                    cx,
                                )
                                .px(px(7.))
                                .text_color(rgb(color))
                                .when(i == self.result, |d| d.bg(rgb(t.tint(18))))
                                .child(if i == self.result {
                                    tr("Выбран для TXT", "Selected for TXT")
                                } else {
                                    tr("В редактор →", "Use in editor →")
                                }),
                            ),
                    ),
            );
        }
        col().flex_1().child(body)
    }
}

/// Эта таблица видна только там, где пользователь уже провёл тест.
/// На чистой установке оставляем только рабочие вкладки.
impl Studio {
    fn bench(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        if self.stats["fleurs"].is_null() {
            return col().p(px(20.)).child(tr(
                "Нет отчёта. Проверьте папку results рядом с программой.",
                "No report found. Check the results folder next to the app.",
            ));
        }
        let num = |v: &Value| v.as_f64().unwrap_or_default();
        let data = &self.stats["fleurs"];
        let mut list = col()
            .p(px(20.))
            .gap(px(8.))
            .child(
                row(32.)
                    .child(
                        plain(tr("Сравнение моделей", "Model comparison"))
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(space())
                    .child(
                        self.button(
                            "bench",
                            Report,
                            tr("Открыть локальный отчёт", "Open local report"),
                            cx,
                        )
                        .text_color(rgb(BLUE))
                        .px(px(6.))
                        .child(tr("Полный отчёт ↗", "Full report ↗")),
                    ),
            )
            .child(dim(tr_format!(
                "FLEURS / русский  /  {} фраз  /  {} слов  /  CPU × 4",
                "FLEURS / Russian  /  {} phrases  /  {} words  /  CPU × 4",
                data["n"],
                data["words"]
            )))
            .child(
                row(35.)
                    .mt(px(6.))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(dim(tr(
                        "Ошибки в словах / меньше лучше",
                        "Word error rate / lower is better",
                    )))
                    .child(space())
                    .child(mono("INT4", 14.).text_color(rgb(BLUE)).w(px(90.)))
                    .child(mono("FP32", 14.).text_color(rgb(CORAL)).w(px(65.))),
            );
        for (key, name) in [
            ("fleurs", tr("Исходная речь", "Original speech")),
            ("opus", tr("Opus / 16 кбит/с", "Opus / 16 kbps")),
            ("noise", tr("Шум / +10 дБ", "Noise / +10 dB")),
            (
                "synth",
                tr("Синтез речи / 12 фраз", "Synthetic / 12 phrases"),
            ),
        ] {
            let d = &self.stats[key];
            let av = num(&d["int4"]["wer"]);
            let bv = num(&d["fp32"]["wer"]);
            list = list.child(
                row(35.)
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(plain(name).w(px(168.)))
                    .child(space())
                    .child(mono(format!("{av:.2}%"), 14.).w(px(90.)))
                    .child(mono(format!("{bv:.2}%"), 14.).w(px(65.))),
            );
        }
        for (label, a, b) in [
            (
                tr("Скорость на исходном звуке", "Speed on original audio"),
                format!("{:.1}×", num(&data["int4"]["speed"])),
                format!("{:.1}×", num(&data["fp32"]["speed"])),
            ),
            (
                tr("Пик памяти процесса", "Peak process memory"),
                tr_format!(
                    "{:.0} МиБ",
                    "{:.0} MiB",
                    num(&self.stats["INT4"]["peak_mib"])
                ),
                tr_format!(
                    "{:.0} МиБ",
                    "{:.0} MiB",
                    num(&self.stats["FP32"]["peak_mib"])
                ),
            ),
            (
                tr("Без ошибок в словах", "No word errors"),
                format!("{}", data["int4"]["exact"]),
                format!("{}", data["fp32"]["exact"]),
            ),
        ] {
            list = list.child(
                row(26.)
                    .child(dim(label))
                    .child(space())
                    .child(mono(a, 13.).w(px(90.)))
                    .child(mono(b, 13.).w(px(65.))),
            );
        }
        let difference = tr_format!(
            "Разница WER на исходном звуке  {:+.2} п. п. / 95% интервал  {:+.2} … {:+.2} п. п.",
            "WER difference on original audio  {:+.2} pp / 95% interval  {:+.2} … {:+.2} pp",
            num(&data["delta"]),
            num(&data["low"]),
            num(&data["high"])
        );
        list = list
            .child(
                div()
                    .mt(px(6.))
                    .text_color(rgb(MUTE))
                    .text_size(px(12.5))
                    .child(difference),
            )
            .child(div().text_color(rgb(MUTE)).text_size(px(12.)).child(tr(
                "Время загрузки исключено. Обе модели получили одинаковые записи.",
                "Load time excluded. Both models used the same recordings.",
            )));
        col()
            .flex_1()
            .child(div().id("bench").flex_1().overflow_y_scroll().child(list))
    }
    fn controls(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let mic = self.recorder.is_some();
        let mut d = row(55.)
            .bg(rgb(t.panel))
            .px(px(14.))
            .gap(px(9.))
            .border_t_1()
            .border_color(rgb(t.line));
        if let Some(token) = &self.progress {
            let n = token.load(Ordering::Relaxed).min(100);
            // Цветные штрихи показывают активность потока и не подменяют счётчик байтов.
            let beat = (self.started.elapsed().as_secs_f32() * 5.2).sin();
            let pulse = row(28.).gap(px(2.)).children((0..7).map(|i| {
                let level =
                    (self.started.elapsed().as_secs_f32() * 7. + i as f32 * 0.94).sin() * 0.5 + 0.5;
                div()
                    .w(px(2.5))
                    .h(px(4. + level * 18.))
                    .bg(rgb(if i < 4 { t.accent } else { BLUE }))
                    .rounded(px(1.))
            }));
            d = d
                .child(pulse)
                .child(
                    mono(
                        if self.transfer.is_some() {
                            self.progress_title()
                        } else {
                            self.execution_title()
                        },
                        12.,
                    )
                    .max_w(px(192.))
                    .truncate(),
                )
                .child(mono(format!("{n}%"), 13.).opacity(0.82 + beat * 0.17))
                .child(
                    div().flex_1().h(px(4.)).bg(rgb(t.line)).child(
                        div()
                            .h_full()
                            .bg(rgb(t.accent))
                            .w(relative(n as f32 / 100.)),
                    ),
                )
                .child(self.action("cancel", Cancel, tr("Прервать", "Cancel"), STOP, "Esc", cx));
        } else {
            d = d
                .child(
                    self.button(
                        "open",
                        Open,
                        tr("Открыть файлы / Ctrl+O", "Open files / Ctrl+O"),
                        cx,
                    )
                    .px(px(5.))
                    .child(icon(OPEN, MUTE, 16.))
                    .child(tr("Файлы", "Files")),
                )
                .child(
                    self.button(
                        "srt",
                        Srt,
                        tr(
                            "Экспортировать исходные субтитры",
                            "Export original subtitles",
                        ),
                        cx,
                    )
                    .px(px(5.))
                    .child("SRT"),
                )
                .child(space())
                .when(self.active().is_some() && !mic, |d| {
                    d.child(
                        self.button(
                            "run",
                            Run,
                            tr(
                                "Заново распознать эту запись",
                                "Transcribe this recording again",
                            ),
                            cx,
                        )
                        .px(px(7.))
                        .text_color(rgb(t.accent))
                        .child(icon("M2 3V7H6M2 7A6 6 0 1 1 3 12", t.accent, 14.))
                        .child(tr_format!(
                            "Запуск / {}",
                            "Run / {}",
                            if let Mode::Extra(id) = self.mode {
                                id
                            } else {
                                self.mode.label()
                            }
                        )),
                    )
                })
                .child(self.action(
                    "mic",
                    Mic,
                    if mic {
                        tr("Стоп", "Stop")
                    } else {
                        tr("Записать", "Record")
                    },
                    if mic { STOP } else { MIC },
                    "Ctrl R",
                    cx,
                ));
        }
        d
    }
    fn key(&mut self, ev: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if key == "f1" && !ev.is_held {
            cx.stop_propagation();
            self.handle(Cmd::About, w, cx);
            return;
        }
        if self.page == Page::Arcade && !self.menu && !ev.keystroke.modifiers.control {
            if let Some(command) = self.game_key(key) {
                cx.stop_propagation();
                if !ev.is_held || matches!(key, "up" | "down" | "left" | "right") {
                    self.handle(Cmd::Game(command), w, cx)
                }
                return;
            }
        }
        if ev.is_held && !self.menu {
            return;
        }
        let command = if ev.keystroke.modifiers.control {
            match key {
                "tab" => Cmd::NextTab(ev.keystroke.modifiers.shift),
                // На вкладке моделей и в аркаде аудиофайл скрыт. Не даём
                // Ctrl+W неожиданно закрыть запись за спиной пользователя.
                "w" if !self.menu
                    && matches!(
                        self.page,
                        Page::Text | Page::Timeline | Page::Compare | Page::History
                    ) =>
                {
                    let Some(id) = self.active_id else {
                        return;
                    };
                    Cmd::CloseTab(id)
                }
                "e" if ev.keystroke.modifiers.alt => Cmd::BatchZip,
                "e" if ev.keystroke.modifiers.shift => Cmd::BatchFolder,
                "o" => Open,
                "s" if ev.keystroke.modifiers.shift => Cmd::Wav,
                "s" => Save,
                "k" => Palette,
                "g" if ev.keystroke.modifiers.shift => Cmd::Soda,
                "," | "comma" => Cmd::Settings,
                "g" => Cmd::Page(Page::Arcade),
                "t" => Themes,
                "r" => Mic,
                "enter" => Run,
                "b" => Panel,
                "h" => Cmd::Page(Page::History),
                _ => return,
            }
        } else if self.menu {
            match key {
                "escape" => Palette,
                "enter" => match self.commands().get(self.cursor) {
                    Some(row) => row.0,
                    None => return,
                },
                _ => {
                    if matches!(key, "up" | "down") {
                        let count = self.commands().len().max(1);
                        self.cursor = if key == "up" {
                            (self.cursor + count - 1) % count
                        } else {
                            (self.cursor + 1) % count
                        };
                    } else {
                        if key == "backspace" {
                            self.query.pop();
                        } else if let Some(c) = &ev.keystroke.key_char {
                            self.query.push_str(c);
                        } else {
                            return;
                        }
                        self.cursor = 0;
                    }
                    self.scroll.scroll_to_item(self.cursor);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
            }
        } else if key == "escape" && self.busy() {
            if self.recorder.is_some() { Mic } else { Cancel }
        } else {
            return;
        };
        cx.stop_propagation();
        self.handle(command, w, cx)
    }
    /// В общем поиске видны и команды, и названия тем. Отдельная кнопка
    /// заголовка открывает ту же палитру сразу в режиме выбора темы.
    pub(super) fn commands(&self) -> Vec<(Cmd, &'static str, &'static str)> {
        let filter = self.query.trim().to_lowercase();
        let mut rows = Vec::new();
        if !self.themes_only {
            rows.extend(menu_rows().filter(|(cmd, name, _)| {
                if *cmd == Demo && !self.has_demo() {
                    return false;
                }
                if *cmd == Cmd::Page(Page::Bench) && self.stats["fleurs"].is_null() {
                    return false;
                }
                // Не меняем индексы команд при завершении фоновой задачи.
                // Неактивные команды затемняет и блокирует общий обработчик.
                name.to_lowercase().contains(&filter)
            }));
        }
        for (i, t) in THEMES.iter().enumerate() {
            // Поисковый псевдоним работает с обеими раскладками независимо от языка окна.
            if format!("тема theme {}", t.name.to_lowercase()).contains(&filter) {
                rows.push((
                    ApplyTheme(i),
                    t.name,
                    if i == self.theme {
                        tr("Выбрана", "Selected")
                    } else {
                        ""
                    },
                ));
            }
        }
        rows
    }
    fn palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.colors();
        let placeholder = if self.themes_only {
            tr("Выберите тему", "Choose theme")
        } else {
            tr("Найти команду или тему", "Find a command or theme")
        };
        let mut list = col()
            .w(px(438.))
            .max_h(px(375.))
            .shadow_lg()
            .bg(rgb(t.panel))
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(t.line))
            .occlude()
            .child(
                row(42.)
                    .px(px(12.))
                    .gap(px(8.))
                    .border_b_1()
                    .border_color(rgb(t.accent))
                    .child(icon(
                        if self.themes_only {
                            THEME
                        } else {
                            "M2 4L6 8L2 12M8 12H14"
                        },
                        t.accent,
                        16.,
                    ))
                    .child(
                        plain(if self.query.is_empty() {
                            placeholder.into()
                        } else {
                            self.query.clone()
                        })
                        .truncate(),
                    )
                    .child(space())
                    .child(self.button("esc", Palette, "", cx).child(mono("Esc", 12.))),
            );
        let commands = self.commands();
        list = list
            .child(
                div()
                    .id("menu")
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(
                        commands
                            .iter()
                            .enumerate()
                            .map(|(i, &(command, title, key))| {
                                let item = self
                                    .button("entry", command, "", cx)
                                    .w_full()
                                    .h(px(34.))
                                    .px(px(12.))
                                    .border_l_2()
                                    .rounded_none()
                                    .border_color(rgb(t.panel))
                                    .when(i == self.cursor, |d| {
                                        d.bg(rgb(t.select))
                                            .border_color(rgb(t.accent))
                                            .text_color(rgb(t.accent))
                                    });
                                if let ApplyTheme(index) = command {
                                    let v = THEMES[index];
                                    item.child(logo(v, 21.))
                                        .child(dim(tr("Тема", "Theme")))
                                        .child(title)
                                        .child(space())
                                        .child(mono(key, 12.).text_color(rgb(MUTE)))
                                        .child(row(13.).gap(px(2.)).children(
                                            [v.bg, v.select, v.accent].map(|color| {
                                                div()
                                                    .h(px(12.))
                                                    .w(px(18.))
                                                    .rounded(px(2.))
                                                    .bg(rgb(color))
                                            }),
                                        ))
                                } else {
                                    item.child(title)
                                        .child(space())
                                        .child(mono(key, 12.).text_color(rgb(MUTE)))
                                }
                            }),
                    )
                    .when(commands.is_empty(), |d| {
                        d.child(dim(tr("Совпадений нет", "No matches")).p(px(10.)))
                    }),
            )
            .child(
                row(30.)
                    .bg(rgb(t.chrome))
                    .px(px(13.))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .child(dim(tr("↑ ↓   Навигация", "↑ ↓   Navigate")))
                    .child(space())
                    .child(dim(tr(
                        "Enter   Выбрать     Esc   Закрыть",
                        "Enter   Select     Esc   Close",
                    ))),
            );
        div()
            .absolute()
            .inset_0()
            .bg(rgba(0x00000070))
            .flex()
            .justify_center()
            .pt(px(35.))
            .items_start()
            .occlude()
            .child(list.on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.menu = false;
                cx.notify();
            })))
    }
}
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.colors();
        let width = f32::from(w.viewport_size().width);
        let side = self.panel && width >= 765. && self.page != Page::Arcade;
        let overlay = width < 765. && self.narrow_panel && self.page != Page::Arcade;
        let height = f32::from(w.viewport_size().height);
        let workspace = matches!(self.page, Page::Text | Page::Timeline | Page::Compare);
        let show_files = !self.files.is_empty() && (workspace || self.page == Page::History);
        let placeholder = if workspace && self.recorder.is_none() {
            self.pending_tab(cx)
        } else {
            None
        };
        let mut body = col().flex_1().bg(rgb(t.bg));
        if (self.active().is_some() || self.recorder.is_some())
            && matches!(self.page, Page::Text | Page::Timeline | Page::Compare)
        {
            body = body.child(self.wave(cx));
        }
        body = body
            .child(placeholder.unwrap_or_else(|| match self.page {
                Page::Text => self.transcript(cx),
                Page::Timeline => self.timeline(cx),
                Page::Compare => self.comparison(cx),
                Page::Bench => self.bench(cx),
                Page::History => self.history_view(cx),
                Page::Models => self.store_page(cx),
                Page::Arcade => self.playroom(width, height, cx),
            }))
            .when(self.page != Page::Arcade || self.busy(), |d| {
                d.child(self.controls(cx))
            });
        let status = row(25.)
            .gap(px(8.))
            .px(px(11.))
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.chrome))
            .text_size(px(12.))
            .child(
                plain(
                    if self.page == Page::Arcade && !self.busy() && self.preview.is_none() {
                        format!(
                            "teleGaz {}   /   {}",
                            env!("CARGO_PKG_VERSION"),
                            tr("Аркада", "Arcade")
                        )
                    } else {
                        self.status.clone()
                    },
                )
                .truncate()
                .min_w_0(),
            )
            .child(space())
            .child(
                mono(format!("{} / 16 kHz", self.language.to_uppercase()), 12.)
                    .text_color(rgb(MUTE)),
            )
            .child(icon(GRAPH, t.accent, 13.))
            .child(mono(
                if let Mode::Extra(id) = self.mode {
                    id.to_owned()
                } else {
                    format!("TinyASR {}", self.mode.label())
                },
                12.,
            ));
        col()
            .relative()
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .bg(rgb(t.bg))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .line_height(px(18.))
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                if !paths.paths().is_empty() {
                    // При замене редактора старое поле ввода уходит из дерева.
                    // Фокус возвращаем окну, чтобы Ctrl+Tab работал сразу.
                    s.focus.focus(w, cx);
                    s.open_files(paths.paths().to_vec(), cx);
                }
            }))
            .child(self.chrome(show_files, cx))
            .child(self.tabs(width > 780., cx))
            .when(show_files, |d| {
                d.when(workspace, |c| c.child(self.file_strip(width, cx)))
                    .child(self.queue_bar(width, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .when(side, |d| d.child(self.sidebar(cx))),
            )
            .child(status)
            .when(overlay, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(if show_files {
                            if workspace { 137. } else { 102. }
                        } else {
                            68.
                        }))
                        .bottom(px(25.))
                        .right_0()
                        .flex()
                        .occlude()
                        .shadow_lg()
                        .child(self.sidebar(cx)),
                )
            })
            .when(self.menu, |d| d.child(self.palette(cx)))
    }
}
