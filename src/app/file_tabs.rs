//! Полоса файлов и журнал используют общий порядок и устойчивые ID.
//! При завершении фоновой задачи вкладки не меняют места под курсором.
use super::{widgets::*, *};

const PREV: &str = "M10 3L5 8L10 13";
const NEXT: &str = "M6 3L11 8L6 13";
const REMOVE: &str = "M4 4L12 12M4 12L12 4";
const PLUS: &str = "M3 8H13M8 3V13";
const PAUSE: &str = "M5 3V13M11 3V13";
const PACK: &str = "M2 3H14V6H2ZM3 6V14H13V6M6 9H10";
const AGAIN: &str = "M2 2V7H7M2 7A6 6 0 1 1 3 12";
const CLOCK: &str = "M8 2A6 6 0 1 0 8 14A6 6 0 1 0 8 2M8 4V8L11 10";
const ALERT: &str = "M8 2L15 14H1ZM8 6V9M8 11V12";
const OK: &str = "M2 8L6 12L14 4";

fn badge(state: &TabState, t: Colors) -> (&'static str, &'static str, u32) {
    match state {
        TabState::Ready => (tr("Готово", "Done"), OK, GREEN),
        TabState::Failed(_) => (tr("Ошибка", "Error"), ALERT, CORAL),
        TabState::Running => (tr("Распознавание", "Transcribing"), WAVE, t.accent),
        TabState::Queued => (tr("В очереди", "Queued"), CLOCK, MUTE),
    }
}

/// Показываем только целые вкладки. При навигации с клавиатуры текущая
/// остаётся в кадре даже при смене ширины окна или закрытии соседа.
fn visible_range(count: usize, active: usize, width: f32) -> std::ops::Range<usize> {
    let n = ((width / 155.).floor() as usize).max(1).min(count);
    let first = active.saturating_sub(n / 2).min(count - n);
    first..first + n
}

/// У серии записей часто совпадает начало имени, а номер стоит прямо
/// перед расширением. Сохраняем оба края, не разрезая символы UTF-8.
fn short_name(name: &str, slot: f32, dirty: bool) -> String {
    let spare = if dirty { 88. } else { 72. };
    let budget = (((slot - spare) / 7.5).floor() as usize).max(9);
    let count = name.chars().count();
    if count <= budget {
        return name.to_owned();
    }
    let tail = (budget - 4).min(9);
    let left = name.chars().take(budget - tail - 1).collect::<String>();
    let right = name.chars().skip(count - tail).collect::<String>();
    format!("{left}…{right}")
}

struct TabHint(String);
impl Render for TabHint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .p(px(8.))
            .max_w(px(440.))
            .bg(rgb(0x232830))
            .border_1()
            .border_color(rgb(0x465062))
            .text_color(rgb(TEXT))
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

impl Studio {
    pub(super) fn file_strip(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let count = self.files.len();
        let active = self
            .files
            .iter()
            .position(|tab| Some(tab.id) == self.active_id)
            .unwrap_or(0);
        // Целиком резервируем место под кнопки. При большом числе записей
        // счётчик растёт на две цифры при переходе от 99/99 к 100/100.
        let digits = count.to_string().len().max(3);
        let counter_width = 8. * (2 * digits + 3) as f32 + 4.;
        let room = (width - 87. - counter_width).max(1.);
        let range = visible_range(count, active, room);
        let slot = (room / range.len().max(1) as f32).floor().min(224.);
        let mut strip = row(35.)
            .bg(rgb(t.chrome))
            .overflow_hidden()
            .border_b_1()
            .border_color(rgb(t.line));
        for idx in range {
            let file = &self.files[idx];
            let selected = Some(file.id) == self.active_id;
            let (label, path, color) = badge(&file.state, t);
            let dirty = self.tab_dirty(file.id, cx);
            let title = format!(
                "{} · {}{}",
                file.path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.display_name().to_owned()),
                label,
                if dirty {
                    tr(" · Не сохранено", " · Unsaved")
                } else {
                    ""
                }
            );
            let pick = self
                .button("file", Cmd::SelectTab(file.id), "", cx)
                .tooltip(move |_, cx| cx.new(|_| TabHint(title.clone())).into())
                .w(px(slot - 29.))
                .h(px(32.))
                .rounded_none()
                .pl(px(10.))
                .pr(px(3.))
                .justify_start()
                .min_w_0()
                .overflow_hidden()
                .child(icon(path, color, 14.))
                .child(
                    plain(short_name(file.display_name(), slot, dirty))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(if selected { TEXT } else { MUTE })),
                )
                .when(dirty, |d| {
                    d.child(plain("●").text_size(px(10.)).text_color(rgb(t.accent)))
                });
            strip = strip.child(
                row(34.)
                    .w(px(slot))
                    .border_r_1()
                    .border_color(rgb(t.line))
                    .bg(rgb(if selected { t.bg } else { t.panel }))
                    .child(
                        col()
                            .flex_1()
                            .child(div().h(px(2.)).bg(rgb(if selected {
                                t.accent
                            } else {
                                t.panel
                            })))
                            .child(
                                row(32.).child(pick).child(
                                    self.button(
                                        "close-file",
                                        Cmd::CloseTab(file.id),
                                        tr("Закрыть вкладку / Ctrl+W", "Close tab / Ctrl+W"),
                                        cx,
                                    )
                                    .size(px(24.))
                                    .child(icon(
                                        REMOVE,
                                        if selected { TEXT } else { MUTE },
                                        13.,
                                    )),
                                ),
                            ),
                    ),
            );
        }
        strip
            .child(space())
            .child(
                self.button(
                    "file-add",
                    Cmd::Open,
                    tr("Добавить файлы / Ctrl+O", "Add files / Ctrl+O"),
                    cx,
                )
                .w(px(30.))
                .child(icon(PLUS, TEXT, 15.)),
            )
            .when(count > 1, |d| {
                d.child(
                    self.button(
                        "file-prev",
                        Cmd::NextTab(true),
                        tr("Назад / Ctrl+Shift+Tab", "Previous / Ctrl+Shift+Tab"),
                        cx,
                    )
                    .w(px(26.))
                    .child(icon(PREV, MUTE, 14.)),
                )
                .child(
                    self.button(
                        "file-count",
                        Cmd::Page(Page::History),
                        tr("Все вкладки / Ctrl+H", "All tabs / Ctrl+H"),
                        cx,
                    )
                    .w(px(counter_width))
                    .child(
                        mono(format!("{} / {}", active + 1, count), 12.).text_color(rgb(t.accent)),
                    ),
                )
                .child(
                    self.button(
                        "file-next",
                        Cmd::NextTab(false),
                        tr("Вперёд / Ctrl+Tab", "Next / Ctrl+Tab"),
                        cx,
                    )
                    .w(px(26.))
                    .child(icon(NEXT, MUTE, 14.)),
                )
            })
    }

    /// Экспорт находится в строке на всю ширину, отдельно от настроек.
    /// При длинной очереди счётчик показывает число успешных расшифровок,
    /// а процент внизу всегда относится к текущему файлу.
    pub(super) fn queue_bar(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let count = self.files.len();
        let compact = width < 735.;
        let (mut ready, mut failed, mut queued) = (0, 0, false);
        for file in &self.files {
            match file.state {
                TabState::Ready => ready += 1,
                TabState::Failed(_) => failed += 1,
                TabState::Queued => queued = true,
                TabState::Running => {}
            }
        }
        let running = self.running_id.is_some();
        let mut bar = row(34.)
            .gap(px(if compact { 4. } else { 7. }))
            .px(px(if compact { 6. } else { 10. }))
            .bg(rgb(t.bg))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                self.button(
                    "queue",
                    Cmd::Page(Page::History),
                    tr(
                        "Показать всю очередь / Ctrl+H",
                        "Show entire queue / Ctrl+H",
                    ),
                    cx,
                )
                .px(px(5.))
                .child(icon(HISTORY, MUTE, 14.))
                .when(!compact, |d| d.child(tr("Очередь", "Queue"))),
            )
            .child(
                mono(
                    tr_format!("Готово {ready}/{count}", "Done {ready}/{count}"),
                    12.,
                )
                .text_color(rgb(if ready == count { GREEN } else { MUTE })),
            )
            .when(failed > 0, |d| {
                d.child(
                    self.button(
                        "failures",
                        Cmd::Page(Page::History),
                        tr("Показать ошибки в очереди", "Show queue errors"),
                        cx,
                    )
                    .px(px(5.))
                    .child(icon(ALERT, CORAL, 13.))
                    .child(mono(failed.to_string(), 12.).text_color(rgb(CORAL))),
                )
            });
        if queued || running || self.paused {
            let title = if self.paused {
                tr("Продолжить", "Resume")
            } else {
                tr("Пауза", "Pause")
            };
            bar = bar.child(
                self.button(
                    "pause-queue",
                    Cmd::PauseQueue,
                    if self.paused {
                        tr("Продолжить очередь", "Resume queue")
                    } else {
                        tr(
                            "Приостановить очередь после текущего файла",
                            "Pause the queue after the current file",
                        )
                    },
                    cx,
                )
                .h(px(25.))
                .px(px(7.))
                .bg(rgb(t.tint(12)))
                .text_color(rgb(t.accent))
                .child(icon(if self.paused { PLAY } else { PAUSE }, t.accent, 13.))
                .when(!compact || self.pending_export.is_none(), |d| {
                    d.child(title)
                }),
            );
        }
        bar = bar.child(div().flex_1().min_w_0().overflow_hidden().when(
            self.paused && !compact,
            |d| {
                d.child(
                    dim(if running {
                        tr("Пауза после файла", "Pausing after file")
                    } else {
                        tr("На паузе", "Paused")
                    })
                    .truncate(),
                )
            },
        ));
        if self.pending_export.is_some() && !self.exporting {
            return bar
                .child(
                    dim(if self.paused && !running {
                        tr("Экспорт ждёт продолжения", "Resume to export")
                    } else {
                        tr("Экспорт после очереди", "Export after queue")
                    })
                    .text_color(rgb(t.accent)),
                )
                .child(
                    self.button(
                        "cancel-export",
                        Cmd::CancelExport,
                        tr(
                            "Отменить запланированный экспорт",
                            "Cancel scheduled export",
                        ),
                        cx,
                    )
                    .px(px(6.))
                    .child(icon(REMOVE, MUTE, 13.))
                    .child(tr("Отменить", "Cancel")),
                );
        }
        if self.exporting {
            return bar.child(dim(tr("Экспорт TXT…", "Exporting TXT…")).text_color(rgb(t.accent)));
        }
        for (cmd, label, symbol, hint) in [
            (
                Cmd::BatchFolder,
                tr("Все TXT", "All TXT"),
                OPEN,
                tr(
                    "TXT для каждого файла после обработки / Ctrl+Shift+E",
                    "One TXT per file after processing / Ctrl+Shift+E",
                ),
            ),
            (
                Cmd::BatchZip,
                "ZIP",
                PACK,
                tr(
                    "Все тексты в одном ZIP после обработки / Ctrl+Alt+E",
                    "All transcripts in one ZIP after processing / Ctrl+Alt+E",
                ),
            ),
        ] {
            bar = bar.child(
                self.button("export-all", cmd, hint, cx)
                    .px(px(9.))
                    .h(px(25.))
                    .border_1()
                    .border_color(rgb(if cmd == Cmd::BatchFolder {
                        t.tint(44)
                    } else {
                        t.line
                    }))
                    .when(cmd == Cmd::BatchFolder, |d| {
                        d.bg(rgb(t.tint(12))).text_color(rgb(t.accent))
                    })
                    .child(icon(symbol, t.accent, 14.))
                    .child(label),
            );
        }
        bar
    }

    /// Не подставляем содержимое предыдущего редактора вместо ещё
    /// неготовой расшифровки. При ошибке оставляем текст причины целиком.
    pub(super) fn pending_tab(&self, cx: &mut Context<Self>) -> Option<Div> {
        let file = self.files.iter().find(|f| Some(f.id) == self.active_id)?;
        if matches!(file.state, TabState::Ready) {
            return None;
        }
        let (label, path, color) = badge(&file.state, self.colors());
        let mut card = col()
            .items_center()
            .p(px(15.))
            .gap(px(8.))
            .child(icon(path, color, 24.))
            .child(
                plain(label)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(color)),
            )
            .child(
                plain(file.display_name().to_owned())
                    .text_size(px(16.))
                    .max_w_full()
                    .truncate(),
            );
        let detail = match &file.state {
            TabState::Queued if self.paused => tr(
                "Очередь приостановлена. Нажмите «Продолжить».",
                "Queue paused. Press Resume to continue.",
            )
            .into(),
            TabState::Queued if !store::available(self.mode) => {
                card = card.child(self.action(
                    "queue-models",
                    Cmd::Page(Page::Models),
                    tr("Выбрать модель", "Choose model"),
                    OPEN,
                    "",
                    cx,
                ));
                tr(
                    "Для распознавания нужна установленная модель.",
                    "Install a model to start transcription.",
                )
                .into()
            }
            TabState::Queued => tr(
                "Файл будет обработан в порядке очереди.",
                "This file will be processed in queue order.",
            )
            .into(),
            TabState::Running => tr(
                "Можно открыть другую вкладку и отредактировать готовый текст.",
                "You can switch tabs and edit a completed transcript.",
            )
            .into(),
            TabState::Failed(reason) => reason.clone(),
            TabState::Ready => return None,
        };
        card = card.child(
            div()
                .text_center()
                .text_color(rgb(MUTE))
                .text_size(px(13.))
                .child(detail),
        );
        if matches!(file.state, TabState::Failed(_)) {
            card = card.child(self.action(
                "retry-file",
                Cmd::RetryTab(file.id),
                tr("Повторить", "Retry"),
                AGAIN,
                "",
                cx,
            ));
        }
        Some(
            col().flex_1().justify_center().child(
                div()
                    .id(("file-state", file.id))
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(card),
            ),
        )
    }

    pub(super) fn history_view(&self, cx: &mut Context<Self>) -> Div {
        let mut list = col().px(px(14.)).pb(px(12.)).child(
            row(48.)
                .child(
                    plain(tr("Файлы и очередь", "Files and queue"))
                        .text_size(px(18.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(space())
                .child(
                    self.button(
                        "delete",
                        Cmd::Clear,
                        tr("Очистить журнал и очередь", "Clear history and queue"),
                        cx,
                    )
                    .px(px(6.))
                    .text_color(rgb(CORAL))
                    .child(tr("Очистить", "Clear")),
                ),
        );
        if self.files.is_empty() {
            list = list.child(row(100.).justify_center().child(self.action(
                "list-add",
                Cmd::Open,
                tr("Открыть файлы", "Open files"),
                OPEN,
                "Ctrl O",
                cx,
            )));
        } else {
            // Каждая запись занимает 53 пикселя. GPUI создаёт только видимые
            // строки, даже когда в сеансе сотни длинных расшифровок.
            list = list.child(
                uniform_list(
                    "history",
                    self.files.len(),
                    cx.processor(|studio, visible: std::ops::Range<usize>, _, cx| {
                        visible
                            .filter_map(|i| studio.history_row(i, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0()
                .w_full(),
            );
        }
        list.flex_1().w_full()
    }

    fn history_row(&self, i: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.colors();
        let file = self.files.get(i)?;
        let (label, path, color) = badge(&file.state, t);
        let selected = self.active_id == Some(file.id);
        let mut item = row(53.)
            .w_full()
            .min_w_0()
            .gap(px(8.))
            .px(px(5.))
            .border_b_1()
            .border_color(rgb(t.line))
            .when(selected, |d| d.bg(rgb(t.tint(12))));
        let detail = match &file.state {
            TabState::Failed(message) => message.clone(),
            _ => self
                .history
                .iter()
                .find(|entry| entry.id == file.id)
                .map(|entry| {
                    let models = entry
                        .results
                        .iter()
                        .map(Recognition::display_label)
                        .collect::<Vec<_>>()
                        .join(" / ");
                    format!(
                        "{} · {} · {}{}",
                        stamp(entry.clip.duration()),
                        entry.language.to_uppercase(),
                        models,
                        if entry.beam == 0 {
                            String::new()
                        } else {
                            tr_format!(" · ширина поиска {}", " · beam {}", entry.beam)
                        }
                    )
                })
                .unwrap_or_else(|| {
                    file.path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                }),
        };
        item = item.child(
            self.button(
                "queue-item",
                Cmd::SelectTab(file.id),
                tr("Открыть вкладку", "Open tab"),
                cx,
            )
            .flex_1()
            .min_w_0()
            .h(px(48.))
            .justify_start()
            .px(px(6.))
            .child(mono(format!("{:02}", i + 1), 12.).text_color(rgb(MUTE)))
            .child(icon(path, color, 15.))
            .child(
                col()
                    .flex_1()
                    .gap(px(2.))
                    .child(plain(file.display_name().to_owned()).truncate())
                    .child(dim(detail).truncate()),
            )
            .when(self.tab_dirty(file.id, cx), |d| {
                d.child(plain("●").text_color(rgb(t.accent)))
            })
            .child(dim(label).text_color(rgb(color))),
        );
        if matches!(file.state, TabState::Failed(_)) {
            item = item.child(
                self.button(
                    "queue-retry",
                    Cmd::RetryTab(file.id),
                    tr("Повторить распознавание", "Retry transcription"),
                    cx,
                )
                .w(px(30.))
                .child(icon(AGAIN, t.accent, 15.)),
            );
        }
        Some(
            item.child(
                self.button(
                    "queue-close",
                    Cmd::CloseTab(file.id),
                    tr("Закрыть вкладку", "Close tab"),
                    cx,
                )
                .w(px(27.))
                .child(icon(REMOVE, MUTE, 14.)),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{short_name, visible_range};
    #[test]
    fn tab_names_keep_recording_numbers() {
        assert_eq!(short_name("Дом.ogg", 155., true), "Дом.ogg");
        let label = short_name("Интервью_собеседник_09.wav", 180., false);
        assert!(label.starts_with("Инт") && label.ends_with("09.wav"));
    }

    #[test]
    fn current_tab_stays_visible() {
        for n in [1, 2, 20, 50] {
            for width in [430., 760., 1920.] {
                for i in 0..n {
                    let r = visible_range(n, i, width);
                    assert!(r.contains(&i) && r.end <= n);
                }
            }
        }
        assert!(visible_range(0, 0, 500.).is_empty());
    }
}
