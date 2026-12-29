//! Один и тот же экран для 42 партий. Команды игр отделены от команд
//! расшифровки. При потере фокуса останавливаем игровые часы до нажатия «Продолжить».
use super::{widgets::*, *};
use crate::arcade::{
    self,
    core::{Action, Tone},
    prizes,
};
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
impl Studio {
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
                    "Раз, два, три, проверка связи! Голос голос в эфире. Мы поймали сигнал, теперь ловим удачу."
                } else {
                    text
                };
                let mut value = prizes::apply(i, source);
                if value.is_empty() {
                    value = "Для этого инструмента нужен текст с длинными словами.".into()
                }
                self.preview = Some((i, value, demo));
            }
            CopyTool => {
                if let Some((_, output, _)) = &self.preview {
                    cx.write_to_clipboard(ClipboardItem::new_string(output.clone()));
                    self.status = "Результат скопирован".into()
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
    fn catalog_games(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let a = &self.arcade;
        let mut tabs = row(37.)
            .gap(px(3.))
            .w_full()
            .border_b_1()
            .border_color(rgb(t.line));
        for (i, label) in arcade::GROUPS
            .iter()
            .map(|(name, _)| name.to_string())
            .chain(std::iter::once(format!(
                "Призы  {}/8",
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
        let tools = a.group == arcade::GROUPS.len();
        let indices: Vec<_> = if tools {
            (0..8).filter(|&i| a.tools[i]).collect()
        } else {
            arcade::GROUPS[a.group].1.clone().collect()
        };
        if tools {
            list=list.child(div().text_color(rgb(MUTE)).child("Инструменты остаются до выхода. Каждый работает с копией текста и открывается только по нажатию."))
                .child(row(48.).child(self.action("spin",Cmd::Game(Start(0)),"В газовый автомат",DICE,"",cx)));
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
                    prizes::LIST[i]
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
                        plain("Аркада")
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(mono(format!("{} игры", arcade::COUNT), 13.).text_color(rgb(t.accent)))
                    .child(space())
                    .child(self.action("random", Cmd::Game(Shuffle), "Мне повезёт", DICE, "", cx)),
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
                            self.button("back-tool", Cmd::Game(Dismiss), "Вернуться", cx)
                                .px(px(6.))
                                .child(icon(BACK, t.accent, 16.)),
                        )
                        .child(
                            plain(prizes::LIST[*i].0)
                                .text_size(px(19.))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(space())
                        .child(self.action(
                            "copy-tool",
                            Cmd::Game(CopyTool),
                            "Скопировать",
                            COPY,
                            "",
                            cx,
                        )),
                )
                .child(dim(if *demo {
                    "Показан пример. Для своего текста сначала откройте запись."
                } else {
                    "Предпросмотр. Исходная расшифровка сохранена без изменений."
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
                        .child(output.clone()),
                );
        }
        let Some(i) = a.index else {
            return self.catalog_games(width, cx);
        };
        let frame = &a.frame;
        let header = row(49.)
            .gap(px(9.))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                self.button(
                    "exit-round",
                    Cmd::Game(Home(a.group)),
                    "Завершить партию / Esc",
                    cx,
                )
                .px(px(7.))
                .child(icon(BACK, t.accent, 14.))
                .child("Игры"),
            )
            .child(
                plain(arcade::title(i).0)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.)),
            )
            .child(space())
            .when(!frame.finished, |d| {
                d.child(
                    self.button("pause", Cmd::Game(Pause), "Пауза / P", cx)
                        .px(px(8.))
                        .child(if a.paused {
                            "Продолжить"
                        } else {
                            "Пауза"
                        }),
                )
            })
            .child(
                self.button("retry", Cmd::Game(Start(i)), "Новая партия", cx)
                    .px(px(7.))
                    .child(icon(LOOP, t.accent, 14.))
                    .child("Заново"),
            )
            .child(
                self.button("next", Cmd::Game(Shuffle), "Случайная игра", cx)
                    .w(px(30.))
                    .child(icon(DICE, t.accent, 17.)),
            );
        let mut body = col().flex_shrink_0().py(px(10.)).gap(px(9.)).items_center();
        if a.paused {
            body = body
                .child(row(120.).child(plain("Пауза").text_size(px(26.))))
                .child(self.action("resume", Cmd::Game(Pause), "Продолжить", PLAY, "P", cx));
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
                        .child(plain(prizes::LIST[prize].0).text_color(rgb(GREEN)))
                        .child(self.action(
                            "prize",
                            Cmd::Game(Tool(prize)),
                            "Открыть приз",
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
                    "Ещё партия",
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
                    .child(dim("1–5   Кнопки     P   Пауза     Esc   Игры")),
            )
    }
}
