//! Отрисовка виджета. Заголовок перетаскивается, рабочая часть и правая
//! панель прокручиваются независимо. Нижняя строка остаётся на экране.
use super::{widgets::*, *};
use Cmd::{
    ApplyTheme, Beam, Cancel, Close, Copy, Demo, Folder, Lang, Max, Mic, Min, Model, Open, Palette,
    Panel, Play, Report, Run, Save, Seek, Srt, Themes, Threads,
};
const MENU: &[(Cmd, &str, &str)] = &[
    (Cmd::Page(Page::Models), "Каталог моделей", ""),
    (Themes, "Выбрать тему", "Ctrl T"),
    (Cmd::Page(Page::Arcade), "Аркада / 42 игры", "Ctrl G"),
    (Open, "Открыть файлы", "Ctrl O"),
    (Cmd::NextTab(false), "Следующая вкладка", "Ctrl Tab"),
    (Cmd::NextTab(true), "Предыдущая вкладка", "Ctrl Shift Tab"),
    (Cmd::BatchFolder, "Все тексты в папку", "Ctrl Shift E"),
    (Cmd::BatchZip, "Все тексты в ZIP", "Ctrl Alt E"),
    (Cmd::CancelExport, "Отменить отложенный экспорт", ""),
    (Cmd::PauseQueue, "Пауза или продолжение очереди", ""),
    (Mic, "Начать или завершить запись", "Ctrl R"),
    (Demo, "Распознать тестовую фразу", ""),
    (Run, "Повторить с текущими настройками", "Ctrl Enter"),
    (Copy, "Скопировать текст", ""),
    (Save, "Сохранить текст", "Ctrl S"),
    (Srt, "Экспортировать субтитры SRT", ""),
    (Cmd::Wav, "Сохранить звук в WAV", "Ctrl Shift S"),
    (Cmd::Unload, "Выгрузить модели из памяти", ""),
    (
        Cmd::Page(Page::History),
        "Журнал файлов и очередь",
        "Ctrl H",
    ),
    (Cmd::Page(Page::Bench), "Показать бенчмарк", ""),
    (Panel, "Показать или скрыть панель", "Ctrl B"),
    (Folder, "Показать исходный код", ""),
];

impl Studio {
    fn chrome(&self, cx: &mut Context<Self>) -> Div {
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
                        d.child(mono("Запись", 12.).text_color(rgb(CORAL)))
                    }),
            )
            .child(
                self.button("title", Palette, "Все команды / Ctrl+K", cx)
                    .px(px(7.))
                    .child(icon("M2 4L6 8L2 12M8 12H14", MUTE, 14.))
                    .child(mono("Ctrl K", 11.).text_color(rgb(MUTE))),
            )
            .child(self.tool(
                Cmd::Page(Page::History),
                HISTORY,
                "Все файлы и очередь / Ctrl+H",
                cx,
            ))
            .child(
                self.button("themes", Themes, "Выбрать тему / Ctrl+T", cx)
                    .w(px(30.))
                    .child(icon(THEME, t.accent, 15.)),
            )
            .when(self.page != Page::Arcade, |d| {
                d.child(self.tool(Panel, PANEL, "Боковая панель / Ctrl+B", cx))
            })
            .child(self.tool(Min, "M3 9H13", "Свернуть", cx))
            .child(self.tool(Max, "M3 3H13V13H3Z", "Развернуть или восстановить", cx))
            .child(self.tool(Close, "M3 3L13 13M13 3L3 13", "Закрыть", cx))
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
                    (Page::Text, "Текст", LINES),
                    (Page::Timeline, "По времени", WAVE),
                    (Page::Compare, "Сравнить", VS),
                    (
                        Page::Models,
                        "Модели",
                        "M1 4L8 1L15 4L8 7ZM1 8L8 11L15 8M1 12L8 15L15 12",
                    ),
                    (Page::Arcade, "Аркада", playroom::PAD),
                    (Page::Bench, "Тесты", "M2 2H14V14H2ZM2 6H14M2 10H14M6 6V14"),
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
            .child(self.tool(Copy, COPY, "Копировать весь текст", cx))
            .child(self.tool(Save, SAVE, "Сохранить текст / Ctrl+S", cx))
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
        let mut language_picker = section().child(heading("Язык записи"));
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
                .child(heading("Текущая вкладка"))
                .child(space())
                .child(icon(GRAPH, t.accent, 14.)),
        );
        if let (Some(e), Some(r)) = (self.active(), self.rec()) {
            let sec = r.text.seconds;
            data = data
                .child(metric(
                    "Модель",
                    format!("{} / {}", r.label, e.language.to_uppercase()),
                    t.accent,
                ))
                .child(metric("Слов", r.text.words.to_string(), TEXT))
                .when_some(r.load, |d, load| {
                    d.child(metric(
                        "Загрузка",
                        if load == 0. {
                            "Из памяти".into()
                        } else {
                            format!("{:.0} мс", load * 1000.)
                        },
                        TEXT,
                    ))
                })
                .child(metric(
                    if r.load.is_some() {
                        "Распознавание"
                    } else {
                        "Вместе с запуском"
                    },
                    format!("{sec:.2} с"),
                    TEXT,
                ))
                .child(metric(
                    "Скорость",
                    format!("{:.1}×", e.clip.duration() as f64 / sec.max(0.001)),
                    GREEN,
                ));
        } else {
            data = data
                .child(dim("Здесь появятся время"))
                .child(dim("обработки и скорость."));
        }
        let inner = col()
            .flex_shrink_0()
            .child(
                section()
                    .child(
                        row(20.).child(heading("Модель")).child(space()).child(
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
                            "Открыть каталог моделей",
                            cx,
                        )
                        .w_full()
                        .justify_between()
                        .px(px(3.))
                        .child(
                            dim(match mode {
                                Mode::Quick => "Быстрая / 38,3 МБ",
                                Mode::Full => "Полные веса / 253,1 МБ",
                                Mode::Both => "Две модели на одном файле",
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
                d.child(
                    section()
                        .child(
                            row(20.)
                                .child(heading("Потоки CPU"))
                                .child(space())
                                .child(dim("потоков")),
                        )
                        .child(self.options(
                            &[
                                ("1", Threads(1), self.threads == 1),
                                ("2", Threads(2), self.threads == 2),
                                ("4", Threads(4), self.threads == 4),
                                ("6", Threads(6), self.threads == 6),
                            ],
                            cx,
                        ))
                        .child(
                            row(20.)
                                .mt(px(4.))
                                .child(heading("Ширина поиска"))
                                .child(space())
                                .child(mono("beam", 12.).text_color(rgb(MUTE))),
                        )
                        .child(self.options(
                            &[
                                ("1", Beam(1), self.beam == 1),
                                ("4", Beam(4), self.beam == 4),
                                ("8", Beam(8), self.beam == 8),
                            ],
                            cx,
                        )),
                )
            })
            .when(!native(mode), |d| {
                d.child(section().child(heading("Внешняя модель")).child(dim(
                    if matches!(mode, Mode::Extra("whisper-tiny" | "whisper-base")) {
                        "Candle / CPU"
                    } else {
                        "GigaAM / PyTorch CPU"
                    },
                )))
            })
            .child(data)
            .child(
                section()
                    .child(row(21.).child(dim("Сеанс")).child(space()).child(
                        mono(format!("Файлов {}", self.files.len()), 12.).text_color(rgb(t.accent)),
                    ))
                    .child(
                        self.button(
                            "session",
                            Cmd::Page(Page::History),
                            "Все открытые записи / Ctrl+H",
                            cx,
                        )
                        .justify_start()
                        .child(icon(HISTORY, MUTE, 15.))
                        .child("Файлы и очередь"),
                    ),
            );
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
            "Запись с микрофона"
        } else {
            self.active()
                .map_or("Аудиодорожка", |e| e.clip.name.as_str())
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
                                "Сохранить звуковую дорожку / Ctrl+Shift+S",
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
                            self.button("audio", Play, "Воспроизвести или приостановить", cx)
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
                    plain("Выберите модель для распознавания")
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(self.action(
                    "catalog-link",
                    Cmd::Page(Page::Models),
                    "Открыть каталог",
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
                plain("Перетащите аудиофайлы")
                    .text_size(px(22.))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                dim("Каждый файл откроется в своей вкладке. Сохраните все TXT в папку или ZIP.")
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
                    .child(self.action("drop", Open, "Открыть файлы", OPEN, "Ctrl O", cx))
                    .when(self.has_demo(), |d| {
                        d.child(
                            self.button("sample", Demo, "Распознать русскую фразу из FLEURS", cx)
                                .h(px(33.))
                                .px(px(12.))
                                .border_1()
                                .border_color(rgb(t.line))
                                .child(icon(PLAY, t.accent, 13.))
                                .child("Пример"),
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
                .child("Говорите и нажмите «Стоп» для расшифровки");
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
                    .child(dim("Расшифровка"))
                    .when_some(self.rec(), |d, r| {
                        d.child(mono(r.label, 12.).text_color(rgb(self.colors().accent)))
                    })
                    .child(space())
                    .child(mono(format!("{count} зн."), 12.).text_color(rgb(MUTE)))
                    .child(
                        self.button(
                            "save-tab",
                            Save,
                            "Сохранить текст этой вкладки / Ctrl+S",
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
            self.button("seek", Seek(i), "Воспроизвести с этой фразы", cx)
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
                    .child(dim("Исходные фразы / нажмите для прослушивания"))
                    .child(space())
                    .child(
                        self.button("time", Srt, "Сохранить субтитры без ручных правок", cx)
                            .px(px(6.))
                            .text_color(rgb(BLUE))
                            .child("Сохранить SRT"),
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
                .child("Запустите обе модели на одной записи.")
                .child(self.action(
                    "pair",
                    Cmd::CompareNow,
                    if self.active().is_some() {
                        "Сравнить на этой записи"
                    } else {
                        "Выбрать файл для сравнения"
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
                            .child(mono(r.label, 16.).text_color(rgb(color)))
                            .child(space())
                            .child(mono(format!("{:.0} мс", r.text.seconds * 1000.), 13.)),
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
                                    "Речь не найдена".to_owned()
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
                            .child(dim(format!("{} слов", r.text.words)))
                            .child(space())
                            .child(
                                self.button(
                                    "pick",
                                    Cmd::Result(i),
                                    "Выбрать для редактора и экспорта TXT",
                                    cx,
                                )
                                .px(px(7.))
                                .text_color(rgb(color))
                                .when(i == self.result, |d| d.bg(rgb(t.tint(18))))
                                .child(if i == self.result {
                                    "Выбран для TXT"
                                } else {
                                    "В редактор →"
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
            return col()
                .p(px(20.))
                .child("Нет отчёта. Проверьте папку results рядом с программой.");
        }
        let num = |v: &Value| v.as_f64().unwrap_or_default();
        let data = &self.stats["fleurs"];
        let mut list = col()
            .p(px(20.))
            .gap(px(8.))
            .child(
                row(32.)
                    .child(
                        plain("Сравнение моделей")
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(space())
                    .child(
                        self.button("bench", Report, "Открыть локальный отчёт", cx)
                            .text_color(rgb(BLUE))
                            .px(px(6.))
                            .child("Полный отчёт ↗"),
                    ),
            )
            .child(dim(format!(
                "FLEURS / русский  /  {} фраз  /  {} слов  /  CPU × 4",
                data["n"], data["words"]
            )))
            .child(
                row(35.)
                    .mt(px(6.))
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(dim("Ошибки в словах / меньше лучше"))
                    .child(space())
                    .child(mono("INT4", 14.).text_color(rgb(BLUE)).w(px(90.)))
                    .child(mono("FP32", 14.).text_color(rgb(CORAL)).w(px(65.))),
            );
        for (key, name) in [
            ("fleurs", "Исходная речь"),
            ("opus", "Opus / 16 кбит/с"),
            ("noise", "Шум / +10 дБ"),
            ("synth", "Синтез речи / 12 фраз"),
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
                "Скорость на исходном звуке",
                format!("{:.1}×", num(&data["int4"]["speed"])),
                format!("{:.1}×", num(&data["fp32"]["speed"])),
            ),
            (
                "Пик памяти процесса",
                format!("{:.0} МиБ", num(&self.stats["INT4"]["peak_mib"])),
                format!("{:.0} МиБ", num(&self.stats["FP32"]["peak_mib"])),
            ),
            (
                "Без ошибок в словах",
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
        list=list.child(div().mt(px(6.)).text_color(rgb(MUTE)).text_size(px(12.5)).child(format!("Разница WER на исходном звуке  {:+.2} п. п. / 95% интервал  {:+.2} … {:+.2} п. п.",num(&data["delta"]),num(&data["low"]),num(&data["high"]))))
        .child(div().text_color(rgb(MUTE)).text_size(px(12.)).child("Время загрузки исключено. Обе модели получили одинаковые записи."));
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
                .child(self.action("cancel", Cancel, "Прервать", STOP, "Esc", cx));
        } else {
            d = d
                .child(
                    self.button("open", Open, "Открыть файлы / Ctrl+O", cx)
                        .px(px(5.))
                        .child(icon(OPEN, MUTE, 16.))
                        .child("Файлы"),
                )
                .child(
                    self.button("srt", Srt, "Экспортировать исходные субтитры", cx)
                        .px(px(5.))
                        .child("SRT"),
                )
                .child(space())
                .when(self.active().is_some() && !mic, |d| {
                    d.child(
                        self.button("run", Run, "Заново распознать эту запись", cx)
                            .px(px(7.))
                            .text_color(rgb(t.accent))
                            .child(icon("M2 3V7H6M2 7A6 6 0 1 1 3 12", t.accent, 14.))
                            .child(format!(
                                "Запуск / {}",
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
                    if mic { "Стоп" } else { "Записать" },
                    if mic { STOP } else { MIC },
                    "Ctrl R",
                    cx,
                ));
        }
        d
    }
    fn key(&mut self, ev: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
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
            rows.extend(MENU.iter().copied().filter(|(cmd, name, _)| {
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
            if format!("тема theme {}", t.name.to_lowercase()).contains(&filter) {
                rows.push((
                    ApplyTheme(i),
                    t.name,
                    if i == self.theme {
                        "Выбрана"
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
            "Выберите тему"
        } else {
            "Найти команду или тему"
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
                                        .child(dim("Тема"))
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
                        d.child(dim("Совпадений нет").p(px(10.)))
                    }),
            )
            .child(
                row(30.)
                    .bg(rgb(t.chrome))
                    .px(px(13.))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .child(dim("↑ ↓   Навигация"))
                    .child(space())
                    .child(dim("Enter   Выбрать     Esc   Закрыть")),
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
                        "teleGaz 1.2.0   /   Аркада".to_owned()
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
            .child(self.chrome(cx))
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
