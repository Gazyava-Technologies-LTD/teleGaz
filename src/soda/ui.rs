//! Руку и камеру ведём в координатах окна, а симулятор получает радиусы
//! стакана. Screen обновляется отдельно от обеих панелей со списками.
use super::*;
use crate::app::widgets::{col, icon, mono, plain, row, space};
use MixCmd::*;
const FG: u32 = 0xf0f4f8;
const SOFT: u32 = 0xa9b8cb;
const MINT: u32 = 0x70e2c8;
const GOLD: u32 = 0xffcf73;
const TWIST: &str = "M9 10L13 1M9 7C15 7 16 11 8 11C0 11 -1 7 6 7M11 13L14 11L11 9";
const DICE: &str = "M2 2H14V14H2ZM5 5H5.4M11 5H10.6M8 8H8.4M5 11H5.4M11 11H10.6";
const BACK: &str = "M6 3L2 7L6 11M2 7H10Q15 7 13 13";
const STAR: &str = "M8 1L10 6L15 6L11 9.5L12.5 15L8 12L3.5 15L5 9.5L1 6L6 6Z";
const TICK: &str = "M2 8L6 12L14 4";
fn ml(v: u16) -> String {
    format!("{} {}", v, tr("мл", "ml"))
}

fn hand_hint() -> &'static str {
    tr(
        "Наведи на рот · Удерживай ЛКМ · Enter автоподача",
        "Aim at the mouth · Hold LMB · Enter to auto-pour",
    )
}

impl SceneLayout {
    /// Начало координат гостя — центр всей проекции. В обоих направлениях
    /// единица равна половине высоты. При открытии зала расширяется только
    /// диапазон X, а форма зоны попадания в рот остаётся прежней.
    fn aim(&self, p: Point<Pixels>) -> Option<(f32, f32)> {
        let dx = f32::from(p.x) - self.center_x;
        let dy = f32::from(p.y) - self.center_y;
        if self.height <= 0. || dx.abs() > self.width * 0.5 || dy.abs() > self.height * 0.5 {
            return None;
        }
        let scale = 2. / self.height;
        Some((dx * scale, dy * scale))
    }
}

/// Сцена выровнена по центру между двумя панелями. Используем те же размеры,
/// что и Screen, включая свободное место над или сбоку от изображения.
struct GestureSpace {
    x: f32,
    y: f32,
    radius: f32,
}
impl GestureSpace {
    fn new(width: f32, height: f32, room: bool) -> Self {
        let layout = fit_scene(width, height, room);
        Self {
            x: layout.center_x,
            // Середина стакана в проекции рендера — 49% высоты картинки.
            y: layout.center_y - layout.height * 0.01,
            radius: (155. * layout.height / render::H as f32).max(1.),
        }
    }

    fn from_window(w: &Window, room: bool) -> Self {
        let bounds = w.viewport_size();
        Self::new(bounds.width.into(), bounds.height.into(), room)
    }

    fn local(&self, position: Point<Pixels>) -> (f32, f32) {
        (
            (f32::from(position.x) - self.x) / self.radius,
            (f32::from(position.y) - self.y) / self.radius,
        )
    }

    /// Цилиндр с эллиптическими краями. Попадание проверяем один раз,
    /// когда захватываем стакан. После этого руку можно увести за край.
    fn inside(x: f32, y: f32, pitch: f32) -> bool {
        let (sin, cos) = pitch.sin_cos();
        let edge = (1. - x * x).max(0.).sqrt();
        x.abs() <= 1. && y.abs() <= 1.4 * cos + edge * sin
    }
}
fn label(text: impl Into<SharedString>) -> Div {
    plain(text).text_size(px(12.)).text_color(rgb(SOFT))
}
fn chip(id: usize, n: f32) -> Div {
    let c = item(id).color;
    div()
        .size(px(n))
        .flex_shrink_0()
        .bg(rgb(c))
        .rounded(px(if id < 84 { n } else { 3. }))
        .border_1()
        .border_color(rgba(0xffffff52))
        .child(
            div()
                .mt(px(n * 0.13))
                .ml(px(n * 0.18))
                .w(px(n * 0.44))
                .h(px(n * 0.2))
                .rounded_full()
                .bg(rgba(0xffffff84)),
        )
}

/// Одного отдельного Screen недостаточно. Обычный дочерний div строится
/// при каждой перерисовке окна. Кэшируем обе тяжёлые панели как самостоятельные
/// представления с известными размерами. Команды и счётчики Bar обновляют
/// их через notify, а следующая картинка Screen не затрагивает список из 42 строк.
pub(super) struct SidePanel {
    bar: WeakEntity<Bar>,
    build: fn(&Bar, &mut Context<Bar>) -> Div,
}
impl SidePanel {
    pub(super) fn ingredients(bar: &Entity<Bar>, cx: &mut Context<Self>) -> Self {
        Self::new(bar, Bar::ingredients, cx)
    }

    pub(super) fn recipe(bar: &Entity<Bar>, cx: &mut Context<Self>) -> Self {
        Self::new(bar, Bar::counter, cx)
    }

    fn new(
        bar: &Entity<Bar>,
        build: fn(&Bar, &mut Context<Bar>) -> Div,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(bar, |_, _, cx| cx.notify()).detach();
        Self {
            bar: bar.downgrade(),
            build,
        }
    }
}
impl Render for SidePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.bar
            .update(cx, |bar, cx| (self.build)(bar, cx))
            .unwrap_or_else(|_| div())
    }
}

impl Bar {
    fn aim_position(&self, p: Point<Pixels>, w: &Window, cx: &Context<Self>) -> Option<(f32, f32)> {
        let size = w.viewport_size();
        fit_scene(
            size.width.into(),
            size.height.into(),
            self.screen.read(cx).room,
        )
        .aim(p)
    }

    fn begin_drag(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        if e.button == MouseButton::Left && self.aiming() {
            let Some((x, y)) = self.aim_position(e.position, w, cx) else {
                return;
            };
            self.glass.aim_at(x, y, true);
            cx.notify();
        } else if e.button == MouseButton::Left && self.glass.serving <= 0. {
            let (x, y) = GestureSpace::from_window(w, self.screen.read(cx).room).local(e.position);
            if !GestureSpace::inside(x, y, self.glass.pitch) {
                return;
            }
            self.glass.drag(x, y, 0., 0.);
            cx.notify();
        }
        self.drag = Some(e.position);
        self.wake();
    }

    fn move_drag(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.aiming() && e.pressed_button != Some(MouseButton::Right) {
            // Перемещение без кнопки только прицеливает. Не начинаем лить,
            // если пользователь нажал кнопку над панелью и отвёл мышь на сцену.
            let down = self.drag.is_some() && e.pressed_button == Some(MouseButton::Left);
            if !down {
                self.end_drag(cx);
            }
            if let Some((x, y)) = self.aim_position(e.position, w, cx) {
                self.glass.aim_at(x, y, down);
                if down {
                    self.drag = Some(e.position);
                }
            } else if self.glass.pouring {
                self.end_drag(cx);
            }
            return;
        }
        let Some(from) = self.drag else { return };
        let Some(button @ (MouseButton::Left | MouseButton::Right)) = e.pressed_button else {
            self.end_drag(cx);
            return;
        };
        let dx = f32::from(e.position.x - from.x);
        let dy = f32::from(e.position.y - from.y);
        self.drag = Some(e.position);
        self.wake();
        // При наклоне палочка пропадает, но ЛКМ продолжает управлять
        // стаканом до отпускания, в том числе за границами его силуэта.
        if button == MouseButton::Right || self.glass.serving > 0. {
            // Камера принимает приращения в пикселях при любом масштабе сцены.
            self.glass.rotate(dx, dy);
        } else {
            let map = GestureSpace::from_window(w, self.screen.read(cx).room);
            let (x, y) = map.local(e.position);
            self.glass.drag(x, y, dx / map.radius, dy / map.radius);
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() || (self.aiming() && self.glass.pouring) {
            self.glass.release();
            self.wake();
            cx.notify();
        }
    }

    fn pour_meter(&self) -> String {
        let unit = tr("мл", "ml");
        format!(
            "{} {:.0} {unit}   ·   {} {:.0} {unit}",
            tr("В стакане", "In cup"),
            self.glass.volume.max(0.),
            tr("Мимо", "Missed"),
            self.glass.missed.max(0.)
        )
    }

    fn button(&self, cmd: MixCmd, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.colors();
        div()
            .id(SharedString::from(format!("bar-{cmd:?}")))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .flex_shrink_0()
            .h(px(32.))
            .rounded(px(6.))
            .px(px(9.))
            .whitespace_nowrap()
            .cursor_pointer()
            .text_color(rgb(if on { t.accent } else { FG }))
            .text_size(px(13.))
            .bg(rgb(if on { t.tint(16) } else { t.panel }))
            .hover(move |d| d.bg(rgb(t.tint(22))))
            .on_click(cx.listener(move |bar, _, _, cx| bar.act(cmd, cx)))
    }
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        row(57.)
            .w_full()
            .bg(rgb(t.chrome))
            .border_b_1()
            .border_color(rgb(t.line))
            .gap(px(14.))
            .px(px(16.))
            .child(
                row(33.)
                    .w(px(33.))
                    .justify_center()
                    .rounded(px(8.))
                    .bg(rgb(t.tint(14)))
                    .child(icon(CUP, t.accent, 20.)),
            )
            .child(
                plain(title())
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(18.)),
            )
            .child(mono("teleGaz", 12.).text_color(rgb(SOFT)))
            .child(
                self.button(Room, false, cx)
                    .border_1()
                    .border_color(rgb(t.tint(34)))
                    .text_color(rgb(t.accent))
                    .child(tr("Зал · F4", "Room · F4")),
            )
            .child(space())
            .child(
                row(38.)
                    .p(px(3.))
                    .gap(px(2.))
                    .rounded(px(7.))
                    .bg(rgb(t.bg))
                    .child(
                        self.button(Orders(false), !self.orders, cx)
                            .child(tr("Свободный микс", "Free mix")),
                    )
                    .child(
                        self.button(Orders(true), self.orders, cx)
                            .child(tr("Заказы", "Orders")),
                    ),
            )
            .child(space())
            .child(label(format!(
                "{}  {}",
                tr("Подано", "Served"),
                self.book.served
            )))
            .child(
                row(28.)
                    .gap(px(5.))
                    .child(icon(STAR, GOLD, 14.))
                    .child(mono(self.book.points.to_string(), 14.).text_color(rgb(GOLD))),
            )
    }
    fn ingredients(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let tabs = [
            tr("Напитки", "Drinks"),
            tr("Сиропы", "Syrups"),
            tr("Начинки", "Toppings"),
        ];
        let which = self.shelf;
        let dose = |half| ml(Dose::new(which * 42, half).ml);
        let shelf = col()
            .id("shelf")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(STOCK[which].iter().enumerate().map(|(i, info)| {
                let id = which * 42 + i;
                let on = self.selected == Some(id);
                let qty = amount(&self.glass.contents, id);
                self.button(Add(id), on, cx)
                    .w_full()
                    .justify_start()
                    .h(px(38.))
                    .gap(px(10.))
                    .child(chip(id, 16.))
                    .child(plain(info.name()).truncate().min_w_0())
                    .child(space())
                    .when(qty > 0, |d| {
                        d.child(
                            mono(
                                if which == 2 {
                                    format!("×{qty}")
                                } else {
                                    ml(qty)
                                },
                                11.,
                            )
                            .text_color(rgb(MINT)),
                        )
                    })
                    .child(icon(
                        "M8 3V13M3 8H13",
                        if on { t.accent } else { SOFT },
                        12.,
                    ))
            }));
        col()
            .h_full()
            .w(px(260.))
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .px(px(10.))
            .py(px(10.))
            .border_r_1()
            .border_color(rgb(t.line))
            .child(row(38.).p(px(3.)).rounded(px(8.)).bg(rgb(t.bg)).children(
                tabs.into_iter().enumerate().map(|(i, name)| {
                    self.button(Shelf(i), i == which, cx)
                        .flex_1()
                        .px(px(4.))
                        .child(name)
                }),
            ))
            .child(
                row(42.)
                    .px(px(6.))
                    .justify_between()
                    .child(label(if which == 2 {
                        tr("Одна порция за клик", "One portion per click")
                    } else {
                        tr("Порция", "Measure")
                    }))
                    .when(which < 2, |d| {
                        d.child(row(28.).gap(px(3.)).children([true, false].into_iter().map(
                            |half| {
                                self.button(Measure(half), half == self.half, cx)
                                    .h(px(26.))
                                    .text_size(px(12.))
                                    .child(dose(half))
                            },
                        )))
                    }),
            )
            .child(shelf)
            .child(
                row(30.)
                    .mt(px(6.))
                    .px(px(6.))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .justify_between()
                    .child(label(tr("Нажмите, чтобы добавить", "Click to add")))
                    .child(mono("42", 12.).text_color(rgb(t.accent))),
            )
    }

    fn counter(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let mix = &self.glass.contents;
        // Рецепт содержит и ожидающие порции. Полоска и счётчик отражают
        // фактический объём жидкости, даже при переливе и во время подачи.
        let volume = self.glass.volume.max(0.);
        let puddle = self.glass.puddle.max(0.);
        let mut left = volume.min(MAX_ML);
        let mut ticket = col().gap(px(2.)).mb(px(5.)).flex_shrink_0();
        if self.orders {
            ticket = ticket.child(
                row(30.)
                    .justify_between()
                    .child(
                        plain(tr("Заказ", "Order"))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.)),
                    )
                    .child(
                        self.button(Skip, false, cx)
                            .h(px(26.))
                            .text_color(rgb(SOFT))
                            .child(tr("Пропустить", "Skip")),
                    ),
            );
            for d in self.ticket {
                let got = amount(mix, d.id);
                let exact = got == d.ml.max(1);
                ticket = ticket.child(
                    self.button(Find(d.id), false, cx)
                        .justify_start()
                        .w_full()
                        .h(px(28.))
                        .px(px(0.))
                        .child(chip(d.id, 12.))
                        .child(plain(item(d.id).name()).truncate().min_w_0())
                        .child(space())
                        .child(label(if d.ml == 0 { "×1".into() } else { ml(d.ml) }))
                        .child(icon(
                            if exact { TICK } else { "M6 4L10 8L6 12" },
                            if exact { MINT } else { SOFT },
                            14.,
                        )),
                );
            }
            ticket = ticket
                .child(
                    row(27.)
                        .justify_between()
                        .child(label(format!(
                            "{}  {}",
                            tr("Серия", "Streak"),
                            self.score_streak
                        )))
                        .child(label(format!(
                            "{}  {}",
                            tr("Рекорд", "Best"),
                            self.book.best
                        ))),
                )
                .child(div().h(px(1.)).bg(rgb(t.line)));
        }
        let history = col()
            .id("recipe")
            .min_h_0()
            .flex_1()
            .overflow_y_scroll()
            .track_scroll(&self.history_scroll)
            .when(mix.is_empty(), |d| {
                d.child(label(tr("Стакан пока пуст", "The cup is empty")).mt(px(12.)))
            })
            .children(mix.iter().map(|d| {
                row(29.)
                    .gap(px(9.))
                    .child(chip(d.id, 13.))
                    .child(plain(item(d.id).name()).truncate().min_w_0())
                    .child(space())
                    .child(
                        mono(
                            if d.ml > 0 {
                                ml(d.ml)
                            } else {
                                String::from("×1")
                            },
                            12.,
                        )
                        .text_color(rgb(SOFT)),
                    )
            }));
        col()
            .h_full()
            .w(px(250.))
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .px(px(14.))
            .py(px(9.))
            .border_l_1()
            .border_color(rgb(t.line))
            .child(ticket)
            .child(
                row(30.)
                    .justify_between()
                    .child(
                        plain(tr("В стакане", "In the cup"))
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        mono(format!("{volume:.0} / {}", ml(MAX_ML as u16)), 12.)
                            .text_color(rgb(t.accent)),
                    ),
            )
            .child(
                row(20.)
                    .justify_between()
                    .child(label(if self.glass.manual {
                        tr("Мимо", "Missed")
                    } else {
                        tr("На полу", "On the floor")
                    }))
                    .child(
                        mono(
                            format!(
                                "{:.0} {}",
                                if self.glass.manual {
                                    self.glass.missed
                                } else {
                                    puddle
                                },
                                tr("мл", "ml")
                            ),
                            12.,
                        )
                        .text_color(rgb(
                            if self.glass.manual && self.glass.missed > self.glass.serve_ml * 0.15 {
                                0xff9978
                            } else if puddle >= 0.5 {
                                GOLD
                            } else {
                                SOFT
                            },
                        )),
                    ),
            )
            .child(
                row(6.)
                    .my(px(7.))
                    .w_full()
                    .rounded_full()
                    .bg(rgb(t.line))
                    .overflow_hidden()
                    .children(mix.iter().filter(|d| d.ml != 0).map(|d| {
                        let poured = (d.ml as f32).min(left);
                        left -= poured;
                        div()
                            .h_full()
                            .w(relative(poured / MAX_ML))
                            .bg(rgb(item(d.id).color))
                    })),
            )
            .child(history)
            .child(
                row(36.)
                    .gap(px(4.))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .child(
                        self.button(Undo, false, cx)
                            .flex_1()
                            .child(icon(BACK, SOFT, 14.))
                            .child(tr("Отменить", "Undo")),
                    )
                    .child(
                        self.button(Clear, false, cx)
                            .flex_1()
                            .text_color(rgb(SOFT))
                            .child(tr("Очистить", "Clear")),
                    ),
            )
            .child(
                row(38.)
                    .gap(px(5.))
                    .child(
                        self.button(Star, false, cx)
                            .px(px(4.))
                            .flex_1()
                            .child(icon(STAR, GOLD, 14.))
                            .child(tr("Запомнить", "Save mix")),
                    )
                    .child(
                        self.button(Recall, false, cx)
                            .px(px(4.))
                            .flex_1()
                            .when(self.book.favorite.is_empty(), |d| d.opacity(0.4))
                            .child(tr("Повторить", "Replay")),
                    ),
            )
            .child(
                self.button(Serve, true, cx)
                    .w_full()
                    .mt(px(8.))
                    .h(px(38.))
                    .bg(rgb(t.accent))
                    .text_color(rgb(0x12161a))
                    .hover(|d| d.bg(rgb(0xffedcd)))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(15.))
                    .child(icon(CUP, 0x15191d, 18.))
                    .child(if self.aiming() {
                        tr("Автоподача · Enter", "Auto-pour · Enter")
                    } else if self.glass.serving > 0. {
                        tr("Подача…", "Serving…")
                    } else {
                        tr("Разлить газяву", "Serve the fizz")
                    }),
            )
            .when(self.glass.serving <= 0., |d| {
                d.child(
                    self.button(PourByHand, false, cx)
                        .w_full()
                        .h(px(30.))
                        .mt(px(5.))
                        .border_1()
                        .border_color(rgb(t.tint(40)))
                        .text_color(rgb(t.accent))
                        .child(tr("Подать самому · F5", "Pour by hand · F5")),
                )
            })
    }
    /// Единственный экземпляр Screen сохраняет последний кадр, счётчик FPS
    /// и управление камерой даже при переходе из миксера в обзор зала.
    fn scene(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("glass")
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .cursor(if self.aiming() {
                CursorStyle::Crosshair
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::begin_drag))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::begin_drag))
            .on_mouse_exit(cx.listener(|bar, _, _, cx| {
                if bar.aiming() {
                    bar.end_drag(cx);
                }
            }))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|bar, _, _, cx| bar.end_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|bar, _, _, cx| bar.end_drag(cx)),
            )
            .child(self.screen.clone())
    }

    fn room_view(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let shortcut = |key: &'static str, text: &'static str| {
            row(30.)
                .gap(px(6.))
                .child(mono(key, 12.).text_color(rgb(t.accent)))
                .child(plain(text).text_size(px(12.)))
        };
        let controls = row(46.)
            // События этой полоски не должны наклонять стакан за ней.
            .occlude()
            .px(px(8.))
            .pr(px(16.))
            .gap(px(17.))
            .rounded(px(9.))
            .bg(rgba(0x0b1019d9))
            .border_1()
            .border_color(rgba(0xffffff30))
            .child(
                self.button(Room, true, cx)
                    .bg(rgb(t.tint(20)))
                    .child(icon(BACK, t.accent, 14.))
                    .child(tr("Вернуться", "Back"))
                    .child(
                        mono(if self.glass.manual { "F4" } else { "Esc" }, 11.)
                            .text_color(rgb(SOFT)),
                    ),
            )
            .child(shortcut(tr("ПКМ", "RMB"), tr("Камера", "Orbit")))
            .when(self.glass.manual && self.glass.serving > 0., |d| {
                d.child(
                    col()
                        .gap(px(1.))
                        .child(
                            plain(if self.aiming() {
                                hand_hint()
                            } else {
                                tr("Автоподача…", "Finishing…")
                            })
                            .text_size(px(12.)),
                        )
                        .child(mono(self.pour_meter(), 12.).text_color(rgb(MINT))),
                )
            })
            .when(self.aiming(), |d| {
                d.child(
                    self.button(PourByHand, false, cx)
                        .text_color(rgb(t.accent))
                        .child(tr("Долить · F5", "Finish · F5")),
                )
            })
            .when(self.glass.serving <= 0., |d| {
                d.child(shortcut(tr("Пробел", "Space"), tr("Мешать", "Stir")))
                    .child(shortcut("Enter", tr("Подать", "Serve")))
                    .child(
                        self.button(PourByHand, false, cx)
                            .text_color(rgb(t.accent))
                            .child(tr("Вручную · F5", "By hand · F5")),
                    )
            });
        col()
            .relative()
            .size_full()
            .bg(rgb(0x101521))
            .child(self.scene(cx))
            .when(
                self.glass.serving <= 0.
                    && matches!(
                        self.notice,
                        Notice::Served(_, _)
                            | Notice::Wait
                            | Notice::NeedDrink
                            | Notice::WriteError
                    ),
                |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(67.))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .child(
                                plain(self.status())
                                    .bg(rgba(0x0b1019d9))
                                    .rounded(px(7.))
                                    .px(px(14.))
                                    .py(px(6.)),
                            ),
                    )
                },
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(14.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(controls),
            )
    }

    fn view(&self, cx: &mut Context<Self>) -> Div {
        let t = self.colors();
        let glass = &self.glass;
        let state = if self.aiming() {
            hand_hint()
        } else if glass.manual && glass.serving > 0. {
            tr("Завершаем подачу…", "Finishing the pour…")
        } else if glass.serving > 0. {
            tr(
                "Подача · ЛКМ или ПКМ — камера",
                "Serving · LMB or RMB to orbit",
            )
        } else if glass.spill >= 0.001 {
            tr(
                "Перелив · лишнее льётся на пол",
                "Overflow · spilling onto the floor",
            )
        } else if glass.stick.is_some() {
            tr(
                "По кругу — мешать · к краю — разлить",
                "Circle to stir · pull to the edge to spill",
            )
        } else if glass.spout.is_some() {
            tr("Наливаем · можно мешать ЛКМ", "Pouring · hold LMB to stir")
        } else {
            tr(
                "ЛКМ мешать · ПКМ камера · F3 FPS · F6 SSAA",
                "LMB stir · RMB orbit · F3 FPS · F6 SSAA",
            )
        };
        col()
            .min_w_0()
            .h_full()
            .flex_1()
            .bg(rgb(0x101521))
            .child(row(37.).justify_center().child(label(state)))
            .child(self.scene(cx))
            .child(
                row(58.)
                    .gap(px(7.))
                    .justify_center()
                    .child(
                        self.button(Double, glass.double, cx)
                            .px(px(7.))
                            .text_size(px(12.))
                            .child(icon(CUP, if glass.double { t.accent } else { SOFT }, 14.))
                            .child(tr("Дабл кап", "Double cup")),
                    )
                    .child(
                        self.button(Stir, false, cx)
                            .px(px(7.))
                            .text_size(px(12.))
                            .child(icon(TWIST, MINT, 14.))
                            .child(tr("Мешать", "Stir")),
                    )
                    .child(
                        self.button(Random, false, cx)
                            .px(px(7.))
                            .text_size(px(12.))
                            .child(icon(DICE, GOLD, 14.))
                            .child(tr("Случайный", "Shuffle")),
                    ),
            )
    }
    fn status(&self) -> String {
        use Notice::*;
        if self.glass.serving > 0. {
            return self.pour_meter();
        }
        let result = if matches!(self.notice, Served(_, _)) && self.glass.missed > 0. {
            format!(
                "  ·  {} {:.0} {}",
                tr("Мимо", "Missed"),
                self.glass.missed,
                tr("мл", "ml")
            )
        } else {
            String::new()
        };
        match self.notice {
            Mix => tr(
                "Мешайте кругами, встряхните рывком или тяните к краю, чтобы разлить.",
                "Circle to stir, flick to shake or pull to the edge to spill.",
            )
            .into(),
            Wait => tr(
                "Подождите, пока закончится налив.",
                "Wait for the pour to finish.",
            )
            .into(),
            TooFull => tr("Очередь порций заполнена.", "The pour queue is full.").into(),
            TooMany => tr(
                "Больше начинки не поместится.",
                "No room for more toppings.",
            )
            .into(),
            NeedDrink => tr("Сначала налейте напиток.", "Pour a drink first.").into(),
            Served(Some(n), p) => format!(
                "{}   {n}/5    +{p}{result}    ·    {}",
                tr("Заказ", "Rating"),
                tr("Новый рецепт справа", "New order on the right")
            ),
            Served(None, _) => format!(
                "{}{result}",
                tr(
                    "Газява подана! Можно собирать новый микс.",
                    "Served! Time for another mix.",
                )
            ),
            Saved => tr(
                "Рецепт сохранён. Нажмите «Повторить», чтобы налить его снова.",
                "Recipe saved. Press Replay to pour it again.",
            )
            .into(),
            WriteError => tr(
                "Не удалось сохранить рекорд и рецепт на диске.",
                "Could not save your score and recipe on disk.",
            )
            .into(),
            Order => tr(
                "Нажмите на ингредиент в заказе, чтобы найти его слева.",
                "Click an ingredient in the order to find it on the left.",
            )
            .into(),
            Stirred => tr(
                "Вихрь смешивает слои.",
                "The whirlpool is mixing the layers.",
            )
            .into(),
        }
    }
}
impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.colors();
        let side = |width| {
            StyleRefinement::default()
                .w(px(width))
                .h_full()
                .flex_shrink_0()
        };
        let root = col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(t.bg))
            .font_family("Segoe UI")
            .text_color(rgb(FG))
            .text_size(px(13.))
            .line_height(px(18.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            // Захват начинается в сцене, но движение отслеживаем по всему
            // окну. Так можно наклонить стакан и отпустить мышь за его краем.
            .on_mouse_move(cx.listener(Self::move_drag))
            .capture_any_mouse_up(cx.listener(|bar, e: &MouseUpEvent, _, cx| {
                if matches!(e.button, MouseButton::Left | MouseButton::Right) {
                    bar.end_drag(cx);
                }
            }));
        if self.screen.read(cx).room {
            return root.child(self.room_view(cx));
        }
        root.child(self.header(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.ingredients_panel.clone().cached(side(260.)))
                    .child(self.view(cx))
                    .child(self.recipe_panel.clone().cached(side(250.))),
            )
            .child(
                row(32.)
                    .px(px(14.))
                    .gap(px(14.))
                    .bg(rgb(t.chrome))
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .child(plain(self.status()).text_size(px(12.)).truncate().min_w_0())
                    .child(space())
                    .child(
                        mono(
                            if self.aiming() {
                                tr("ПКМ Камера   F5 / Enter / Esc Автоподача", "RMB Orbit   F5 / Enter / Esc Auto-pour")
                            } else if self.glass.serving > 0. {
                                tr("ПКМ Камера   F3 FPS   F6 Сглаживание", "RMB Orbit   F3 FPS   F6 Anti-aliasing")
                            } else {tr(
                                "1–3 Полки   ПКМ Камера   F3 FPS   F6 SSAA   Пробел Мешать   Enter Подать",
                                "1–3 Shelves   RMB Orbit   F3 FPS   F6 SSAA   Space Stir   Enter Serve",
                            )},
                            11.,
                        )
                        .text_color(rgb(SOFT)),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{GestureSpace, fit_scene, render};
    use gpui::{point, px};

    #[test]
    fn manual_aim_uses_half_of_frame_height_on_both_axes() {
        for room in [true, false] {
            for (w, h) in [(824., 554.), (1920., 1080.), (3440., 1080.), (824., 1600.)] {
                let scene = fit_scene(w, h, room);
                let x = scene.center_x;
                let y = scene.center_y;
                assert_eq!(scene.aim(point(px(x), px(y))), Some((0., 0.)));
                let quarter = scene.height / 4.;
                let (u, v) = scene.aim(point(px(x + quarter), px(y - quarter))).unwrap();
                assert!((u - 0.5).abs() < 0.001 && (v + 0.5).abs() < 0.001);
                assert!(
                    scene
                        .aim(point(px(x + scene.width / 2. + 1.), px(y)))
                        .is_none()
                );
                assert!(
                    scene
                        .aim(point(px(x), px(y - scene.height / 2. - 1.)))
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn gesture_radius_tracks_letterboxed_and_wide_scenes() {
        for (width, height) in [(824., 554.), (1040., 686.), (1900., 620.), (824., 1024.)] {
            for room in [true, false] {
                let map = GestureSpace::new(width, height, room);
                let image_h = fit_scene(width, height, room).height;
                let (dx, dy) = if room { (0., 0.) } else { (5., 2.) };
                let center = point(px(width * 0.5 + dx), px(height * 0.5 + dy - image_h * 0.01));
                let (x, y) = map.local(center);
                assert!(x.abs() < 0.001 && y.abs() < 0.001);
                assert!(GestureSpace::inside(x, y, 0.34));
                let radius = 155. * image_h / render::H as f32;
                let (x, y) = map.local(point(center.x + px(radius * 1.5), center.y));
                // За краем нельзя начать жест. Уже начатый жест сохраняет
                // реальное отклонение руки, нужное для наклона стакана.
                assert!(!GestureSpace::inside(x, y, 0.34));
                assert!((x - 1.5).abs() < 0.001);
            }
        }
    }
}
