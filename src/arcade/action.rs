//! Небольшие игры на реакцию. Единственный источник времени — Tick от оболочки.
//! До старта и после финала часы стоят. Все случайные события получаются из
//! одного зерна партии, поэтому любую серию нажатий можно воспроизвести в тесте.

use super::core::*;
use crate::i18n::{tr, tr_format};
use Action::*;
use Tone::*;

const LIST: [(&str, &str); 12] = [
    ("Змейка", "Соберите восемь яблок"),
    ("Бег с барьерами", "Прыгайте, когда барьер близко"),
    ("Серпантин", "Ищите разрыв между конусами"),
    ("Рикошет", "Разбейте верхний ряд мячом"),
    ("Подарки с неба", "Ловите посылки, обходите камни"),
    ("Кротовые норы", "Успейте нажать на крота"),
    ("Светофор", "Не сорвитесь на фальстарт"),
    ("Точная остановка", "Совместите маркер с целью"),
    ("Стрельба по шарам", "Рассчитайте упреждение"),
    ("Ритм стрелок", "Повторите знак у нижней черты"),
    ("Переправа", "Прыгайте между плотами"),
    ("Сигнальная башня", "Запомните вспышки по порядку"),
];
const LIST_EN: [(&str, &str); 12] = [
    ("Snake", "Collect eight apples"),
    ("Hurdles", "Jump as each hurdle approaches"),
    ("Winding Road", "Find a gap between the cones"),
    ("Ricochet", "Break the top row with the ball"),
    ("Sky Gifts", "Catch parcels and avoid rocks"),
    ("Mole Holes", "Tap each mole before it hides"),
    ("Traffic Lights", "Avoid a false start"),
    ("Precision Stop", "Line up the marker and the target"),
    ("Balloon Shoot", "Aim ahead of the balloons"),
    ("Arrow Beat", "Match the symbol at the bottom"),
    ("River Crossing", "Jump between rafts"),
    ("Signal Tower", "Remember the flashes in order"),
];
pub fn list() -> &'static [(&'static str, &'static str)] {
    if crate::i18n::english() {
        &LIST_EN
    } else {
        &LIST
    }
}

const RULES: [&str; 12] = [
    "Стрелками ведите змейку к яблокам. Избегайте стен и собственного хвоста.",
    "Пробел или ↑ для прыжка. Перепрыгните 8 барьеров, разбег автоматический.",
    "Меняйте полосу стрелками ← →. Пройдите 10 ворот через свободные полосы.",
    "Управляйте ракеткой стрелками ← →. Края меняют угол отскока. Не упустите мяч.",
    "Двигайте корзину ← →. Поймайте 8 подарков и пропускайте камни. У вас три жизни.",
    "Нажимайте на крота «К» в сетке. Поймайте 10 кротов. Три промаха завершают игру.",
    "Нажмите пробел, как только загорится зелёный. Пять стартов без опозданий и фальстартов.",
    "Нажимайте пробел, когда бегунок на цели. Нужно 6 попаданий за 9 попыток.",
    "Пробел выпускает стрелу вверх. Попадите в 5 движущихся шаров за 12 выстрелов.",
    "Когда знак внизу, нажмите ту же стрелку. Соберите 12 знаков. У вас три жизни.",
    "Пробел или ↑ для прыжка прямо. Пройдите по движущимся плотам до дальнего берега.",
    "Запомните порядок вспышек. Повторите кнопками или стрелками, пока не истекло время.",
];
const RULES_EN: [&str; 12] = [
    "Use the arrow keys to reach the apples. Avoid the walls and your own tail.",
    "Press Space or ↑ to jump over 8 hurdles. You run automatically.",
    "Use ← → to change lanes. Pass 10 gates by steering through the gaps.",
    "Move the paddle with ← →. Its edges change the bounce angle. Keep the ball in play.",
    "Move the basket with ← →. Catch 8 gifts and avoid the rocks. You have three lives.",
    "Tap the mole marked M. Catch 10 moles. Three misses end the game.",
    "Press Space when the light turns green. Make five starts without jumping the gun or being late.",
    "Press Space when the slider is on target. Score 6 hits in 9 tries.",
    "Press Space to shoot upwards. Hit 5 moving balloons with 12 arrows.",
    "Press the matching arrow key as each symbol reaches the bottom. Hit 12 with three lives.",
    "Press Space or ↑ to jump forward. Ride the moving rafts to the far bank.",
    "Memorize the flashes. Repeat the sequence with the buttons or arrow keys before time runs out.",
];
pub fn rules() -> &'static [&'static str] {
    if crate::i18n::english() {
        &RULES_EN
    } else {
        &RULES
    }
}

/// Направления по часовой стрелке. Противоположные направления отличаются на 2.
const ARROWS: [&str; 4] = ["↑", "→", "↓", "←"];
fn direction(a: Action) -> Option<usize> {
    match a {
        Up => Some(0),
        Right => Some(1),
        Down => Some(2),
        Left => Some(3),
        Button(i @ 0..=3) => Some(i),
        _ => None,
    }
}
/// У игр с двумя кнопками индексы всегда идут слева направо. Нажатие на
/// полосу тоже принимается, но перемещает объект только на соседнюю позицию.
fn shift(a: Action, x: usize, last: usize, width: usize) -> usize {
    match a {
        Left | Button(0) => x.saturating_sub(1),
        Right | Button(1) => (x + 1).min(last),
        Cell(i) if i % width < x => x.saturating_sub(1),
        Cell(i) if i % width > x => (x + 1).min(last),
        _ => x,
    }
}
fn impulse(a: Action) -> bool {
    matches!(a, Space | Button(0) | Up | Cell(_))
}

/// Данные разных игр разделены. Позиции задаются индексами клеток, скорость
/// выражена в тиках на шаг. Никакого таймера внутри игровых объектов нет.
enum Game {
    Snake {
        body: Vec<usize>,
        food: usize,
        dir: usize,
        pending: usize,
    },
    Run {
        barrier: usize,
        jump: usize,
    },
    Road {
        lane: usize,
        holes: usize,
        row: usize,
    },
    Bounce {
        bat: usize,
        x: usize,
        y: usize,
        dx: isize,
        dy: isize,
        bricks: [bool; 9],
    },
    Gifts {
        basket: usize,
        x: usize,
        y: usize,
        rock: bool,
    },
    Mole {
        hole: usize,
        left: usize,
    },
    Light {
        wait: usize,
        elapsed: usize,
        sum: usize,
    },
    Mark {
        x: usize,
        right: bool,
        goal: usize,
    },
    Bow {
        x: usize,
        right: bool,
        arrow: Option<usize>,
    },
    Beat {
        notes: [Option<usize>; 5],
    },
    River {
        x: usize,
        y: usize,
        offset: [usize; 5],
    },
    Echo {
        seq: Vec<usize>,
        show: usize,
        entered: usize,
        left: usize,
    },
}

pub struct Set {
    index: usize,
    game: Game,
    rng: Rng,
    ticks: usize,
    started: bool,
    points: usize,
    misses: usize,
    end: Option<Note>,
}
/// Включает обе крайние клетки, не задерживаясь на них на второй шаг.
fn reflect(x: &mut usize, right: &mut bool) {
    if *x == 8 {
        *right = false;
    } else if *x == 0 {
        *right = true;
    }
    if *right {
        *x += 1;
    } else {
        *x -= 1;
    }
}
fn plank(x: usize, off: usize) -> bool {
    (x + 9 - off) % 9 < 4
}
/// У каждой переправы есть проверяемый маршрут. Через 1–4 шага течения
/// первый плот подходит к начальной колонке. Если прыгать раз в шаг,
/// течение переносит игрока поочерёдно в столбцы 4 и 5. Место попадания
/// на каждый из пяти плотов выбираем случайно, остальные пути тоже открыты.
fn river(rng: &mut Rng) -> [usize; 5] {
    let start = 1 + rng.roll(4);
    std::array::from_fn(|i| {
        let t = start + 4 - i;
        let x = 4 + i % 2;
        let shift = if i % 2 == 0 { 9 - t } else { t };
        (x + shift - rng.roll(4)) % 9
    })
}
fn delay(rng: &mut Rng) -> usize {
    12 + rng.roll(25)
}
fn new_holes(rng: &mut Rng) -> usize {
    let left = rng.roll(4);
    3 << left
}
fn different(rng: &mut Rng, old: usize, n: usize) -> usize {
    (old + 1 + rng.roll(n - 1)) % n
}
fn tempo(points: usize) -> usize {
    if points < 4 { 3 } else { 2 }
}

impl Set {
    pub fn new(index: usize, seed: u64) -> Self {
        let mut rng = Rng(seed);
        let game = match index {
            0 => Game::Snake {
                body: vec![39, 38, 37],
                food: 42,
                dir: 1,
                pending: 1,
            },
            1 => Game::Run {
                barrier: 8,
                jump: 0,
            },
            2 => Game::Road {
                lane: 2,
                holes: new_holes(&mut rng),
                row: 0,
            },
            3 => Game::Bounce {
                bat: 4,
                x: 4,
                y: 5,
                dx: 1,
                dy: -1,
                bricks: [true; 9],
            },
            4 => Game::Gifts {
                basket: 3,
                x: rng.roll(7),
                y: 0,
                rock: false,
            },
            5 => Game::Mole {
                hole: rng.roll(16),
                left: 14,
            },
            6 => Game::Light {
                wait: delay(&mut rng),
                elapsed: 0,
                sum: 0,
            },
            7 => Game::Mark {
                x: 0,
                right: true,
                goal: 2 + rng.roll(5),
            },
            8 => Game::Bow {
                x: rng.roll(9),
                right: true,
                arrow: None,
            },
            9 => Game::Beat {
                notes: [Some(rng.roll(4)), None, None, None, None],
            },
            10 => Game::River {
                x: 4,
                y: 6,
                offset: river(&mut rng),
            },
            11 => Game::Echo {
                seq: vec![rng.roll(4), rng.roll(4)],
                show: 0,
                entered: 0,
                left: 40,
            },
            _ => unreachable!(
                "{}",
                tr("индекс игры вне каталога", "Game index out of range")
            ),
        };
        Self {
            index,
            game,
            rng,
            ticks: 0,
            started: false,
            points: 0,
            misses: 0,
            end: None,
        }
    }

    pub fn act(&mut self, a: Action) {
        if self.end.is_some() {
            return;
        }
        if !self.started {
            // Первый пробел запускает часы. Он не стреляет и не вызывает фальстарт.
            if matches!(a, Space | Button(0)) {
                self.started = true;
            }
            return;
        }
        if let Cell(i) = a
            && i >= self.size().0 * self.size().1
        {
            return;
        }
        let tick = a == Tick;
        if tick {
            self.ticks += 1;
        }
        let step = tick && self.ticks.is_multiple_of(tempo(self.points));
        let hit = impulse(a);
        let mut loss = None;
        match &mut self.game {
            Game::Snake {
                body,
                food,
                dir,
                pending,
            } => {
                // Между шагами игрок может передумать, но направление сравнивается
                // с фактическим движением головы, чтобы два нажатия не дали разворот.
                if let Some(d) = direction(a)
                    && (d + 2) % 4 != *dir
                {
                    *pending = d;
                }
                if step {
                    *dir = *pending;
                    let (x, y) = (body[0] % 9, body[0] / 9);
                    let next = match *dir {
                        0 if y > 0 => Some(body[0] - 9),
                        1 if x < 8 => Some(body[0] + 1),
                        2 if y < 8 => Some(body[0] + 9),
                        3 if x > 0 => Some(body[0] - 1),
                        _ => None,
                    };
                    if let Some(n) = next {
                        let eating = n == *food;
                        let occupied = body.len() - usize::from(!eating);
                        if body[..occupied].contains(&n) {
                            loss = Some(Note::new("Змейка задела хвост", "You hit your tail"));
                        } else {
                            if !eating {
                                body.pop();
                            }
                            body.insert(0, n);
                            if eating {
                                self.points += 1;
                                let empty: Vec<_> = (0..81).filter(|p| !body.contains(p)).collect();
                                *food = empty[self.rng.roll(empty.len())];
                            }
                        }
                    } else {
                        loss = Some(Note::new("Змейка встретила стену", "You hit a wall"));
                    }
                }
            }
            Game::Run { barrier, jump } => {
                if hit && *jump == 0 {
                    *jump = 5;
                }
                if step {
                    *barrier -= 1;
                    *jump = jump.saturating_sub(1);
                    if *barrier == 1 && *jump == 0 {
                        loss = Some(Note::new("Вы задели барьер", "You hit a hurdle"));
                    }
                    if *barrier == 0 {
                        self.points += 1;
                        *barrier = 6 + self.rng.roll(3);
                    }
                }
            }
            Game::Road { lane, holes, row } => {
                *lane = shift(a, *lane, 4, 5);
                if step {
                    *row += 1;
                    if *row == 5 {
                        if *holes & (1 << *lane) == 0 {
                            loss = Some(Note::new("Конус на полосе", "You hit a cone"));
                        } else {
                            self.points += 1;
                            *row = 0;
                            *holes = new_holes(&mut self.rng);
                        }
                    }
                }
            }
            Game::Bounce {
                bat,
                x,
                y,
                dx,
                dy,
                bricks,
            } => {
                // У стены край ракетки может выступать за поле, чтобы дать мячу угол даже у борта.
                // Ракетка занимает три клетки. Центральное попадание даёт вертикаль,
                // боковые позволяют прицелиться даже в последний оставшийся кирпич.
                *bat = shift(a, *bat, 8, 9);
                if step {
                    if (*x == 0 && *dx < 0) || (*x == 8 && *dx > 0) {
                        *dx = -*dx;
                    }
                    *x = x.checked_add_signed(*dx).unwrap();
                    *y = y.checked_add_signed(*dy).unwrap();
                    if *y == 0 {
                        if bricks[*x] {
                            bricks[*x] = false;
                            self.points += 1;
                        }
                        *dy = 1;
                    } else if *y == 6 {
                        if x.abs_diff(*bat) <= 1 {
                            *dx = *x as isize - *bat as isize;
                            *dy = -1;
                            *y = 5;
                        } else {
                            loss = Some(Note::new(
                                "Мяч пролетел мимо ракетки",
                                "The ball missed the paddle",
                            ));
                        }
                    }
                }
            }
            Game::Gifts { basket, x, y, rock } => {
                *basket = shift(a, *basket, 6, 7);
                if step {
                    *y += 1;
                    if *y == 6 {
                        let caught = *x == *basket;
                        if caught == *rock {
                            self.misses += 1;
                        } else if caught {
                            self.points += 1;
                        }
                        // Камни не выпадают дважды подряд.
                        *rock = !*rock && self.rng.roll(3) == 0;
                        *x = self.rng.roll(7);
                        *y = 0;
                    }
                }
            }
            Game::Mole { hole, left } => {
                if tick {
                    *left -= 1;
                }
                if let Cell(i) = a {
                    if i == *hole {
                        self.points += 1;
                    } else {
                        self.misses += 1;
                    }
                    *left = 0;
                } else if *left == 0 {
                    self.misses += 1;
                }
                if *left == 0 {
                    *hole = different(&mut self.rng, *hole, 16);
                    *left = 14 - self.points / 2;
                }
            }
            Game::Light { wait, elapsed, sum } => {
                if tick {
                    if *wait > 0 {
                        *wait -= 1;
                    } else {
                        *elapsed += 1;
                        if *elapsed >= 12 {
                            loss = Some(Note::new("Время старта истекло", "You started too late"));
                        }
                    }
                }
                if hit {
                    if *wait > 0 {
                        loss = Some(Note::new("Фальстарт", "False start"));
                    } else {
                        *sum += *elapsed;
                        self.points += 1;
                        *elapsed = 0;
                        *wait = delay(&mut self.rng);
                    }
                }
            }
            Game::Mark { x, right, goal } => {
                if tick
                    && self
                        .ticks
                        .is_multiple_of(if self.points < 4 { 3 } else { 2 })
                {
                    reflect(x, right);
                }
                if hit {
                    if *x == *goal {
                        self.points += 1;
                    } else {
                        self.misses += 1;
                    }
                    // Новая цель находится как минимум в трёх шагах от бегунка.
                    let positions: Vec<_> = (0usize..9).filter(|i| i.abs_diff(*x) >= 3).collect();
                    *goal = positions[self.rng.roll(positions.len())];
                    if self.points + self.misses == 9 && self.points < 6 {
                        loss = Some(Note::new(
                            "Девять попыток закончились",
                            "All nine attempts used",
                        ));
                    }
                }
            }
            Game::Bow { x, right, arrow } => {
                if hit && arrow.is_none() {
                    *arrow = Some(5);
                }
                if tick {
                    if self.ticks.is_multiple_of(3) {
                        reflect(x, right);
                    }
                    if let Some(y) = arrow {
                        *y -= 1;
                        if *y == 0 {
                            if *x == 4 {
                                self.points += 1;
                                *x = if self.rng.roll(2) == 0 { 0 } else { 8 };
                            } else {
                                self.misses += 1;
                            }
                            *arrow = None;
                            if self.points + self.misses == 12 && self.points < 5 {
                                loss = Some(Note::new("Стрелы закончились", "Out of arrows"));
                            }
                        }
                    }
                }
            }
            Game::Beat { notes } => {
                if tick && self.ticks.is_multiple_of(7) {
                    if notes[4].is_some() {
                        self.misses += 1;
                    }
                    notes.rotate_right(1);
                    notes[0] = Some(self.rng.roll(4));
                }
                if let Some(d) = direction(a) {
                    if notes[4].take() == Some(d) {
                        self.points += 1;
                    } else {
                        self.misses += 1;
                    }
                }
            }
            Game::River { x, y, offset } => {
                // Плоты замыкаются по горизонтали, но игрока уносит за край.
                // Порядок событий фиксирован: сначала течение, потом следующий прыжок.
                if tick && self.ticks.is_multiple_of(6) {
                    for (i, o) in offset.iter_mut().enumerate() {
                        *o = (*o + if i % 2 == 0 { 1 } else { 8 }) % 9;
                    }
                    if (1..=5).contains(y) {
                        if *y % 2 == 1 {
                            if *x == 8 {
                                loss = Some(Note::new(
                                    "Вас унесло течением",
                                    "The current swept you away",
                                ));
                            } else {
                                *x += 1;
                            }
                        } else if *x == 0 {
                            loss = Some(Note::new(
                                "Вас унесло течением",
                                "The current swept you away",
                            ));
                        } else {
                            *x -= 1;
                        }
                    }
                }
                if hit {
                    *y -= 1;
                    if *y > 0 && !plank(*x, offset[*y - 1]) {
                        loss = Some(Note::new("Прыжок в воду", "You fell in the water"));
                    } else {
                        self.points += 1;
                    }
                }
            }
            Game::Echo {
                seq,
                show,
                entered,
                left,
            } => {
                let limit = seq.len() * 7;
                if *show < limit {
                    if tick {
                        *show += 1;
                    }
                } else if tick {
                    *left -= 1;
                    if *left == 0 {
                        loss = Some(Note::new("Время ответа истекло", "Time is up"));
                    }
                } else if let Some(d) = direction(a) {
                    if d != seq[*entered] {
                        loss = Some(Note::new("Сигнал перепутан", "Wrong signal"));
                    } else {
                        *entered += 1;
                        if *entered == seq.len() {
                            self.points += 1;
                            seq.push(self.rng.roll(4));
                            *show = 0;
                            *entered = 0;
                            *left = seq.len() * 13 + 14;
                        }
                    }
                }
            }
        }
        if matches!(
            self.game,
            Game::Mole { .. } | Game::Gifts { .. } | Game::Beat { .. }
        ) && self.misses >= 3
        {
            loss = Some(Note::new("Три промаха", "Three misses"));
        }
        if let Some(msg) = loss {
            self.end = Some(Note::new(
                format!("{}. Игра окончена.", msg.ru),
                format!("{}. Game over.", msg.en),
            ));
        } else if self.points >= self.goal() {
            self.end = Some(match &self.game {
                Game::Light { sum, .. } => {
                    note!(
                        "Пять стартов! Среднее время ≈ {} мс.",
                        "Five starts! Average time ≈ {} ms.",
                        sum * 100 / 5
                    )
                }
                _ => Note::new("Победа! Задание выполнено.", "You win! Mission complete."),
            });
        }
    }

    fn goal(&self) -> usize {
        [8, 8, 10, 9, 8, 10, 5, 6, 5, 12, 6, 5][self.index]
    }
    fn size(&self) -> (usize, usize) {
        [
            (9, 9),
            (9, 4),
            (5, 6),
            (9, 7),
            (7, 7),
            (4, 4),
            (3, 1),
            (9, 1),
            (9, 7),
            (4, 5),
            (9, 7),
            (4, 1),
        ][self.index]
    }

    /// Формирует снимок поля без изменения партии. Вся геометрия рисуется
    /// клетками, без привязки к размеру окна или физическим клавишам.
    pub fn view(&self) -> View {
        let (w, h) = self.size();
        let mut cells = vec![super::core::Cell::default(); w * h];
        let mut put = |i: usize, t: &str, c: Tone| cells[i] = super::core::Cell::new(t, c);
        let mut buttons: &[&str] = &["←", "→"];
        let mut single = None;
        let lives = || tr_format!("Осталось жизней: {}", "Lives left: {}", 3 - self.misses);
        let status = match &self.game {
            Game::Snake { body, food, .. } => {
                buttons = &ARROWS;
                for &i in body {
                    put(i, "●", Blue);
                }
                put(body[0], "◆", Accent);
                put(*food, "●", Good);
                tr("Яблоко отмечено зелёным.", "The apple is green.").into()
            }
            Game::Run { barrier, jump } => {
                single = Some(tr("Прыжок", "Jump"));
                let y = match jump {
                    0 => 2,
                    1 | 5 => 1,
                    _ => 0,
                };
                for i in 27..36 {
                    put(i, "─", Muted);
                }
                put(18 + *barrier, "▲", Bad);
                put(y * 9 + 1, "●", Accent);
                if *jump > 0 {
                    tr("В воздухе", "In the air")
                } else {
                    tr("Прыжок готов", "Ready to jump")
                }
                .into()
            }
            Game::Road { lane, holes, row } => {
                for i in 0..5 {
                    if *holes & (1 << i) == 0 {
                        put(row * 5 + i, "▲", Bad);
                    } else {
                        put(row * 5 + i, "", Good);
                    }
                }
                put(25 + *lane, "↑", Accent);
                tr_format!("Полоса {} из 5", "Lane {} of 5", lane + 1)
            }
            Game::Bounce {
                bat, x, y, bricks, ..
            } => {
                for (i, &on) in bricks.iter().enumerate() {
                    if on {
                        put(i, "■", Good);
                    }
                }
                for i in bat.saturating_sub(1)..=(bat + 1).min(8) {
                    put(54 + i, "━", Blue);
                }
                put(9 * y + x, "●", Accent);
                tr_format!("Блоков осталось: {}", "Blocks left: {}", 9 - self.points)
            }
            Game::Gifts { basket, x, y, rock } => {
                if *rock {
                    put(7 * y + x, "●", Bad);
                } else {
                    put(7 * y + x, "+", Good);
                }
                put(42 + basket, "∪", Accent);
                lives()
            }
            Game::Mole { hole, .. } => {
                buttons = &[];
                for i in 0..16 {
                    put(i, "", Muted);
                }
                put(*hole, tr("К", "M"), Accent);
                lives()
            }
            Game::Light { wait, elapsed, .. } => {
                single = Some(tr("Старт!", "Go!"));
                for i in 0..3 {
                    put(i, "○", Muted);
                }
                if *wait > 0 {
                    if *wait > 8 {
                        put(0, "●", Bad);
                    } else {
                        put(1, "●", Accent);
                    }
                    tr("Ждите зелёного…", "Wait for green…").into()
                } else {
                    put(2, "●", Good);
                    tr_format!("Жмите!  {:.1} с", "Go!  {:.1} s", *elapsed as f32 / 10.)
                }
            }
            Game::Mark { x, goal, .. } => {
                single = Some(tr("Стоп", "Stop"));
                put(*goal, "◇", Good);
                put(*x, "◆", if x == goal { Good } else { Accent });
                tr_format!(
                    "Цель {} / Попыток осталось: {}",
                    "Target {} / Attempts left: {}",
                    goal + 1,
                    9 - self.points - self.misses
                )
            }
            Game::Bow { x, arrow, .. } => {
                single = Some(tr("Выстрел", "Shoot"));
                put(*x, "●", Good);
                put(58, "▲", Accent);
                if let Some(y) = arrow {
                    put(9 * y + 4, "↑", Blue);
                }
                tr_format!(
                    "Стрел осталось: {}",
                    "Arrows left: {}",
                    12 - self.points - self.misses - usize::from(arrow.is_some())
                )
            }
            Game::Beat { notes } => {
                buttons = &ARROWS;
                for col in 0..4 {
                    put(16 + col, "─", Muted);
                }
                for (i, n) in notes.iter().enumerate() {
                    if let Some(d) = n {
                        put(i * 4 + d, ARROWS[*d], if i == 4 { Good } else { Blue });
                    }
                }
                lives()
            }
            Game::River { x, y, offset } => {
                single = Some(tr("Прыжок", "Jump"));
                for i in 0..9 {
                    put(i, "─", Good);
                    put(54 + i, "─", Muted);
                }
                for (i, &off) in offset.iter().enumerate() {
                    for j in 0..9 {
                        if plank(j, off) {
                            put((i + 1) * 9 + j, if i % 2 == 0 { "→" } else { "←" }, Blue);
                        }
                    }
                }
                put(y * 9 + x, "●", Accent);
                tr(
                    "Стрелки на плотах показывают течение.",
                    "Arrows on the rafts show the current.",
                )
                .into()
            }
            Game::Echo {
                seq,
                show,
                entered,
                left,
            } => {
                buttons = &ARROWS;
                for (i, d) in ARROWS.iter().enumerate() {
                    put(i, d, Muted);
                }
                if *show < seq.len() * 7 {
                    let at = show / 7;
                    if show % 7 < 5 {
                        put(seq[at], ARROWS[seq[at]], Accent);
                    }
                    tr_format!(
                        "Запоминайте / {} из {}",
                        "Memorize / {} of {}",
                        at + 1,
                        seq.len()
                    )
                } else {
                    tr_format!(
                        "Повторите / {} из {} / {:.1} с",
                        "Repeat / {} of {} / {:.1} s",
                        entered,
                        seq.len(),
                        *left as f32 / 10.
                    )
                }
            }
        };
        let finished = self.end.is_some();
        let buttons = if !self.started {
            vec![tr("Начать", "Start").into()]
        } else if finished {
            vec![]
        } else if let Some(label) = single {
            vec![label.into()]
        } else {
            buttons.iter().map(|s| s.to_string()).collect()
        };
        View {
            prompt: rules()[self.index].to_owned(),
            score: format!("{} / {}", self.points, self.goal()),
            status: if !self.started {
                tr(
                    "Нажмите «Начать» или пробел.",
                    "Click Start or press Space.",
                )
                .into()
            } else {
                self.end.as_ref().map(ToString::to_string).unwrap_or(status)
            },
            cols: w,
            cells,
            buttons,
            finished,
            ticking: self.started && !finished,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start(i: usize) -> Set {
        let mut g = Set::new(i, 47);
        g.act(Space);
        g
    }
    #[test]
    fn catalog_and_dimensions() {
        for (i, (name, subtitle)) in LIST.iter().enumerate() {
            let mut g = Set::new(i, 1);
            assert!(name.chars().count() <= 20 && subtitle.chars().count() <= 35);
            assert!(RULES[i].chars().count() <= 95);
            assert!(!g.view().ticking);
            g.act(Tick);
            assert_eq!(g.ticks, 0);
            g.act(Button(0));
            let v = g.view();
            assert!(
                v.ticking
                    && v.cols > 0
                    && v.cols <= 9
                    && v.cells.len() <= 9 * v.cols
                    && v.buttons.len() <= 5
            );
            g.act(Cell(usize::MAX));
            g.act(Button(usize::MAX));
        }
    }
    #[test]
    fn snake_cannot_turn_into_its_neck() {
        let mut g = start(0);
        g.act(Up);
        g.act(Left);
        for _ in 0..3 {
            g.act(Tick);
        }
        assert_eq!(g.view().cells[30].text, "◆");
    }
    #[test]
    fn early_start_freezes_the_result() {
        let mut g = start(6);
        g.act(Space);
        let v = g.view();
        assert!(v.finished && !v.ticking && v.status.contains("Фальстарт"));
        for _ in 0..50 {
            g.act(Tick);
            g.act(Space);
        }
        assert_eq!(g.view().status, v.status);
    }

    #[test]
    fn every_crossing_has_a_route() {
        for seed in 0..256 {
            let mut g = Set::new(10, seed);
            g.act(Button(0));
            for _ in 0..6 * (1 + Rng(seed).roll(4)) {
                g.act(Tick);
            }
            for _ in 0..6 {
                g.act(Button(0));
                for _ in 0..6 {
                    g.act(Tick);
                }
            }
            assert_eq!(g.points, 6, "партия {seed}");
        }
    }
    /// Проверка прохождения кнопками: правила вычисляются тем же обработчиком
    /// событий, что и у игрока. Состояние напрямую никогда не подменяется.
    #[test]
    fn play_to_win() {
        for (i, (title, _)) in LIST.iter().enumerate() {
            let mut g = start(i);
            let mut bat_rng = Rng(7);
            for _ in 0..10000 {
                if g.end.is_some() {
                    break;
                }
                let a = match &g.game {
                    Game::Snake { body, food, .. } => {
                        // Поиск кратчайшего пути к яблоку по незанятым клеткам.
                        let mut queue = std::collections::VecDeque::from([(body[0], None)]);
                        let mut seen = [false; 81];
                        let mut ans = None;
                        while let Some((p, d)) = queue.pop_front() {
                            if p == *food {
                                ans = d;
                                break;
                            }
                            for (k, q) in [
                                (0, p.wrapping_sub(9)),
                                (1, p + 1),
                                (2, p + 9),
                                (3, p.wrapping_sub(1)),
                            ] {
                                if q < 81
                                    && (q % 9).abs_diff(p % 9) <= 1
                                    && !seen[q]
                                    && !body.contains(&q)
                                {
                                    seen[q] = true;
                                    queue.push_back((q, d.or(Some(k))));
                                }
                            }
                        }
                        ans.map(Button)
                    }
                    Game::Run { barrier, jump } => (*barrier == 3 && *jump == 0).then_some(Space),
                    Game::Road { holes, lane, .. } => {
                        if holes & (1 << lane) != 0 {
                            None
                        } else if (1 << lane) < *holes {
                            Some(Right)
                        } else {
                            Some(Left)
                        }
                    }
                    Game::Bounce {
                        bat, x, dx, y, dy, ..
                    } => {
                        let mut nx = *x;
                        let mut nr = *dx > 0;
                        if *dx != 0 {
                            reflect(&mut nx, &mut nr);
                        }
                        let mut aim = nx;
                        if *dy == 1 && *y == 5 && (g.ticks + 1).is_multiple_of(tempo(g.points)) {
                            aim = (aim + bat_rng.roll(3)).saturating_sub(1).min(8);
                        }
                        if *bat < aim {
                            Some(Right)
                        } else if *bat > aim {
                            Some(Left)
                        } else {
                            None
                        }
                    }
                    Game::Gifts {
                        basket, x, rock, ..
                    } => {
                        if *rock {
                            (basket == x).then_some(if *x > 0 { Left } else { Right })
                        } else if basket < x {
                            Some(Right)
                        } else if basket > x {
                            Some(Left)
                        } else {
                            None
                        }
                    }
                    Game::Mole { hole, .. } => Some(Cell(*hole)),
                    Game::Light { wait, .. } => (*wait == 0).then_some(Space),
                    Game::Mark { x, goal, .. } => (x == goal).then_some(Space),
                    Game::Bow { x, right, arrow } => {
                        let (mut nx, mut nr) = (*x, *right);
                        for j in 1..=5 {
                            if (g.ticks + j) % 3 == 0 {
                                reflect(&mut nx, &mut nr);
                            }
                        }
                        (arrow.is_none() && nx == 4).then_some(Space)
                    }
                    Game::Beat { notes } => notes[4].map(Button),
                    Game::River { .. } => (g.ticks >= 6 * (1 + Rng(47).roll(4))
                        && g.ticks.is_multiple_of(6))
                    .then_some(Space),
                    Game::Echo {
                        seq, show, entered, ..
                    } => {
                        if *show >= 7 * seq.len() {
                            Some(Button(seq[*entered]))
                        } else {
                            None
                        }
                    }
                };
                if let Some(a) = a {
                    g.act(a);
                }
                g.act(Tick);
                let _ = g.view();
            }
            assert_eq!(g.points, g.goal(), "{} {:?}", title, g.end);
            assert!(g.view().finished && !g.view().ticking);
        }
    }
}
