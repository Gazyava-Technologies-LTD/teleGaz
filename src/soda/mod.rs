//! Газировка открывается в своём GPUI-окне и не владеет аудиозаписями.
//! В одном окне можно размешивать напиток, пока в другом работает TinyASR.
mod gpu;
mod guest;
mod render;
mod restaurant;
mod sim;
mod stock;
mod ui;
use crate::{
    app::{Studio, widgets::set_window_icon},
    i18n::tr,
    themes::{Colors, THEMES},
};
use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use sim::*;
use std::{
    fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use stock::{STOCK, item};

pub const CUP: &str = "M2 5H14M3 5L4.5 15H11.5L13 5M8 5L10 1H14M4 8Q6 7 8 8T12 8";
fn title() -> &'static str {
    tr("Газировка 3D", "Soda 3D")
}

pub fn open(owner: WeakEntity<Studio>, theme: usize, cx: &mut App) {
    // Повторный запуск возвращает недопитый стакан на передний план.
    if let Some(window) = cx.windows().iter().find_map(|h| h.downcast::<Bar>()) {
        let _ = window.update(cx, |_, w, _| w.activate_window());
        return;
    }
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1040.), px(686.)),
            cx,
        ))),
        window_min_size: Some(size(px(824.), px(554.))),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("teleGaz · {}", title()).into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    cx.open_window(opts, move |w, cx| {
        cx.new(|cx| Bar::new(owner, theme, w, cx))
    })
    .detach_and_log_err(cx)
}

/// В этот файл не попадают пути, речь или текст. Сохраняются только
/// игровые рекорды, любимая рецептура и выбор двойного стакана.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Book {
    served: u32,
    perfect: u32,
    best: u32,
    points: u32,
    double: bool,
    favorite: Vec<Dose>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            served: 0,
            perfect: 0,
            best: 0,
            points: 0,
            double: true,
            favorite: vec![],
        }
    }
}
impl Book {
    fn read() -> Self {
        let mut book = fs::read(crate::root().join("soda.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .unwrap_or_default();
        let mut glass = Glass::default();
        if book.favorite.len() > 44 || book.favorite.iter().any(|d| glass.add(*d).is_err()) {
            book.favorite.clear()
        }
        book
    }
    fn save(&self) -> bool {
        let path = crate::root().join("soda.json");
        serde_json::to_vec(self).is_ok_and(|bytes| fs::write(path, bytes).is_ok())
    }
}

/// У всех кадров одна высота и фокусное расстояние. Для широкого окна
/// увеличиваем поле зрения по горизонтали в самом рендерере. Максимум
/// ограничивает расход памяти на сверхшироких мониторах.
const MAX_SCENE_WIDTH: usize = 1536;
struct Snapshot {
    supersample: bool,
    glass: Glass,
    width: usize,
}
struct Rendered {
    supersample: bool,
    hardware: bool,
    image: Arc<RenderImage>,
    width: usize,
}

/// Один слот для входа и один для выхода. Если дисплей быстрее растеризатора,
/// заменяем ещё не начатый снимок. В обратной ситуации берём последний
/// завершённый кадр. Размер очереди не зависит от длительности игры.
#[derive(Default)]
struct Slots {
    pending: Option<Snapshot>,
    completed: Option<Rendered>,
    working: bool,
}

#[derive(Default)]
struct Mailbox {
    slots: Mutex<Slots>,
    stop: AtomicBool,
}

struct Renderer {
    shared: Arc<Mailbox>,
    worker: thread::JoinHandle<()>,
}

impl Renderer {
    fn start() -> std::io::Result<Self> {
        let shared = Arc::new(Mailbox::default());
        let inbox = shared.clone();
        let worker = thread::Builder::new()
            .name("teleGaz-soda".into())
            .spawn(move || {
                // Драйвер и ресурсы создаются только при открытии игры.
                // Сбой устройства не должен затрагивать аудио и текст.
                let mut gpu = gpu::start();
                while !inbox.stop.load(Ordering::Acquire) {
                    let job = {
                        let mut slots = inbox.slots.lock().unwrap();
                        let job = slots.pending.take();
                        slots.working = job.is_some();
                        job
                    };
                    let Some(Snapshot {
                        glass,
                        width,
                        supersample,
                    }) = job
                    else {
                        // unpark оставляет разрешение даже в случае, когда
                        // новый снимок пришёл между проверкой и вызовом park.
                        thread::park();
                        continue;
                    };
                    // Рисование и упаковка пикселей идут без захвата мьютекса.
                    // Поток GPUI не получает ни геометрию, ни буферы глубины.
                    if let Some(renderer) = gpu.as_mut() {
                        renderer.supersample = supersample;
                    }
                    let accelerated = gpu::try_render(&mut gpu, &glass, width);
                    let hardware = accelerated.is_some();
                    let bytes = accelerated.unwrap_or_else(|| {
                        match (glass.serving > 0., width == render::W) {
                            (true, true) => guest::frame(&glass),
                            (true, false) => guest::frame_wide(&glass, width),
                            (false, true) => render::frame(&glass),
                            (false, false) => render::frame_wide(&glass, width),
                        }
                    });
                    let Some(raw) =
                        image::RgbaImage::from_raw(width as u32, render::H as u32, bytes)
                    else {
                        // Нарушен размер кадра. Интерфейс покажет ошибку потока.
                        return;
                    };
                    let image = Arc::new(RenderImage::new(vec![image::Frame::new(raw)]));
                    let unused = {
                        let mut slots = inbox.slots.lock().unwrap();
                        slots.working = false;
                        slots.completed.replace(Rendered {
                            image,
                            width,
                            hardware,
                            supersample,
                        })
                    };
                    // Этот кадр не попадал в атлас GPUI, достаточно отпустить Arc.
                    drop(unused);
                }
            })?;
        Ok(Self { shared, worker })
    }

    /// Критическая секция содержит только перестановку ссылок. Даже если
    /// планировщик вытеснил рабочий поток с захваченным мьютексом, GPUI
    /// продолжит обрабатывать ввод и повторит обмен на следующем кадре.
    fn exchange(&self, snapshot: Option<Snapshot>) -> Option<(Option<Rendered>, bool)> {
        let mut slots = self.shared.slots.try_lock().ok()?;
        let completed = slots.completed.take();
        if let Some(snapshot) = snapshot {
            let replaced = slots.pending.replace(snapshot);
            let wake = !slots.working && replaced.is_none();
            drop(slots);
            if wake {
                self.worker.thread().unpark();
            }
            Some((completed, true))
        } else {
            Some((completed, slots.working || slots.pending.is_some()))
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Не ждём завершения дорогого кадра при закрытии окна. Поток владеет
        // только своим снимком и почтовым ящиком. Окно ему больше не нужно.
        self.shared.stop.store(true, Ordering::Release);
        self.worker.thread().unpark();
    }
}

struct Screen {
    frame: Option<Rendered>,
    room: bool,
    unavailable: bool,
    show_fps: bool,
    fps: f32,
    received: u32,
    since: Instant,
}
impl Screen {
    fn reset_meter(&mut self, now: Instant) {
        self.fps = 0.;
        self.received = 0;
        self.since = now;
    }
    fn present(&mut self, image: Rendered, now: Instant, w: &mut Window) {
        // Идентификатор изображения уникален. Предыдущий кадр освобождаем
        // сразу, чтобы не накапливать текстуры в графическом атласе GPUI.
        if let Some(old) = self.frame.replace(image) {
            let _ = w.drop_image(old.image);
        }
        // Считаем только новые изображения. Пустой вызов синхронизации,
        // смена размера окна и повторная отрисовка не повышают счётчик.
        if self.show_fps {
            self.received += 1;
            let elapsed = now.duration_since(self.since);
            if elapsed >= Duration::from_millis(500) {
                self.fps = self.received as f32 / elapsed.as_secs_f32();
                self.received = 0;
                self.since = now;
            }
        }
    }
}

/// Единая геометрия для мыши, окна и рабочего потока. В обычном режиме
/// панели занимают 260 + 250 пикселей, четыре горизонтальные полосы —
/// 57 + 37 + 58 + 32. В режиме обзора панель кнопок лежит поверх кадра.
struct SceneLayout {
    center_x: f32,
    center_y: f32,
    width: f32,
    height: f32,
    source_width: usize,
}

fn fit_scene(width: f32, height: f32, room: bool) -> SceneLayout {
    let (left, top, area_w, area_h) = if room {
        (0., 0., width, height)
    } else {
        (260., 94., width - 510., height - 184.)
    };
    let (area_w, area_h) = (area_w.max(0.), area_h.max(0.));
    // В портретном окне сохраняем в кадре весь стакан. На остальных
    // экранах масштаб задан высотой, по бокам видна остальная часть зала.
    let height = area_h.min(area_w * render::H as f32 / render::W as f32);
    let span = (area_w * render::H as f32 / height.max(1.)).ceil() as usize;
    let source_width = span.clamp(render::W, MAX_SCENE_WIDTH).next_multiple_of(2);
    SceneLayout {
        center_x: left + area_w * 0.5,
        center_y: top + area_h * 0.5,
        width: area_w.min(source_width as f32 * height / render::H as f32),
        height,
        source_width,
    }
}

impl Render for Screen {
    fn render(&mut self, w: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let bounds = w.viewport_size();
        let layout = fit_scene(bounds.width.into(), bounds.height.into(), self.room);
        div()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .w(px(layout.width))
            .h(px(layout.height))
            .flex_shrink_0()
            .when_some(self.frame.as_ref(), |d, frame| {
                // Пока поток заканчивает снимок старой ширины, сохраняем
                // его масштаб и центр. После смены режима камера не прыгает.
                let width = frame.width as f32 * layout.height / render::H as f32;
                d.child(
                    img(frame.image.clone())
                        .w(px(width))
                        .h(px(layout.height))
                        .flex_shrink_0()
                        .object_fit(ObjectFit::Contain),
                )
            })
            .when(self.show_fps || self.unavailable, |d| {
                let text = if self.unavailable {
                    tr("Рендер недоступен", "Renderer unavailable").to_owned()
                } else {
                    let engine = match self.frame.as_ref() {
                        Some(frame) if frame.hardware && frame.supersample => "GPU · SSAA 4×",
                        Some(frame) if frame.hardware => "GPU",
                        Some(frame) if frame.supersample => {
                            tr("CPU · SSAA недоступно", "CPU · SSAA unavailable")
                        }
                        Some(_) => "CPU",
                        None => "…",
                    };
                    format!("{engine} · {:.1} FPS", self.fps)
                };
                d.child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .left(px(8.))
                        .bg(rgba(0x0b111cda))
                        .text_color(rgb(0x86edcf))
                        .font_family("Consolas")
                        .text_size(px(13.))
                        .rounded(px(4.))
                        .px(px(8.))
                        .py(px(3.))
                        .child(text),
                )
            })
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum MixCmd {
    Room,
    Shelf(usize),
    Add(usize),
    Measure(bool),
    Double,
    Stir,
    Undo,
    Clear,
    Serve,
    PourByHand,
    Orders(bool),
    Skip,
    Random,
    Star,
    Recall,
    Find(usize),
    Turn(i32),
}
#[derive(Clone, Copy)]
enum Notice {
    Mix,
    Wait,
    TooFull,
    TooMany,
    NeedDrink,
    Served(Option<usize>, u32),
    Saved,
    WriteError,
    Order,
    Stirred,
}

/// К концу анимации симулятор уже успевает опустошить стакан. Запоминаем
/// оценку рецепта в момент подачи, а точность и очки считаем только в конце.
struct Delivery {
    recipe_stars: Option<usize>,
    finishing: bool,
}

fn settle_delivery(
    pending: &mut Option<Delivery>,
    glass: &Glass,
    book: &mut Book,
    streak: &mut u32,
) -> Option<Notice> {
    if glass.serving > 0. {
        return None;
    }
    // Забрать доставку можно лишь один раз, даже если на следующий кадр
    // пришли и событие от мыши, и callback обновления экрана.
    let delivery = pending.take()?;
    book.served = book.served.saturating_add(1);
    let Some(mut stars) = delivery.recipe_stars else {
        return Some(Notice::Served(None, 0));
    };
    // Небольшой промах прощаем. Свыше 15% максимум определяется долей
    // попавшего объёма: 80% — не больше четырёх звёзд, 60% — трёх.
    if glass.serve_ml > 0. && glass.missed / glass.serve_ml > 0.15 {
        let hit = (glass.serve_ml - glass.missed).max(0.);
        stars = stars.min((hit * 5. / glass.serve_ml).floor() as usize);
    }
    if stars == 5 {
        book.perfect = book.perfect.saturating_add(1);
        *streak = streak.saturating_add(1);
        book.best = book.best.max(*streak);
    } else {
        *streak = 0;
    }
    let points = stars as u32 * 20 + (*streak).min(10) * 5;
    book.points = book.points.saturating_add(points);
    Some(Notice::Served(Some(stars), points))
}

/// Все значения, которые меняют цифры и подписи панелей в ходе симуляции.
/// Сравниваем целые миллилитры, как они видны на экране.
#[derive(Default, PartialEq, Eq)]
struct Meters {
    volume: u32,
    missed: u32,
    puddle: u32,
    recipe: u16,
    portions: usize,
    spilling: bool,
}
impl Meters {
    fn read(glass: &Glass) -> Self {
        Self {
            volume: glass.volume.round() as u32,
            missed: glass.missed.round() as u32,
            puddle: glass.puddle.round() as u32,
            recipe: total(&glass.contents),
            portions: glass.contents.len(),
            spilling: glass.spill >= 0.001,
        }
    }
}

struct Bar {
    renderer: Option<Renderer>,
    generation: u64,
    last_tick: Option<Instant>,
    idle: Option<AsyncWindowContext>,
    static_queued: bool,
    supersample: bool,
    last_hud: Instant,
    meters: Meters,
    focus: FocusHandle,
    theme: usize,
    screen: Entity<Screen>,
    ingredients_panel: Entity<ui::SidePanel>,
    recipe_panel: Entity<ui::SidePanel>,
    glass: Glass,
    shelf: usize,
    half: bool,
    orders: bool,
    ticket: [Dose; 4],
    book: Book,
    delivery: Option<Delivery>,
    seed: u32,
    score_streak: u32,
    notice: Notice,
    selected: Option<usize>,
    scroll: ScrollHandle,
    history_scroll: ScrollHandle,
    drag: Option<Point<Pixels>>,
    active_until: Instant,
    last_lang: bool,
}

impl Bar {
    fn new(
        owner: WeakEntity<Studio>,
        theme: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        set_window_icon(w, theme);
        let book = Book::read();
        let mut glass = Glass::default();
        glass.double = book.double;
        // Готовый пример — настоящий рецепт. Любой ингредиент можно отменить,
        // добавить сверху ещё один слой или сразу разлить первую порцию.
        for id in [28, 39, 42, 84, 86, 95, 90] {
            let _ = glass.add(Dose::new(id, false));
        }
        for _ in 0..150 {
            glass.animate(0.033);
        }
        glass.blend = 0.16;
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos();
        let ticket = order(&mut seed);
        let renderer = Renderer::start().ok();
        let screen = cx.new(|_| Screen {
            frame: None,
            room: false,
            unavailable: renderer.is_none(),
            show_fps: false,
            received: 0,
            fps: 0.,
            since: Instant::now(),
        });
        let bar_entity = cx.entity();
        let ingredients_panel = cx.new(|cx| ui::SidePanel::ingredients(&bar_entity, cx));
        let recipe_panel = cx.new(|cx| ui::SidePanel::recipe(&bar_entity, cx));
        // Смена языка и темы работает и на остановленной сцене. Чтение
        // студии не входит в горячий цикл игры.
        if let Some(studio) = owner.upgrade() {
            cx.observe_in(&studio, w, |bar, studio, w, cx| {
                let theme = studio.read(cx).theme_index();
                let lang = crate::i18n::english();
                if bar.theme != theme || bar.last_lang != lang {
                    bar.theme = theme;
                    bar.last_lang = lang;
                    w.set_window_title(&format!("teleGaz · {}", title()));
                    set_window_icon(w, theme);
                    cx.notify();
                }
            })
            .detach();
        }
        // Видимая часть окна может остаться на втором экране при потере
        // фокуса. Останавливаем физику, когда кадры действительно не видны.
        cx.observe_window_activation(w, |bar, w, _| {
            if !w.is_window_active() {
                bar.drag = None;
                bar.glass.release();
            }
        })
        .detach();
        // Даже заснувшей пустой сцене нужна новая ширина при изменении окна.
        cx.observe_window_bounds(w, |bar, _, _| bar.wake()).detach();
        cx.observe_window_visibility(w, |bar, visibility, w, cx| {
            bar.generation = bar.generation.wrapping_add(1);
            bar.last_tick = None;
            bar.drag = None;
            if !visibility.is_visible() {
                bar.glass.release();
            }
            bar.idle = None;
            bar.screen
                .update(cx, |screen, _| screen.reset_meter(Instant::now()));
            if visibility.is_visible() {
                bar.active_until = Instant::now() + Duration::from_millis(250);
                bar.schedule(w, cx);
            }
        })
        .detach();
        let bar = Self {
            renderer,
            generation: 0,
            last_tick: None,
            idle: None,
            static_queued: false,
            supersample: false,
            last_hud: Instant::now(),
            meters: Meters::read(&glass),
            theme,
            focus,
            screen,
            ingredients_panel,
            recipe_panel,
            glass,
            shelf: 0,
            half: false,
            orders: false,
            ticket,
            book,
            delivery: None,
            seed,
            score_streak: 0,
            notice: Notice::Mix,
            selected: None,
            scroll: ScrollHandle::new(),
            history_scroll: ScrollHandle::new(),
            drag: None,
            active_until: Instant::now() + Duration::from_secs(2),
            last_lang: crate::i18n::english(),
        };
        bar.schedule(w, cx);
        bar
    }
    fn colors(&self) -> Colors {
        THEMES[self.theme]
    }

    /// Один вызов GPUI на кадр монитора. on_next_frame сам запрашивает
    /// следующий кадр у платформы. Обновляем только Screen при готовности
    /// картинки, чтобы не перестраивать на каждом такте весь каталог.
    fn schedule(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.renderer.is_none() || !w.is_visible() {
            return;
        }
        let generation = self.generation;
        cx.on_next_frame(w, move |bar, w, cx| {
            // Отложенный вызов старого цикла мог пережить сворачивание окна.
            // Второй параллельный цикл из такого вызова запускать нельзя.
            if bar.generation == generation && w.is_visible() {
                bar.tick(w, cx);
            }
        });
    }

    fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let elapsed = self
            .last_tick
            .replace(now)
            .map_or(0., |prev| now.duration_since(prev).as_secs_f32());
        let before = self.glass.ready();
        let serving = self.glass.serving > 0.;
        let stream = self.glass.spout;
        self.glass.animate(elapsed);
        if serving && self.glass.serving <= 0. {
            self.complete_delivery();
        }
        let changed = before != self.glass.ready()
            || serving != (self.glass.serving > 0.)
            || stream != self.glass.spout;

        let Some(renderer) = &self.renderer else {
            return;
        };
        if renderer.worker.is_finished() {
            self.screen.update(cx, |screen, cx| {
                screen.unavailable = true;
                cx.notify();
            });
            self.renderer = None;
            return;
        }
        // В наполненном стакане даже в покое поднимаются пузырьки. Для
        // пустого дадим остыть эффектам и обязательно покажем последний кадр.
        let moving = now < self.active_until
            || !self.glass.contents.is_empty()
            || !self.glass.ready()
            || self.glass.flare > 0.
            || self.glass.spill >= 0.001
            || self.glass.shake >= 0.001
            || self.glass.tilt.abs() >= 0.001
            || self.glass.stick.is_some();
        // Сцена получает кадры без таймера. Числа и списки боковых панелей
        // сверяем десять раз в секунду, а в конце налива — немедленно.
        if changed || !moving || now.duration_since(self.last_hud) >= Duration::from_millis(100) {
            self.last_hud = now;
            let meters = Meters::read(&self.glass);
            if changed || self.meters != meters {
                self.meters = meters;
                if matches!(self.notice, Notice::Wait) && self.glass.ready() {
                    self.notice = Notice::Mix;
                }
                cx.notify();
            }
        }
        let snapshot = (moving || !self.static_queued).then(|| {
            let bounds = w.viewport_size();
            let layout = fit_scene(
                bounds.width.into(),
                bounds.height.into(),
                self.screen.read(cx).room,
            );
            Snapshot {
                glass: self.glass.clone(),
                supersample: self.supersample,
                width: layout.source_width,
            }
        });
        if let Some((frame, pending)) = renderer.exchange(snapshot) {
            self.static_queued = !moving;
            if let Some(image) = frame {
                self.screen.update(cx, |screen, cx| {
                    screen.present(image, now, w);
                    cx.notify();
                });
            }
            if !moving && !pending {
                self.last_tick = None;
                self.idle = Some(w.to_async(cx));
                self.screen.update(cx, |screen, cx| {
                    screen.reset_meter(now);
                    if screen.show_fps {
                        cx.notify();
                    }
                });
                return;
            }
        }
        self.schedule(w, cx);
    }

    fn wake(&mut self) {
        self.active_until = Instant::now() + Duration::from_millis(350);
        self.static_queued = false;
        // wake вызывается и из мыши, и с клавиатуры. Пока окно активно,
        // здесь нет асинхронных задач. Из полного сна запускаем одну,
        // дождавшись окончания текущего обработчика GPUI.
        if let Some(window) = self.idle.take() {
            let generation = self.generation;
            window
                .spawn(async move |cx| {
                    let _ = cx.update_root(|root, w, cx| {
                        if let Ok(view) = root.downcast::<Bar>() {
                            view.update(cx, |bar, cx| {
                                if generation == bar.generation {
                                    bar.schedule(w, cx);
                                }
                            });
                        }
                    });
                })
                .detach();
        }
    }
    fn message(e: Refusal) -> Notice {
        match e {
            Refusal::Full => Notice::TooFull,
            Refusal::Crowded => Notice::TooMany,
            Refusal::Empty => Notice::NeedDrink,
            Refusal::Serving => Notice::Wait,
        }
    }
    fn save(&mut self) {
        if !self.book.save() {
            self.notice = Notice::WriteError
        }
    }

    fn aiming(&self) -> bool {
        self.glass.manual
            && self.glass.serving > 0.
            && self.glass.volume > 0.
            && self.delivery.as_ref().is_some_and(|d| !d.finishing)
    }

    fn complete_delivery(&mut self) {
        if let Some(result) = settle_delivery(
            &mut self.delivery,
            &self.glass,
            &mut self.book,
            &mut self.score_streak,
        ) {
            if matches!(result, Notice::Served(Some(_), _)) {
                self.ticket = order(&mut self.seed);
            }
            self.drag = None;
            self.selected = None;
            self.notice = result;
            self.save();
        }
    }

    fn act(&mut self, cmd: MixCmd, cx: &mut Context<Self>) {
        use MixCmd::*;
        self.wake();
        if self.glass.manual && self.glass.serving > 0. && matches!(cmd, Serve | PourByHand) {
            if self.aiming() {
                self.drag = None;
                self.glass.release();
                self.glass.finish_manual();
                if let Some(delivery) = &mut self.delivery {
                    delivery.finishing = true;
                }
                cx.notify();
            }
            return;
        }
        if self.glass.serving > 0.
            && !matches!(
                cmd,
                Room | Turn(_) | Shelf(_) | Measure(_) | Double | Find(_)
            )
        {
            return;
        }
        match cmd {
            Room => {
                self.drag = None;
                self.glass.release();
                self.screen.update(cx, |screen, cx| {
                    screen.room = !screen.room;
                    cx.notify();
                });
            }
            Shelf(i) => {
                self.shelf = i;
                self.scroll = ScrollHandle::new();
                self.selected = None
            }
            Find(id) => {
                self.shelf = id / 42;
                self.selected = Some(id);
                self.scroll.scroll_to_top_of_item(id % 42)
            }
            Measure(half) => self.half = half,
            Add(id) => {
                self.selected = Some(id);
                match self.glass.add(Dose::new(id, self.half)) {
                    Ok(()) => {
                        self.notice = Notice::Mix;
                        self.history_scroll
                            .scroll_to_item(self.glass.contents.len() - 1);
                    }
                    Err(e) => self.notice = Self::message(e),
                }
            }
            Turn(direction) => self.glass.rotate(17. * direction as f32, 0.),
            Double => {
                self.glass.double = !self.glass.double;
                self.book.double = self.glass.double;
                self.save()
            }
            Stir => {
                self.glass.stir();
                self.notice = Notice::Stirred
            }
            Undo => {
                self.glass.undo();
                self.notice = Notice::Mix
            }
            Clear => {
                self.glass.clear();
                self.notice = Notice::Mix;
                self.selected = None
            }
            Random => {
                self.glass.clear();
                for d in order(&mut self.seed)
                    .into_iter()
                    .chain([Dose::new(84, false)])
                {
                    let _ = self.glass.add(d);
                }
                self.notice = Notice::Mix;
            }
            Orders(choice) => {
                self.orders = choice;
                self.notice = if choice { Notice::Order } else { Notice::Mix };
            }
            Skip => {
                self.ticket = order(&mut self.seed);
                self.score_streak = 0;
                self.notice = Notice::Order;
            }
            Star => {
                if total(&self.glass.contents) == 0 {
                    self.notice = Notice::NeedDrink
                } else {
                    self.book.favorite = self.glass.contents.clone();
                    self.notice = Notice::Saved;
                    self.save()
                }
            }
            Recall => {
                if !self.book.favorite.is_empty() {
                    self.glass.clear();
                    self.glass.contents = self.book.favorite.clone();
                    self.notice = Notice::Mix;
                }
            }
            Serve | PourByHand => {
                let result = if cmd == PourByHand {
                    self.glass.serve_manual()
                } else {
                    self.glass.serve()
                };
                match result {
                    Err(e) => self.notice = Self::message(e),
                    Ok(()) => {
                        self.drag = None;
                        self.delivery = Some(Delivery {
                            recipe_stars: self
                                .orders
                                .then(|| score(&self.glass.contents, &self.ticket)),
                            finishing: false,
                        });
                        self.notice = Notice::Mix;
                    }
                }
            }
        }
        cx.notify();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        use MixCmd::*;
        let key = e.keystroke.key.as_str();
        if e.is_held && !matches!(key, "left" | "right") {
            return;
        }
        let cmd = match key {
            "f5" => PourByHand,
            "escape" if self.glass.manual && self.glass.serving > 0. => Serve,
            "f4" | "f" | "F" | "а" | "А"
                if !e.keystroke.modifiers.control
                    && !e.keystroke.modifiers.alt
                    && !e.keystroke.modifiers.platform =>
            {
                Room
            }
            "escape" if self.screen.read(cx).room => Room,
            "f6" => {
                self.supersample = !self.supersample;
                self.screen.update(cx, |screen, cx| {
                    screen.show_fps = true;
                    screen.reset_meter(Instant::now());
                    cx.notify();
                });
                self.wake();
                cx.stop_propagation();
                return;
            }
            "f3" => {
                self.screen.update(cx, |screen, cx| {
                    screen.show_fps = !screen.show_fps;
                    screen.reset_meter(Instant::now());
                    cx.notify();
                });
                cx.stop_propagation();
                return;
            }
            "1" => Shelf(0),
            "2" => Shelf(1),
            "3" => Shelf(2),
            "enter" => Serve,
            "space" => Stir,
            "backspace" => Undo,
            "z" if e.keystroke.modifiers.control => Undo,
            "left" => Turn(-1),
            "right" => Turn(1),
            "escape" => {
                w.remove_window();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.act(cmd, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn credit_only_once_after_the_guest_animation() {
        let mut book = Book::default();
        let mut streak = 2;
        let mut delivery = Some(Delivery {
            recipe_stars: Some(5),
            finishing: true,
        });
        let mut glass = Glass::default();
        glass.serving = 0.2;
        glass.serve_ml = 100.;
        glass.missed = 15.;
        assert!(settle_delivery(&mut delivery, &glass, &mut book, &mut streak).is_none());
        assert_eq!((book.served, book.points, streak), (0, 0, 2));
        glass.serving = 0.;
        assert!(matches!(
            settle_delivery(&mut delivery, &glass, &mut book, &mut streak),
            Some(Notice::Served(Some(5), 115))
        ));
        assert!(settle_delivery(&mut delivery, &glass, &mut book, &mut streak).is_none());
        assert_eq!(
            (book.served, book.points, book.perfect, book.best, streak),
            (1, 115, 1, 3, 3)
        );
    }

    #[::core::prelude::v1::test]
    fn missed_drink_caps_the_recipe_rating_and_breaks_the_streak() {
        for (missed, planned, expected) in [(15.1, 5, 4), (40., 5, 3), (40., 2, 2), (100., 5, 0)] {
            let mut book = Book::default();
            let mut streak = 3;
            let mut delivery = Some(Delivery {
                recipe_stars: Some(planned),
                finishing: false,
            });
            let mut glass = Glass::default();
            glass.serve_ml = 100.;
            glass.missed = missed;
            assert!(matches!(
                settle_delivery(&mut delivery, &glass, &mut book, &mut streak),
                Some(Notice::Served(Some(n), _)) if n == expected
            ));
            assert_eq!(book.points, 20 * expected as u32);
            assert_eq!((book.perfect, streak), (0, 0));
        }
    }

    #[::core::prelude::v1::test]
    fn free_mix_counts_as_served_without_changing_order_scores() {
        let mut book = Book::default();
        let mut streak = 3;
        let mut delivery = Some(Delivery {
            recipe_stars: None,
            finishing: false,
        });
        assert!(matches!(
            settle_delivery(&mut delivery, &Glass::default(), &mut book, &mut streak),
            Some(Notice::Served(None, 0))
        ));
        assert_eq!((book.served, book.points, streak), (1, 0, 3));
    }

    #[::core::prelude::v1::test]
    fn scene_fits_between_panels_at_minimum_and_wide_sizes() {
        for (window_w, window_h) in [
            (824., 554.),
            (1040., 686.),
            (1920., 1080.),
            (3440., 720.),
            (900., 1600.),
        ] {
            let SceneLayout {
                width,
                height,
                source_width,
                ..
            } = fit_scene(window_w, window_h, false);
            assert!(width > 0. && height > 0.);
            assert!(width <= window_w - 510.);
            assert!(height <= window_h - 184.);
            assert!((render::W..=MAX_SCENE_WIDTH).contains(&source_width));
            assert_eq!(source_width % 2, 0);
            let scale = height / render::H as f32;
            // Слева и справа обрезаем суммарно менее двух пикселей
            // исходной текстуры при округлении до чётной ширины.
            assert!((width - source_width as f32 * scale).abs() <= 2. * scale + 0.001);
        }
    }

    #[::core::prelude::v1::test]
    fn room_uses_full_height_and_a_wider_camera() {
        for (w, h) in [(824., 554.), (1040., 686.), (1920., 1080.), (2560., 1080.)] {
            let room = fit_scene(w, h, true);
            assert_eq!((room.center_x, room.center_y), (w / 2., h / 2.));
            assert_eq!((room.width, room.height), (w, h));
            assert!(room.source_width > render::W);
            assert_eq!(room.source_width % 2, 0);
            assert!(room.source_width <= MAX_SCENE_WIDTH);
        }
        let wide = fit_scene(5120., 1080., true);
        assert_eq!(wide.source_width, MAX_SCENE_WIDTH);
        assert_eq!(wide.height, 1080.);
        let portrait = fit_scene(824., 1600., true);
        assert_eq!(portrait.source_width, render::W);
        assert!((portrait.width - 824.).abs() < 0.001);
        assert!(portrait.height <= 1600.);
    }

    // Через настоящий почтовый ящик проверяем путь от команды F5 до
    // изображения GPUI, в том числе принудительный программный режим.
    #[::core::prelude::v1::test]
    #[ignore = "Explicit local test of the game worker"]
    fn manual_pour_through_worker() {
        let Ok(mode) = std::env::var("TELEGAZ_SODA_RENDERER") else {
            return;
        };
        if mode != "gpu" && mode != "cpu" {
            return;
        }
        let renderer = Renderer::start().unwrap();
        let mut glass = Glass::default();
        glass.add(Dose::new(28, false)).unwrap();
        for _ in 0..15 {
            glass.animate(0.1);
        }
        glass.serve_manual().unwrap();
        glass.aim_at(0.12, 0., true);
        for (width, supersample) in [(642, false), (1108, true), (642, false)] {
            glass.animate(0.08);
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                assert!(Instant::now() < deadline && !renderer.worker.is_finished());
                if renderer
                    .exchange(Some(Snapshot {
                        width,
                        supersample,
                        glass: glass.clone(),
                    }))
                    .is_some()
                {
                    break;
                }
                thread::yield_now();
            }
            loop {
                assert!(Instant::now() < deadline && !renderer.worker.is_finished());
                if let Some((Some(frame), _)) = renderer.exchange(None) {
                    assert_eq!(frame.width, width);
                    assert_eq!(frame.hardware, mode == "gpu");
                    assert_eq!(frame.supersample, supersample);
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
        }
    }

    #[::core::prelude::v1::test]
    fn only_the_newest_waiting_snapshot_is_kept() {
        // Роль занятого работника выполняет тест. Можно проверить обмен
        // без гонки с настоящим рендерером и без создания окна.
        let renderer = Renderer {
            shared: Arc::new(Mailbox::default()),
            worker: thread::spawn(|| {}),
        };
        renderer.shared.slots.lock().unwrap().working = true;
        for n in 1..=240 {
            let mut glass = Glass::default();
            glass.time = n as f32;
            let snapshot = Snapshot {
                glass,
                width: render::W + n * 2,
                supersample: n % 2 == 0,
            };
            assert!(matches!(
                renderer.exchange(Some(snapshot)),
                Some((None, true))
            ));
        }
        {
            let mut slots = renderer.shared.slots.lock().unwrap();
            // Пока слот занят, поток интерфейса не должен ждать мьютекс.
            assert!(renderer.exchange(None).is_none());
            let last = slots.pending.take().unwrap();
            assert_eq!(last.glass.time, 240.);
            assert_eq!(last.width, render::W + 480);
            assert!(slots.pending.is_none());
            slots.working = false;
        }
        assert!(matches!(renderer.exchange(None), Some((None, false))));
    }
}
