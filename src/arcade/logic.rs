//! Логические игры. Одному экземпляру Set принадлежит одна партия.
//! Поле меняется только при обработке действия, поэтому лишняя перерисовка
//! не делает ход за соперника и не сокращает время показа открытых карт.
use super::core::*;
use crate::i18n::{tr, tr_format};

const LIST: [(&str, &str); 12] = [
    ("Сапёр бухты", "Отметьте мины и откройте воду"),
    ("Три маяка", "Соберите линию раньше бота"),
    ("Грузовой отсек", "Расставьте номера от 1 до 8"),
    ("Ночная смена", "Погасите все окна крестом"),
    ("Четыре в порту", "Бросайте фишки в столбцы"),
    ("Парные знаки", "Запомните восемь пар букв"),
    ("Совет королев", "Расставьте четырёх ферзей"),
    ("Ход под землёй", "Проведите искру к выходу"),
    ("Конная почта", "Обойдите поле ходами коня"),
    ("Код маяка", "Наберите число шестью лампами"),
    ("Цепь сигналов", "Продолжите числовой ряд"),
    ("Последний камень", "Оставьте бота без камней"),
];
const LIST_EN: [(&str, &str); 12] = [
    ("Bay Minesweeper", "Flag mines and clear the water"),
    ("Three Beacons", "Make a line before the bot"),
    ("Cargo Bay", "Put tiles 1 to 8 in order"),
    ("Night Shift", "Turn off windows in a cross"),
    ("Four in Port", "Drop pieces into columns"),
    ("Matching Pairs", "Remember eight pairs of letters"),
    ("Council of Queens", "Place four queens"),
    ("Underground", "Guide the spark to the exit"),
    ("Knight Mail", "Visit every square as a knight"),
    ("Beacon Code", "Use six lamps to form a number"),
    ("Signal Chain", "Continue the number sequence"),
    ("Last Stone", "Leave the bot with no stones"),
];
pub fn list() -> &'static [(&'static str, &'static str)] {
    if crate::i18n::english() {
        &LIST_EN
    } else {
        &LIST
    }
}

/// Отдельный тип для двух игр, где победа определяется длиной прямой.
/// У старшего поля действует сила тяжести, у младшего клетки независимы.
struct Lines {
    width: usize,
    board: Vec<u8>,
    last: Option<usize>,
}
impl Lines {
    fn new(gravity: bool) -> Self {
        Self {
            width: if gravity { 7 } else { 3 },
            board: vec![0; if gravity { 42 } else { 9 }],
            last: None,
        }
    }

    /// Преобразуем щелчок в номер клетки, где остановится фишка.
    fn target(&self, i: usize) -> Option<usize> {
        if i >= self.board.len() {
            return None;
        }
        if self.width == 3 {
            return (self.board[i] == 0).then_some(i);
        }
        (0..6)
            .rev()
            .map(|r| r * 7 + i % 7)
            .find(|&p| self.board[p] == 0)
    }

    /// Для пробы хода центральную клетку считаем уже занятой указанным
    /// игроком. С двух сторон считаем только соседние непрерывные цепочки.
    fn line(&self, i: usize, who: u8) -> bool {
        let w = self.width as isize;
        let h = self.board.len() as isize / w;
        [(1, 0), (0, 1), (1, 1), (1, -1)]
            .into_iter()
            .any(|(dx, dy)| {
                let mut count = 1;
                for step in [-1, 1] {
                    let (mut x, mut y) = (i as isize % w, i as isize / w);
                    loop {
                        x += dx * step;
                        y += dy * step;
                        if !(0..w).contains(&x)
                            || !(0..h).contains(&y)
                            || self.board[(y * w + x) as usize] != who
                        {
                            break;
                        }
                        count += 1;
                    }
                }
                count >= if self.width == 3 { 3 } else { 4 }
            })
    }

    fn turn(&mut self, p: usize, rng: &mut Rng) -> Option<Note> {
        self.board[p] = 1;
        if self.line(p, 1) {
            return Some(Note::new(
                "Победа! Вы собрали линию.",
                "You win! You made a line.",
            ));
        }
        let mut choices: Vec<_> = (0..if self.width == 3 { 9 } else { 7 })
            .filter_map(|i| self.target(i))
            .collect();
        if choices.is_empty() {
            return Some(Note::new(
                "Ничья. Поле заполнено.",
                "Draw. The board is full.",
            ));
        }
        // Приоритет у немедленной победы, затем у блокирования угрозы.
        // Остальные варианты случайны, поэтому бот иногда оставляет вилку.
        rng.shuffle(&mut choices);
        let b = choices
            .iter()
            .copied()
            .find(|&i| self.line(i, 2))
            .or_else(|| choices.iter().copied().find(|&i| self.line(i, 1)))
            .unwrap_or(choices[0]);
        self.board[b] = 2;
        self.last = Some(b);
        if self.line(b, 2) {
            Some(Note::new(
                "Бот собрал линию первым.",
                "The bot made a line first.",
            ))
        } else if !self.board.contains(&0) {
            Some(Note::new(
                "Ничья. Поле заполнено.",
                "Draw. The board is full.",
            ))
        } else {
            None
        }
    }
}

struct Bay {
    mines: [bool; 36],
    open: [bool; 36],
    flags: [bool; 36],
    marking: bool,
}
impl Bay {
    fn near(i: usize, j: usize) -> bool {
        (i % 6).abs_diff(j % 6) <= 1 && (i / 6).abs_diff(j / 6) <= 1
    }
    fn count(&self, i: usize) -> usize {
        (0..36)
            .filter(|&j| self.mines[j] && Self::near(i, j))
            .count()
    }
    fn reveal(&mut self, i: usize, rng: &mut Rng) -> Option<Note> {
        // Ставим мины лишь после выбора первой клетки. Исключается весь
        // квадрат 3×3 вокруг неё, даже если игрок уже поставил флаги.
        if !self.mines.contains(&true) {
            let mut pool: Vec<_> = (0..36).filter(|&j| !Self::near(i, j)).collect();
            rng.shuffle(&mut pool);
            for &j in &pool[..6] {
                self.mines[j] = true;
            }
        }
        if self.mines[i] {
            return Some(Note::new(
                "Подрыв. Мины отмечены звёздочками.",
                "Boom! Asterisks mark the mines.",
            ));
        }
        let mut stack = vec![i];
        while let Some(p) = stack.pop() {
            if self.open[p] || self.flags[p] {
                continue;
            }
            self.open[p] = true;
            if self.count(p) == 0 {
                stack.extend((0..36).filter(|&j| Self::near(p, j) && !self.open[j]));
            }
        }
        (self.open.iter().filter(|&&b| b).count() == 30).then_some(Note::new(
            "Победа! Вся безопасная вода открыта.",
            "You win! All safe water cleared.",
        ))
    }
}

const ORDER: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 0];
fn adjacent(i: usize, j: usize, w: usize) -> bool {
    (i % w).abs_diff(j % w) + (i / w).abs_diff(j / w) == 1
}
fn toggle(lights: &mut [bool; 16], i: usize) {
    for (j, b) in lights.iter_mut().enumerate() {
        if j == i || adjacent(i, j, 4) {
            *b = !*b;
        }
    }
}

/// Коридоры соединяют 25 комнат через одну промежуточную клетку.
/// Из каждой посещённой комнаты идём в случайную новую, затем возвращаемся
/// до ближайшей развилки. Выход достижим при любом начальном числе.
fn maze(rng: &mut Rng) -> [bool; 81] {
    let mut floor = [false; 81];
    floor[0] = true;
    let mut path = vec![0usize];
    while let Some(&p) = path.last() {
        let next: Vec<_> = (0..25)
            .map(|k| k / 5 * 18 + k % 5 * 2)
            .filter(|&j| !floor[j] && (p % 9).abs_diff(j % 9) + (p / 9).abs_diff(j / 9) == 2)
            .collect();
        if next.is_empty() {
            path.pop();
        } else {
            let j = next[rng.roll(next.len())];
            floor[(p + j) / 2] = true;
            floor[j] = true;
            path.push(j);
        }
    }
    floor
}

fn jumps(path: &[usize]) -> Vec<usize> {
    let p = *path.last().unwrap();
    (0..25)
        .filter(|&j| !path.contains(&j) && (p % 5).abs_diff(j % 5) * (p / 5).abs_diff(j / 5) == 2)
        .collect()
}
fn attacks(i: usize, j: usize) -> bool {
    let (a, b) = ((i % 4).abs_diff(j % 4), (i / 4).abs_diff(j / 4));
    a == 0 || b == 0 || a == b
}

struct Sequence {
    terms: [i32; 6],
    answers: [i32; 4],
    round: usize,
}
impl Sequence {
    fn new(rng: &mut Rng, round: usize) -> Self {
        let mut terms = [rng.roll(13) as i32 + 3; 6];
        let k = rng.roll(4) as i32 + 2;
        for i in 1..6 {
            let last = terms[i - 1];
            terms[i] = match round {
                1 => last + k,
                2 => last + k * i as i32,
                3 => last + if i % 2 == 1 { k } else { 1 },
                4 => last * 2 + 1,
                _ if i == 1 => last + k,
                _ => last + terms[i - 2],
            };
        }
        let n = terms[5];
        let mut answers = [n, n - k, n + 1, n + 2 * k];
        rng.shuffle(&mut answers);
        Self {
            terms,
            answers,
            round,
        }
    }
}
enum Game {
    Bay(Bay),
    Lines(Lines),
    Slide([u8; 9]),
    Lights([bool; 16]),
    Pairs {
        cards: [usize; 16],
        found: [bool; 16],
        first: Option<usize>,
        second: Option<usize>,
        ticks: u8,
    },
    Queens([bool; 16]),
    Maze {
        floor: [bool; 81],
        pos: usize,
    },
    Knight(Vec<usize>),
    Binary {
        goal: usize,
        value: usize,
        round: usize,
    },
    Sequence(Sequence),
    Stones {
        left: usize,
        taken: usize,
    },
}

pub struct Set {
    game: Game,
    rng: Rng,
    moves: usize,
    end: Option<Note>,
}

impl Set {
    pub fn new(index: usize, seed: u64) -> Self {
        let mut rng = Rng(seed);
        let game = match index {
            0 => Game::Bay(Bay {
                mines: [false; 36],
                open: [false; 36],
                flags: [false; 36],
                marking: false,
            }),
            1 | 4 => Game::Lines(Lines::new(index == 4)),
            2 => {
                // Только легальные сдвиги от собранной позиции. Нечётное
                // число шагов оставляет пропуск вне исходного угла.
                let mut a = ORDER;
                let (mut prev, mut p) = (9, 8);
                for _ in 0..31 {
                    let choices: Vec<_> =
                        (0..9).filter(|&j| j != prev && adjacent(p, j, 3)).collect();
                    let q = choices[rng.roll(choices.len())];
                    a.swap(p, q);
                    (prev, p) = (p, q);
                }
                Game::Slide(a)
            }
            3 => {
                let mut a = [false; 16];
                for i in 0..16 {
                    if rng.roll(2) == 1 {
                        toggle(&mut a, i);
                    }
                }
                if !a.contains(&true) {
                    toggle(&mut a, 5);
                }
                Game::Lights(a)
            }
            5 => {
                let mut cards = std::array::from_fn(|i| i / 2);
                rng.shuffle(&mut cards);
                Game::Pairs {
                    cards,
                    found: [false; 16],
                    first: None,
                    second: None,
                    ticks: 0,
                }
            }
            6 => Game::Queens([false; 16]),
            7 => Game::Maze {
                floor: maze(&mut rng),
                pos: 0,
            },
            8 => Game::Knight(vec![[0, 4, 20, 24][rng.roll(4)]]),
            9 => Game::Binary {
                goal: rng.roll(63) + 1,
                value: 0,
                round: 1,
            },
            10 => Game::Sequence(Sequence::new(&mut rng, 1)),
            // Первый ход всегда позволяет оставить кратное четырём число.
            _ => Game::Stones {
                left: 16 + rng.roll(3) + 1,
                taken: 0,
            },
        };
        Self {
            game,
            rng,
            moves: 0,
            end: None,
        }
    }

    /// Незнакомые команды, повторные щелчки по закрытым для ввода
    /// клеткам и запоздавшие тики никогда не меняют результат партии.
    pub fn act(&mut self, a: Action) {
        use Action::*;
        if self.end.is_some() {
            return;
        }
        match &mut self.game {
            Game::Bay(b) => match a {
                Button(0) | Space => {
                    b.marking = !b.marking;
                    return;
                }
                Cell(i) if i < 36 && !b.open[i] => {
                    if b.marking {
                        b.flags[i] = !b.flags[i];
                    } else if !b.flags[i] {
                        self.end = b.reveal(i, &mut self.rng);
                    } else {
                        return;
                    }
                }
                _ => return,
            },
            Game::Lines(g) => {
                let Cell(i) = a else { return };
                let Some(p) = g.target(i) else { return };
                self.end = g.turn(p, &mut self.rng);
            }
            Game::Slide(v) => {
                let p = v.iter().position(|&n| n == 0).unwrap();
                let j = match a {
                    Cell(i) if i < 9 => i,
                    Up if p >= 3 => p - 3,
                    Down if p < 6 => p + 3,
                    Left if p > 0 => p - 1,
                    Right if p < 8 => p + 1,
                    _ => return,
                };
                if !adjacent(p, j, 3) {
                    return;
                }
                v.swap(p, j);
                if *v == ORDER {
                    self.end = Some(Note::new(
                        "Победа! Все номера по порядку.",
                        "You win! All tiles are in order.",
                    ));
                }
            }
            Game::Lights(v) => {
                let Cell(i @ 0..16) = a else { return };
                toggle(v, i);
                if !v.contains(&true) {
                    self.end = Some(Note::new(
                        "Победа! Все окна погасли.",
                        "You win! All the lights are off.",
                    ));
                }
            }
            Game::Pairs {
                cards,
                found,
                first,
                second,
                ticks,
            } => {
                if *ticks > 0 {
                    match a {
                        Tick => *ticks -= 1,
                        Button(0) | Space => *ticks = 0,
                        _ => return,
                    }
                    if *ticks == 0 {
                        *first = None;
                        *second = None;
                    }
                    return;
                }
                let Cell(i @ 0..16) = a else { return };
                if found[i] || *first == Some(i) {
                    return;
                }
                let Some(j) = *first else {
                    *first = Some(i);
                    return;
                };
                if cards[i] == cards[j] {
                    found[i] = true;
                    found[j] = true;
                    *first = None;
                    if !found.contains(&false) {
                        self.end = Some(Note::new(
                            "Победа! Найдены все пары.",
                            "You win! All pairs found.",
                        ));
                    }
                } else {
                    *second = Some(i);
                    *ticks = 9;
                }
            }
            Game::Queens(v) => {
                let Cell(i @ 0..16) = a else { return };
                if !v[i] && (0..16).any(|j| v[j] && attacks(i, j)) {
                    return;
                }
                v[i] = !v[i];
                if v.iter().filter(|&&b| b).count() == 4 {
                    self.end = Some(Note::new(
                        "Победа! Все четыре ферзя в безопасности.",
                        "You win! All four queens are safe.",
                    ));
                }
            }
            Game::Maze { floor, pos } => {
                let j = match a {
                    Cell(i) if i < 81 => i,
                    Left | Button(0) if *pos > 0 => *pos - 1,
                    Up | Button(1) if *pos >= 9 => *pos - 9,
                    Down | Button(2) if *pos < 72 => *pos + 9,
                    Right | Button(3) if *pos < 80 => *pos + 1,
                    _ => return,
                };
                if !adjacent(*pos, j, 9) || !floor[j] {
                    return;
                }
                *pos = j;
                if j == 80 {
                    self.end = Some(Note::new(
                        "Победа! Выход найден.",
                        "You win! You found the exit.",
                    ));
                }
            }
            Game::Knight(path) => {
                match a {
                    Cell(i) if jumps(path).contains(&i) => path.push(i),
                    Button(0) if path.len() > 1 => {
                        path.pop();
                    }
                    _ => return,
                }
                if path.len() == 25 {
                    self.end = Some(Note::new(
                        "Победа! Почта доставлена во все 25 домов.",
                        "You win! Mail delivered to all 25 houses.",
                    ));
                }
            }
            Game::Binary { goal, value, round } => {
                let Cell(i @ 0..6) = a else { return };
                *value ^= 32 >> i;
                if *value == *goal {
                    if *round == 5 {
                        self.end = Some(Note::new(
                            "Победа! Переданы все пять кодов.",
                            "You win! All five codes sent.",
                        ));
                    } else {
                        *round += 1;
                        *value = 0;
                        *goal = (*goal + self.rng.roll(62)) % 63 + 1;
                    }
                }
            }
            Game::Sequence(s) => {
                let Button(i @ 0..4) = a else { return };
                if s.answers[i] != s.terms[5] {
                    self.end = Some(Note::new(
                        "Ошибка. Верное число показано в конце ряда.",
                        "Wrong answer. The correct number appears at the end of the sequence.",
                    ));
                } else if s.round == 5 {
                    self.end = Some(Note::new(
                        "Победа! Все пять рядов продолжены верно.",
                        "You win! All five sequences complete.",
                    ));
                } else {
                    *s = Sequence::new(&mut self.rng, s.round + 1);
                }
            }
            Game::Stones { left, taken } => {
                let Button(i @ 0..3) = a else { return };
                if i >= *left {
                    return;
                }
                *left -= i + 1;
                if *left == 0 {
                    self.end = Some(Note::new(
                        "Победа! Вы забрали последний камень.",
                        "You win! You took the last stone.",
                    ));
                } else {
                    // Бот возвращает остаток к кратному четырём, когда может.
                    *taken = if *left % 4 == 0 {
                        self.rng.roll(3) + 1
                    } else {
                        *left % 4
                    };
                    *left -= *taken;
                    if *left == 0 {
                        self.end = Some(Note::new(
                            "Последний камень забрал бот.",
                            "The bot took the last stone.",
                        ));
                    }
                }
            }
        }
        self.moves = self.moves.saturating_add(1);
    }

    pub fn view(&self) -> View {
        use Tone::*;
        let mut v = View {
            score: tr_format!("Ходов: {}", "Moves: {}", self.moves),
            finished: self.end.is_some(),
            ..View::default()
        };
        let status: String;
        let (cols, prompt) = match &self.game {
            Game::Bay(b) => {
                let count = b.flags.iter().filter(|&&b| b).count();
                status = tr_format!(
                    "Режим «{}» / Флагов {count} / Мин 6",
                    "Mode: {} / Flags {count} / Mines 6",
                    if b.marking {
                        tr("Флаг", "Flag")
                    } else {
                        tr("Открыть", "Reveal")
                    }
                );
                v.buttons = vec![
                    if b.marking {
                        tr("Открывать", "Reveal tiles")
                    } else {
                        tr("Ставить флаги", "Place flags")
                    }
                    .into(),
                ];
                for i in 0..36 {
                    v.cells.push(if v.finished && b.mines[i] {
                        Cell::new("×", if b.flags[i] { Good } else { Bad })
                    } else if b.flags[i] {
                        Cell::new(tr("Ф", "Q"), Accent)
                    } else if !b.open[i] {
                        Cell::new("?", Plain)
                    } else if b.count(i) > 0 {
                        Cell::new(b.count(i), Blue)
                    } else {
                        Cell::new("", Muted)
                    });
                }
                (
                    6,
                    tr(
                        "Откройте воду. Число показывает мины в соседних клетках, включая диагонали.",
                        "Reveal safe water. Numbers count mines in adjacent squares, including diagonals.",
                    ),
                )
            }
            Game::Lines(g) => {
                for (i, &n) in g.board.iter().enumerate() {
                    v.cells.push(match n {
                        1 => Cell::new(tr("Х", "X"), Accent),
                        2 => Cell::new(tr("О", "O"), if g.last == Some(i) { Bad } else { Blue }),
                        _ => Cell::new("", Plain),
                    });
                }
                status = tr(
                    "Ваш ход / Вы играете за Х, бот за О",
                    "Your turn / You play X, the bot plays O",
                )
                .into();
                (
                    g.width,
                    if g.width == 3 {
                        tr(
                            "Соберите три знака в ряд по вертикали, горизонтали или диагонали.",
                            "Make a line of three horizontally, vertically or diagonally.",
                        )
                    } else {
                        tr(
                            "Выберите столбец. Фишка упадёт вниз. Соберите четыре в ряд, можно по диагонали.",
                            "Choose a column to drop a piece. Make a line of four in any direction, including diagonals.",
                        )
                    },
                )
            }
            Game::Slide(nums) => {
                for (i, &n) in nums.iter().enumerate() {
                    v.cells.push(if n == 0 {
                        Cell::new("", Muted)
                    } else {
                        Cell::new(n, if ORDER[i] == n { Good } else { Plain })
                    });
                }
                status = tr(
                    "Щёлкните рядом с пропуском или перемещайте его стрелками.",
                    "Click next to the gap or move it with the arrow keys.",
                )
                .into();
                (
                    3,
                    tr(
                        "Выстройте числа от 1 до 8 по строкам. В правом нижнем углу оставьте пропуск.",
                        "Arrange numbers 1 to 8 in rows. Leave the bottom right corner empty.",
                    ),
                )
            }
            Game::Lights(a) => {
                for &b in a {
                    v.cells.push(if b {
                        Cell::new("●", Accent)
                    } else {
                        Cell::new("", Muted)
                    });
                }
                status = tr_format!(
                    "Горит окон: {}",
                    "Lit windows: {}",
                    a.iter().filter(|&&b| b).count()
                );
                (
                    4,
                    tr(
                        "Погасите все окна. Щелчок меняет окно и его соседей сверху, снизу, слева и справа.",
                        "Turn off every light. Each click toggles one window and its four direct neighbors.",
                    ),
                )
            }
            Game::Pairs {
                cards,
                found,
                first,
                second,
                ticks,
            } => {
                let letters = if crate::i18n::english() {
                    ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H']
                } else {
                    ['А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З']
                };
                for i in 0..16 {
                    v.cells.push(if found[i] {
                        Cell::new(letters[cards[i]], Good)
                    } else if [*first, *second].contains(&Some(i)) {
                        Cell::new(letters[cards[i]], Accent)
                    } else {
                        Cell::new("?", Plain)
                    });
                }
                v.ticking = *ticks > 0;
                status = if v.ticking {
                    v.buttons.push(tr("Закрыть пару", "Hide pair").into());
                    tr(
                        "Буквы разные. Запомните их позиции.",
                        "No match. Remember their positions.",
                    )
                } else if first.is_some() {
                    tr("Выберите вторую карточку.", "Select the second card.")
                } else {
                    tr("Откройте карточку.", "Turn over a card.")
                }
                .into();
                v.score = tr_format!(
                    "Пар: {}/8 / Попыток: {}",
                    "Pairs: {}/8 / Attempts: {}",
                    found.iter().filter(|&&b| b).count() / 2,
                    self.moves
                );
                (
                    4,
                    tr(
                        "Открывайте по две карточки. Найдите все пары одинаковых букв.",
                        "Flip two cards at a time. Find all matching pairs of letters.",
                    ),
                )
            }
            Game::Queens(q) => {
                for i in 0..16 {
                    v.cells.push(if q[i] {
                        Cell::new(tr("Ф", "F"), Accent)
                    } else if (0..16).any(|j| q[j] && attacks(i, j)) {
                        Cell::new("×", Muted)
                    } else {
                        Cell::new("", Good)
                    });
                }
                status = tr(
                    "Крестики под боем. Чтобы снять ферзя, нажмите на него.",
                    "Crosses mark attacked squares. Click a queen to remove it.",
                )
                .into();
                (
                    4,
                    tr(
                        "Поставьте четырёх ферзей. Они не должны делить строку, столбец или диагональ.",
                        "Place four queens so none share a row, column or diagonal.",
                    ),
                )
            }
            Game::Maze { floor, pos } => {
                for (i, &open) in floor.iter().enumerate() {
                    v.cells.push(if i == *pos {
                        Cell::new("●", Accent)
                    } else if i == 80 {
                        Cell::new(tr("В", "E"), Good)
                    } else if open {
                        Cell::new("", Blue)
                    } else {
                        Cell::new("■", Muted)
                    });
                }
                v.buttons = ["←", "↑", "↓", "→"].map(String::from).to_vec();
                status = tr(
                    "Искра в пути / Стены отмечены квадратами",
                    "Spark in transit / Squares mark walls",
                )
                .into();
                (
                    9,
                    tr(
                        "Дойдите до выхода В. Используйте стрелки или нажимайте соседнюю клетку прохода.",
                        "Reach exit E. Use the arrow keys or click an adjacent open square.",
                    ),
                )
            }
            Game::Knight(path) => {
                let next = jumps(path);
                for i in 0..25 {
                    v.cells.push(if path.last() == Some(&i) {
                        Cell::new(tr("К", "N"), Accent)
                    } else if next.contains(&i) {
                        Cell::new("+", Good)
                    } else if let Some(n) = path.iter().position(|&p| p == i) {
                        Cell::new(n + 1, Muted)
                    } else {
                        Cell::new("", Plain)
                    });
                }
                if path.len() > 1 {
                    v.buttons.push(tr("Шаг назад", "Undo").into());
                }
                status = if next.is_empty() {
                    tr(
                        "Тупик. Вернитесь на шаг назад.",
                        "Dead end. Go back one step.",
                    )
                } else {
                    tr(
                        "Доступные дома отмечены плюсом.",
                        "Plus signs mark reachable houses.",
                    )
                }
                .into();
                v.score = tr_format!("Домов: {}/25", "Houses: {}/25", path.len());
                (
                    5,
                    tr(
                        "Посетите каждый дом один раз. Ход коня идёт на две клетки прямо и одну в сторону.",
                        "Visit each house once. Move two squares in one direction and one at a right angle.",
                    ),
                )
            }
            Game::Binary { goal, value, round } => {
                for i in 0..6 {
                    let weight = 32 >> i;
                    v.cells.push(Cell::new(
                        weight,
                        if value & weight != 0 { Good } else { Muted },
                    ));
                }
                status = tr_format!(
                    "Сумма {value} / Требуется {goal}",
                    "Sum {value} / Target {goal}"
                );
                v.score = tr_format!("Код {round}/5", "Code {round}/5");
                (
                    6,
                    tr(
                        "Наберите заданную сумму. Нажмите на лампу, чтобы добавить или убрать её значение.",
                        "Reach the target sum. Click a lamp to add or remove its value.",
                    ),
                )
            }
            Game::Sequence(s) => {
                for (i, &term) in s.terms.iter().enumerate() {
                    v.cells.push(if i < 5 {
                        Cell::new(term, Plain)
                    } else if v.finished {
                        Cell::new(term, Blue)
                    } else {
                        Cell::new("?", Accent)
                    });
                }
                v.buttons = s.answers.iter().map(ToString::to_string).collect();
                status = tr(
                    "Выберите ответ под рядом.",
                    "Choose an answer below the sequence.",
                )
                .into();
                v.score = tr_format!("Ряд {}/5", "Sequence {}/5", s.round);
                (
                    6,
                    tr(
                        "Продолжите ряд. Правило меняется в каждом раунде. Одна ошибка завершает игру.",
                        "Continue the sequence. Each round uses a new rule. One mistake ends the game.",
                    ),
                )
            }
            Game::Stones { left, taken } => {
                for i in 0..20 {
                    v.cells.push(if i < *left {
                        Cell::new("●", Blue)
                    } else {
                        Cell::new("", Muted)
                    });
                }
                v.buttons = (1..=(*left).min(3))
                    .map(|k| tr_format!("Взять {k}", "Take {k}"))
                    .collect();
                status = if *taken == 0 {
                    tr_format!(
                        "Вы ходите первым. Камней: {left}",
                        "You go first. Stones: {left}"
                    )
                } else {
                    tr_format!(
                        "Бот взял {taken} / Осталось {left}",
                        "Bot took {taken} / Remaining {left}"
                    )
                };
                (
                    5,
                    tr(
                        "Берите по очереди с ботом от одного до трёх камней. Побеждает взявший последний.",
                        "Take turns with the bot. Take 1 to 3 stones per turn. Whoever takes the last one wins.",
                    ),
                )
            }
        };
        v.cols = cols;
        v.prompt = prompt.into();
        v.status = if let Some(result) = &self.end {
            v.ticking = false;
            v.buttons.clear();
            result.to_string()
        } else {
            status
        };
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::{Button as Press, Cell as Tap, Tick};

    #[test]
    fn catalog_and_input_bounds() {
        for (i, (name, subtitle)) in LIST.iter().enumerate() {
            assert!(name.chars().count() <= 20 && subtitle.chars().count() <= 35);
            let mut s = Set::new(i, 71);
            for a in [Tap(usize::MAX), Press(usize::MAX), Tick] {
                s.act(a);
            }
            let v = s.view();
            assert!(v.prompt.chars().count() <= 95 && !v.status.is_empty());
            assert!(v.cols > 0 && v.cols <= 9 && v.cells.len() <= 9 * v.cols);
            assert!(v.buttons.len() <= 5 && !v.finished && !v.ticking);
            assert_eq!(s.moves, 0);
            for a in [
                Action::Up,
                Action::Down,
                Action::Left,
                Action::Right,
                Action::Space,
            ] {
                s.act(a);
            }
        }
    }

    #[test]
    fn safe_start_and_uncover_water() {
        for i in 0..36 {
            let mut s = Set::new(0, i as u64);
            s.act(Press(0));
            s.act(Tap(i));
            assert_eq!(s.view().cells[i].text, "Ф");
            s.act(Tap(i));
            s.act(Press(0));
            s.act(Tap(i));
            let Game::Bay(b) = &s.game else {
                unreachable!()
            };
            assert_eq!(b.count(i), 0);
            assert_eq!(b.mines.iter().filter(|&&b| b).count(), 6);
            let mines = b.mines;
            for (p, &mine) in mines.iter().enumerate() {
                if !mine {
                    s.act(Tap(p));
                }
            }
            assert!(s.view().status.starts_with("Победа"));
        }
    }

    #[test]
    fn gravity_win_and_bot_block() {
        let mut g = Lines::new(true);
        assert_eq!(g.target(0), Some(35));
        g.board[35..38].fill(1);
        assert_eq!(g.target(0), Some(28));
        assert!(
            g.turn(38, &mut Rng(0))
                .unwrap()
                .to_string()
                .starts_with("Победа")
        );
        let mut g = Lines::new(false);
        g.board[0] = 1;
        g.board[4] = 2;
        assert!(g.turn(1, &mut Rng(1)).is_none());
        assert_eq!(g.last, Some(2));
        g.board[3] = 2;
        assert!(
            g.turn(7, &mut Rng(2))
                .unwrap()
                .to_string()
                .starts_with("Бот")
        );
    }

    #[test]
    fn slide_lights_and_queens() {
        let mut s = Set::new(2, 7);
        s.game = Game::Slide([1, 2, 3, 4, 5, 6, 7, 0, 8]);
        s.act(Tap(8));
        assert!(s.view().finished);
        let mut s = Set::new(3, 8);
        let mut lights = [false; 16];
        toggle(&mut lights, 3);
        assert_eq!(lights.iter().filter(|&&b| b).count(), 3);
        assert!(!lights[4]);
        s.game = Game::Lights(lights);
        s.act(Tap(3));
        assert!(s.view().finished);
        let mut s = Set::new(6, 0);
        for i in [1, 2, 7, 8, 14] {
            s.act(Tap(i));
        }
        assert!(s.view().finished);
        assert_eq!(s.moves, 4);
    }

    #[test]
    fn cards_delay_and_completion() {
        let mut s = Set::new(5, 42);
        let Game::Pairs { cards, .. } = s.game else {
            unreachable!()
        };
        s.act(Tap(0));
        s.act(Tap(cards.iter().position(|&n| n != cards[0]).unwrap()));
        assert!(s.view().ticking);
        for _ in 0..9 {
            s.act(Tick);
        }
        assert!(!s.view().ticking);
        assert_eq!(s.view().cells[0].text, "?");
        for n in 0..8 {
            for (i, &item) in cards.iter().enumerate() {
                if n == item {
                    s.act(Tap(i));
                }
            }
        }
        let v = s.view();
        assert!(v.finished && v.cells.iter().all(|c| c.tone == Tone::Good));
    }

    #[test]
    fn maze_is_connected_and_playable() {
        for seed in 0..32 {
            let mut s = Set::new(7, seed);
            let Game::Maze { floor, .. } = s.game else {
                unreachable!()
            };
            let mut from = [None; 81];
            from[0] = Some(0);
            let mut stack = vec![0];
            while let Some(p) = stack.pop() {
                for j in 0..81 {
                    if floor[j] && adjacent(j, p, 9) && from[j].is_none() {
                        from[j] = Some(p);
                        stack.push(j);
                    }
                }
            }
            assert_eq!(from.iter().flatten().count(), 49);
            let mut p = 80;
            let mut path = vec![];
            while p > 0 {
                path.push(p);
                p = from[p].unwrap();
            }
            for i in path.into_iter().rev() {
                s.act(Tap(i));
            }
            assert!(s.view().finished);
        }
    }

    #[test]
    fn knight_can_visit_every_cell() {
        // В тесте ищем полный маршрут, отдавая приоритет клеткам,
        // из которых остаётся меньше вариантов следующего хода.
        fn tour(p: &mut Vec<usize>) -> bool {
            if p.len() == 25 {
                return true;
            }
            let mut options = jumps(p);
            options.sort_by_key(|&j| {
                p.push(j);
                let k = jumps(p).len();
                p.pop();
                k
            });
            for j in options {
                p.push(j);
                if tour(p) {
                    return true;
                }
                p.pop();
            }
            false
        }
        for start in [0, 4, 20, 24] {
            let mut path = vec![start];
            assert!(tour(&mut path));
            let mut s = Set::new(8, 0);
            s.game = Game::Knight(vec![start]);
            s.act(Tap(path[1]));
            s.act(Press(0));
            for &i in &path[1..] {
                s.act(Tap(i));
            }
            assert!(s.view().finished);
        }
    }

    #[test]
    fn codes_sequences_and_stones_can_be_won() {
        for seed in 0..24 {
            let mut s = Set::new(9, seed);
            for _ in 0..5 {
                let Game::Binary { goal, .. } = s.game else {
                    unreachable!()
                };
                for i in 0..6 {
                    if goal & (32 >> i) != 0 {
                        s.act(Tap(i));
                    }
                }
            }
            assert!(s.view().finished);
            let mut s = Set::new(10, seed);
            for _ in 0..5 {
                let Game::Sequence(q) = &s.game else {
                    unreachable!()
                };
                let k = q.answers.iter().position(|&x| x == q.terms[5]).unwrap();
                s.act(Press(k));
            }
            assert!(s.view().status.starts_with("Победа"));
            let mut s = Set::new(11, seed);
            for _ in 0..5 {
                let Game::Stones { left, .. } = s.game else {
                    unreachable!()
                };
                s.act(Press(left % 4 - 1));
            }
            assert!(s.view().status.starts_with("Победа"));
        }
    }
}
