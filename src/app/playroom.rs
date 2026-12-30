//! Один и тот же экран для 42 партий. Команды игр отделены от команд
//! расшифровки. При потере фокуса останавливаем игровые часы до нажатия «Продолжить».
use super::{widgets::*, *};
use crate::arcade::{
    self,
    core::{Action, Tone},
    prizes,
};
use crate::i18n::{tr, tr_format};
pub(super) const PAD: &str = "M5 4H11Q13 4 14 8L15 12Q15 15 12 13L10 11H6L4 13Q1 15 1 12L2 8Q3 4 5 4ZM4 8H7M5.5 6.5V9.5M10 8V8.6M12 7V7.6";
const DICE: &str = "M2 2H14V14H2ZM5 5V5.3M8 8V8.3M11 11V11.3";
const BACK: &str = "M7 3L2 8L7 13M2 8H14";
const LOOP: &str = "M2 3V7H6M2 7A6 6 0 1 1 3 12";
const GIFT: &str = "M2 6H14V9H2ZM3 9V14H13V9M8 6V14M8 6Q1 5 4 2Q7 1 8 6Q9 1 12 2Q15 5 8 6";
const GLYPHS: [&str; 4] = [
    DICE,
    "M8 1L15 8L8 15L1 8ZM8 5L11 8L8 11L5 8Z",
    "M10 1L3 9H8L6 15L13 6H8Z",
    "M1 3H15V12H7L3 15V12H1ZM4 6H12M4 9H9",
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayCmd {
    Home(usize),
    Start(usize),
    Shuffle,
    Pause,
    Act(Action),
    Tool(usize),
    Dismiss,
    CopyTool,
}
use PlayCmd::*;
/// Пустой результат возможен, когда в исходной записи только короткие слова.
/// Сам результат остаётся пустым, подпись зависит от текущего языка.
fn prize_output(value: &str) -> &str {
    if value.is_empty() {
        tr(
            "Для этого инструмента нужен текст с длинными словами.",
            "This tool needs text with longer words.",
        )
    } else {
        value
    }
}

impl Studio {
    pub(super) fn refresh_arcade_language(&mut self, cx: &mut Context<Self>) {
        self.arcade.refresh_language();
        // В деморежиме меняется пример. Из результатов по записи только
        // оценка времени содержит подписи приложения («слов/мин» или «wpm»).
        if let Some((i, _, demo)) = self.preview
            && (demo || i == prizes::SPEAKING_TIME)
        {
            self.game_cmd(Tool(i), cx);
        }
    }

    /// Периодическое обновление не живёт в фоне, если вкладка закрыта,
    /// открыт поиск или текущей игре достаточно ходов мышью.
    fn should_tick(&self) -> bool {
        self.page == Page::Arcade && !self.menu && self.preview.is_none() && self.arcade.ticking()
    }
    pub(super) fn game_timer(&mut self, cx: &mut Context<Self>) {
        if self.arcade_clock || !self.should_tick() {
            return;
        }
        self.arcade_clock = true;
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let keep = view
                    .update(cx, |s, cx| {
                        if s.should_tick() {
                            s.arcade.act(Action::Tick);
                            cx.notify()
                        }
                        s.arcade_clock = s.should_tick();
                        s.arcade_clock
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }
    pub(super) fn game_cmd(&mut self, cmd: PlayCmd, cx: &mut Context<Self>) {
        if self.page != Page::Arcade {
            return;
        }
        if !matches!(cmd, CopyTool) {
            self.preview = None;
        }
        match cmd {
            Home(group) => self.arcade.home(group),
            Start(i) => self.arcade.start(i),
            Shuffle => self.arcade.random(),
            Pause => self.arcade.paused = !self.arcade.paused,
            Act(a) => self.arcade.act(a),
            Tool(i) => {
                if !self.arcade.tools.get(i).copied().unwrap_or(false) {
                    return;
                }
                let text = self.editor.read(cx).text();
                let demo = text.trim().is_empty();
                let source = if demo {
                    tr(
                        "Раз, два, три, проверка связи! Голос голос в эфире. Мы поймали сигнал, теперь ловим удачу.",
                        "One, two, three, sound check! Voice voice on the air. We caught a signal, now let’s get lucky.",
                    )
                } else {
                    text
                };
                self.preview = Some((i, prizes::apply(i, source), demo));
            }
            CopyTool => {
                if let Some((_, output, _)) = &self.preview {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        prize_output(output).to_owned(),
                    ));
                    self.status = tr("Результат скопирован", "Result copied").into()
                }
            }
            Dismiss => {}
        }
        self.game_timer(cx);
        cx.notify();
    }
    pub(super) fn game_key(&self, key: &str) -> Option<PlayCmd> {
        if self.preview.is_some() {
            return (key == "escape").then_some(Dismiss);
        }
        let current = self.arcade.index?;
        if key == "escape" {
            return Some(Home(self.arcade.group));
        }
        if self.arcade.paused {
            return matches!(key, "p" | "space" | "enter").then_some(Pause);
        }
        if self.arcade.frame.finished {
            return (key == "enter").then_some(Start(current));
        }
        Some(match key {
            "up" | "w" => Act(Action::Up),
            "down" | "s" => Act(Action::Down),
            "left" | "a" => Act(Action::Left),
            "right" | "d" => Act(Action::Right),
            "p" => Pause,
            "space" | " " => Act(Action::Space),
            "enter" => Act(Action::Button(0)),
            "1" | "2" | "3" | "4" | "5" => Act(Action::Button((key.as_bytes()[0] - b'1') as usize)),
            _ => return None,
        })
    }

    fn tile(
        &self,
        i: usize,
        title: &str,
        summary: &str,
        tool: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.colors();
        let kind = self.arcade.group.min(3);
        let c = if tool {
            t.accent
        } else {
            [t.accent, BLUE, GREEN, 0xc0adff][kind]
        };
        self.button(
            "arcade-tile",
            Cmd::Game(if tool { Tool(i) } else { Start(i) }),
            "",
            cx,
        )
        .flex_1()
        .min_w_0()
        .h(px(84.))
        .justify_start()
        .bg(rgb(t.panel))
        .px(px(12.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgb(t.line))
        .hover(move |d| d.bg(rgb(t.select)).border_color(rgb(c)))
        .child(
            col()
                .flex_1()
                .gap(px(5.))
                .child(
                    row(14.)
                        .gap(px(6.))
                        .child(icon(if tool { GIFT } else { GLYPHS[kind] }, c, 14.))
                        .child(mono(format!("{:02}", i + 1), 11.).text_color(rgb(c)))
                        .child(space())
                        .child(icon(PLAY, c, 12.)),
                )
                .child(
                    plain(title.to_owned())
                        .truncate()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(dim(summary.to_owned()).truncate()),
        )
    }

    fn soda_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.colors();
        self.button(
            "arcade-soda",
            Cmd::Soda,
            tr("Газировка 3D / Ctrl+Shift+G", "Soda 3D / Ctrl+Shift+G"),
            cx,
        )
        .px(px(8.))
        .h(px(32.))
        .rounded(px(4.))
        .text_size(px(13.))
        .text_color(rgb(t.accent))
        .bg(rgb(t.tint(12)))
        .border_1()
        .border_color(rgb(t.tint(44)))
        .child(icon(crate::soda::CUP, t.accent, 16.))
        .child(tr("Газировка 3D", "Soda 3D"))
    }

    fn catalog_games(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let a = &self.arcade;
        let mut tabs = row(37.)
            .gap(px(3.))
            .w_full()
            .border_b_1()
            .border_color(rgb(t.line));
        for (i, label) in arcade::groups()
            .iter()
            .map(|(name, _)| name.to_string())
            .chain(std::iter::once(tr_format!(
                "Призы  {}/8",
                "Prizes  {}/8",
                a.tools.iter().filter(|x| **x).count()
            )))
            .enumerate()
        {
            tabs = tabs.child(
                self.button("game-group", Cmd::Game(Home(i)), "", cx)
                    .px(px(if width > 700. { 13. } else { 9. }))
                    .h(px(36.))
                    .rounded_none()
                    .border_b_2()
                    .border_color(rgb(if i == a.group { t.accent } else { t.bg }))
                    .text_color(rgb(if i == a.group { t.accent } else { MUTE }))
                    .child(label),
            )
        }
        let mut list = col().gap(px(9.)).py(px(14.)).flex_shrink_0();
        let tools = a.group == arcade::groups().len();
        let indices: Vec<_> = if tools {
            (0..8).filter(|&i| a.tools[i]).collect()
        } else {
            arcade::groups()[a.group].1.clone().collect()
        };
        if tools {
            let hint = tr(
                "Инструменты остаются до выхода. Каждый работает с копией текста и открывается только по нажатию.",
                "Tools stay unlocked until you quit. Click a tool to use it on a copy of the text.",
            );
            list = list
                .child(div().text_color(rgb(MUTE)).child(hint))
                .child(row(48.).child(self.action(
                    "spin",
                    Cmd::Game(Start(0)),
                    tr("В газовый автомат", "Open Gas Slots"),
                    DICE,
                    "",
                    cx,
                )));
        }
        let count = if width >= 1100. {
            4
        } else if width >= 800. {
            3
        } else {
            2
        };
        for chunk in indices.chunks(count) {
            let mut line = row(84.).gap(px(9.)).w_full();
            for &i in chunk {
                let (title, subtitle) = if tools {
                    prizes::list()[i]
                } else {
                    arcade::title(i)
                };
                line = line.child(self.tile(i, title, subtitle, tools, cx));
            }
            for _ in chunk.len()..count {
                line = line.child(space())
            }
            list = list.child(line);
        }
        col()
            .flex_1()
            .px(px(18.))
            .child(
                row(64.)
                    .gap(px(11.))
                    .child(icon(PAD, t.accent, 26.))
                    .child(
                        plain(tr("Аркада", "Arcade"))
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(width >= 640., |d| {
                        d.child(
                            mono(tr_format!("{} игры", "{} games", arcade::COUNT), 13.)
                                .text_color(rgb(t.accent)),
                        )
                    })
                    .child(space())
                    .child(self.soda_button(cx))
                    .child(self.action(
                        "random",
                        Cmd::Game(Shuffle),
                        tr("Мне повезёт", "Surprise me"),
                        DICE,
                        "",
                        cx,
                    )),
            )
            .child(tabs)
            .child(
                div()
                    .id(("arcade-catalog", a.group))
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .child(list),
            )
    }
    pub(super) fn playroom(&self, width: f32, height: f32, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let a = &self.arcade;
        if let Some((i, output, demo)) = &self.preview {
            return col()
                .flex_1()
                .px(px(24.))
                .py(px(10.))
                .gap(px(12.))
                .child(
                    row(40.)
                        .gap(px(10.))
                        .child(
                            self.button(
                                "back-tool",
                                Cmd::Game(Dismiss),
                                tr("Вернуться", "Back"),
                                cx,
                            )
                            .px(px(6.))
                            .child(icon(BACK, t.accent, 16.)),
                        )
                        .child(
                            plain(prizes::list()[*i].0)
                                .text_size(px(19.))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(space())
                        .child(self.action(
                            "copy-tool",
                            Cmd::Game(CopyTool),
                            tr("Скопировать", "Copy"),
                            COPY,
                            "",
                            cx,
                        )),
                )
                .child(dim(if *demo {
                    tr(
                        "Показан пример. Для своего текста сначала откройте запись.",
                        "This is a sample. Open a recording first to use your own text.",
                    )
                } else {
                    tr(
                        "Предпросмотр. Исходная расшифровка сохранена без изменений.",
                        "Preview. Your original transcript is unchanged.",
                    )
                }))
                .child(
                    div()
                        .id("bonus-text")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(px(20.))
                        .bg(rgb(t.panel))
                        .rounded(px(8.))
                        .text_size(px(16.))
                        .line_height(px(25.))
                        .child(prize_output(output).to_owned()),
                );
        }
        let Some(i) = a.index else {
            return self.catalog_games(width, cx);
        };
        let frame = &a.frame;
        // В узком окне оставляем стрелки с подсказками и полное название новой игры.
        let wide = width >= 760.;
        let header = row(49.)
            .gap(px(if wide { 9. } else { 5. }))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                self.button(
                    "exit-round",
                    Cmd::Game(Home(a.group)),
                    tr("Завершить партию / Esc", "End game / Esc"),
                    cx,
                )
                .px(px(7.))
                .child(icon(BACK, t.accent, 14.))
                .when(wide, |d| d.child(tr("Игры", "Games"))),
            )
            .child(
                plain(arcade::title(i).0)
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.)),
            )
            .child(space())
            .child(self.soda_button(cx))
            .when(!frame.finished, |d| {
                d.child(
                    self.button("pause", Cmd::Game(Pause), tr("Пауза / P", "Pause / P"), cx)
                        .px(px(8.))
                        .child(if a.paused {
                            tr("Продолжить", "Resume")
                        } else {
                            tr("Пауза", "Pause")
                        }),
                )
            })
            .child(
                self.button(
                    "retry",
                    Cmd::Game(Start(i)),
                    tr("Новая партия", "New game"),
                    cx,
                )
                .px(px(7.))
                .child(icon(LOOP, t.accent, 14.))
                .when(wide, |d| d.child(tr("Заново", "Restart"))),
            )
            .child(
                self.button(
                    "next",
                    Cmd::Game(Shuffle),
                    tr("Случайная игра", "Random game"),
                    cx,
                )
                .w(px(30.))
                .child(icon(DICE, t.accent, 17.)),
            );
        let mut body = col().flex_shrink_0().py(px(10.)).gap(px(9.)).items_center();
        if a.paused {
            body = body
                .child(row(120.).child(plain(tr("Пауза", "Pause")).text_size(px(26.))))
                .child(self.action(
                    "resume",
                    Cmd::Game(Pause),
                    tr("Продолжить", "Resume"),
                    PLAY,
                    "P",
                    cx,
                ));
        } else {
            body = body.child(
                div()
                    .w_full()
                    .text_center()
                    .text_color(rgb(MUTE))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .child(frame.prompt.clone()),
            );
            let cols = frame.cols.max(1);
            let rows = frame.cells.len().div_ceil(cols).max(1);
            let side = ((height - 332.) / rows as f32 - 4.)
                .clamp(23., 68.)
                .min((width - 52.) / cols as f32 - 4.);
            let max_chars = frame
                .cells
                .iter()
                .map(|x| x.text.chars().count())
                .max()
                .unwrap_or(1);
            let cell_width = side
                .max(22. + max_chars as f32 * 10.)
                .min((width - 52.) / cols as f32 - 4.);
            let font = (side * 0.52).clamp(13., if max_chars >= 4 { 18. } else { 27. });
            let mut grid = col()
                .gap(px(4.))
                .items_center()
                .p(px(6.))
                .rounded(px(9.))
                .bg(rgb(t.panel))
                .flex_shrink_0();
            for (r, chunk) in frame.cells.chunks(cols).enumerate() {
                let mut line = row(side).gap(px(4.));
                for (j, cell) in chunk.iter().enumerate() {
                    let (bg, fg) = match cell.tone {
                        Tone::Plain => (t.select, TEXT),
                        Tone::Muted => (t.bg, MUTE),
                        Tone::Accent => (t.accent, 0x14151a),
                        Tone::Blue => (0x253e59, 0xafdbff),
                        Tone::Good => (0x204538, 0x93f1c0),
                        Tone::Bad => (0x592f39, 0xffb3bc),
                    };
                    line = line.child(
                        self.button("board", Cmd::Game(Act(Action::Cell(r * cols + j))), "", cx)
                            .w(px(cell_width))
                            .h(px(side))
                            .rounded(px(4.))
                            .bg(rgb(bg))
                            .text_color(rgb(fg))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(font))
                            .line_height(px(side))
                            .border_1()
                            .border_color(rgb(bg))
                            .hover(move |d| d.bg(rgb(bg)).border_color(rgb(TEXT)))
                            .child(plain(cell.text.clone()).truncate().min_w_0()),
                    );
                }
                grid = grid.child(line);
            }
            if !frame.cells.is_empty() {
                body = body.child(grid)
            }
            if !frame.status.is_empty() {
                body = body.child(
                    div()
                        .w_full()
                        .text_center()
                        .text_color(rgb(if frame.finished { t.accent } else { TEXT }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .child(frame.status.clone()),
                )
            }
            if !frame.buttons.is_empty() {
                let mut buttons = row(35.).gap(px(7.));
                for (j, label) in frame.buttons.iter().enumerate() {
                    buttons = buttons.child(
                        self.button("control", Cmd::Game(Act(Action::Button(j))), "", cx)
                            .px(px(12.))
                            .h(px(34.))
                            .border_1()
                            .border_color(rgb(t.tint(40)))
                            .bg(rgb(t.tint(12)))
                            .text_color(rgb(t.accent))
                            .child(label.clone()),
                    );
                }
                body = body.child(buttons)
            }
            if let Some(prize) = a.prize() {
                body = body.child(
                    row(42.)
                        .gap(px(10.))
                        .child(icon(GIFT, GREEN, 19.))
                        .child(plain(prizes::list()[prize].0).text_color(rgb(GREEN)))
                        .child(self.action(
                            "prize",
                            Cmd::Game(Tool(prize)),
                            tr("Открыть приз", "Open prize"),
                            PLAY,
                            "",
                            cx,
                        )),
                )
            }
            if frame.finished {
                body = body.child(self.action(
                    "again",
                    Cmd::Game(Start(i)),
                    tr("Ещё партия", "Play again"),
                    LOOP,
                    "Enter",
                    cx,
                ));
            }
        }
        col()
            .flex_1()
            .px(px(18.))
            .child(header)
            .child(
                div()
                    .id(("board-scroll", i))
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .child(body),
            )
            .child(
                row(35.)
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .child(
                        plain(frame.score.clone())
                            .truncate()
                            .min_w_0()
                            .text_color(rgb(t.accent)),
                    )
                    .child(space())
                    .child(dim(tr(
                        "1–5   Кнопки     P   Пауза     Esc   Игры",
                        "1–5   Buttons     P   Pause     Esc   Games",
                    ))),
            )
    }
}
