//! Короткие игры со словами, счётом и памятью. Все задания и ответы
//! входят в поставку. Единственный источник случайности — начальное зерно.
use super::core::*;

pub const LIST: [(&str, &str); 12] = [
    ("Словомешалка", "Соберите слово по подсказке"),
    ("За кадром", "Откройте слово по буквам"),
    ("Мудрость вразбивку", "Верните слова на свои места"),
    ("Буква-шпион", "Найдите гостя среди близнецов"),
    ("Два указателя", "Читайте слово или следите за знаком"),
    ("Тайное число", "Сузьте поиск за семь ходов"),
    ("Устный счёт", "Сложите числа по памяти"),
    ("Эхо", "Повторите вспышки по порядку"),
    ("Квадрат пятнадцати", "Добейтесь восьми равных сумм"),
    ("Диктор", "Поставьте ударение в слове"),
    ("Три знака", "Подберите действия для цели"),
    ("Строка в эфире", "Отыщите слово по прямой"),
];

// Регистр и Ё важны. В словаре только заглавные буквы русского алфавита.
// Подсказка остаётся на экране, даже когда игрок ошибается.
const WORDS: &[(&str, &str)] = &[
    ("БУБЛИК", "Выпечка с дыркой"),
    ("КАПИБАРА", "Самый крупный грызун"),
    ("ПЕЛЬМЕНЬ", "Мясо в тесте из морозилки"),
    ("ХОМЯК", "Мастер набивать щёки"),
    ("ШАРФ", "Греет шею зимой"),
    ("ПОПУГАЙ", "Пернатый любитель повторять"),
    ("МИКРОФОН", "Ловит голос в студии"),
    ("КАРАОКЕ", "Здесь подпевают фонограмме"),
    ("КАКТУС", "Колючий житель подоконника"),
    ("ЁЖИК", "Колючий житель леса"),
    ("ВАЛЕНОК", "Зимняя обувь из шерсти"),
    ("БАРАБАН", "По нему бьют палочками"),
    ("ПОПКОРН", "Громкий сосед в кинотеатре"),
    ("БЕЛКА", "В колесе или на ёлке"),
    ("ПРЯНИК", "Сладкая пара кнуту"),
    ("КОМАР", "Пищит у уха летней ночью"),
];
const ABC: &str = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ";
const SAYINGS: &[&str] = &[
    "Делу время потехе час",
    "Семь раз отмерь один раз отрежь",
    "Тише едешь дальше будешь",
    "Слово не воробей вылетит не поймаешь",
    "Без труда не вытащишь и рыбку из пруда",
    "Смех без причины признак дурачины",
    "Сделал дело гуляй смело",
    "Старый друг лучше новых двух",
];
const TWINS: &[(char, char)] = &[
    ('Ш', 'Щ'),
    ('И', 'Й'),
    ('О', 'С'),
    ('П', 'Л'),
    ('Е', 'Ё'),
    ('Г', 'Т'),
    ('Ь', 'Ъ'),
    ('З', 'Э'),
    ('Р', 'В'),
    ('Н', 'И'),
];
// Ударная гласная указана единственной заглавной буквой. Так ударение
// нельзя случайно сдвинуть, перепутав байты UTF-8 с позициями букв.
const ACCENTS: &[&str] = &[
    "звонИт",
    "тОрты",
    "каталОг",
    "щавЕль",
    "красИвее",
    "жалюзИ",
    "договОр",
    "баловАть",
    "свЁкла",
    "квартАл",
    "кУхонный",
    "срЕдства",
    "алфавИт",
    "началА",
    "тУфля",
    "экспЕрт",
    "шАрфы",
    "досУг",
    "портфЕль",
    "цепОчка",
];

/// В каждой партии хранится ровно одно состояние. Индексы клеток везде
/// отсчитываются слева направо, сверху вниз. Нажатия вне поля игнорируются.
enum Game {
    Letters {
        id: usize,
        pile: Vec<char>,
        picked: Vec<usize>,
        attempts: usize,
    },
    Mask {
        id: usize,
        known: Vec<char>,
        misses: usize,
    },
    Saying {
        answer: Vec<&'static str>,
        tiles: Vec<&'static str>,
        selected: Option<usize>,
        moves: usize,
    },
    Spy {
        pairs: Vec<usize>,
        odd: usize,
        misses: usize,
    },
    Signs {
        word: usize,
        sign: usize,
        read: bool,
        done: usize,
        points: usize,
    },
    Number {
        goal: usize,
        lo: usize,
        hi: usize,
        tried: Vec<usize>,
    },
    Sum {
        terms: [i32; 5],
        ticks: usize,
        answer: String,
        tries: usize,
    },
    Echo {
        path: Vec<usize>,
        ticks: usize,
        cursor: usize,
        misses: usize,
    },
    Square {
        tiles: [u8; 9],
        selected: Option<usize>,
        moves: usize,
    },
    Stress {
        ids: Vec<usize>,
        points: usize,
    },
    Operators {
        nums: [i32; 4],
        goal: i32,
        ops: Vec<usize>,
        attempts: usize,
    },
    Search {
        board: Vec<char>,
        ids: Vec<usize>,
        from: Option<usize>,
        tries: usize,
    },
}
pub struct Set {
    game: Game,
    rng: Rng,
    note: String,
    finished: bool,
}

/// Перемешивание может вернуть исходную последовательность, особенно при
/// повторах. Циклический сдвиг гарантирует задачу для всех наших наборов.
fn scramble<T: PartialEq + Clone>(r: &mut Rng, items: &[T]) -> Vec<T> {
    let mut v = items.to_vec();
    r.shuffle(&mut v);
    if v == items {
        v.rotate_left(1)
    }
    v
}
fn sample(r: &mut Rng, n: usize, k: usize) -> Vec<usize> {
    let mut ids: Vec<_> = (0..n).collect();
    r.shuffle(&mut ids);
    ids.truncate(k);
    ids
}
fn glyphs(pile: &[char], picked: &[usize]) -> String {
    picked.iter().map(|&i| pile[i]).collect()
}
const SIGNS: [&str; 4] = ["←", "↑", "→", "↓"];
const DIRECTIONS: [&str; 4] = ["ВЛЕВО", "ВВЕРХ", "ВПРАВО", "ВНИЗ"];
const OPS: [&str; 3] = ["+", "−", "×"];
fn calc(nums: &[i32; 4], ops: &[usize]) -> i32 {
    // Не больше трёх действий над однозначными числами. Даже при
    // перемножении всех четырёх цифр модуль результата не превысит 6561.
    ops.iter()
        .zip(&nums[1..])
        .fold(nums[0], |a, (&op, &b)| match op {
            0 => a + b,
            1 => a - b,
            _ => a * b,
        })
}
const LINES: [[usize; 3]; 8] = [
    [0, 1, 2],
    [3, 4, 5],
    [6, 7, 8],
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [0, 4, 8],
    [2, 4, 6],
];
fn full(board: &[u8; 9], line: &[usize; 3]) -> bool {
    line.iter().map(|&i| board[i]).sum::<u8>() == 15
}
fn count(board: &[u8; 9]) -> usize {
    LINES.iter().filter(|l| full(board, l)).count()
}

/// Щелчки по одной плитке дважды отменяют выделение. Плитки с одинаковым
/// текстом тоже взаимозаменяемы, например два «не» внутри пословицы.
fn swap<T>(tiles: &mut [T], selected: &mut Option<usize>, i: usize, moves: &mut usize) {
    if i >= tiles.len() {
        return;
    }
    if let Some(first) = selected.take() {
        if first != i {
            tiles.swap(first, i);
            *moves += 1;
        }
    } else {
        *selected = Some(i)
    }
}

const SIDE: usize = 8;
const HIDDEN: &[&str] = &[
    "ЧАЙНИК",
    "КОТЁНОК",
    "СИРЕНЬ",
    "МЕТРО",
    "РЕКА",
    "КОМЕТА",
    "СВИСТОК",
    "ГИТАРА",
    "СОЛНЦЕ",
    "РАДУГА",
];
fn grid(r: &mut Rng, word: &str) -> Vec<char> {
    // Выбор первой клетки с учётом длины и направления исключает перенос
    // через границу строки. Допускаются оба порядка чтения на восьми лучах.
    let alphabet: Vec<_> = ABC.chars().collect();
    let mut board: Vec<_> = (0..SIDE * SIDE)
        .map(|_| alphabet[r.roll(alphabet.len())])
        .collect();
    let (dx, dy) = [
        (1, 0),
        (0, 1),
        (1, 1),
        (1, -1),
        (-1, 0),
        (0, -1),
        (-1, -1),
        (-1, 1),
    ][r.roll(8)];
    let span = word.chars().count() - 1;
    let mut start = |d: i32| -> i32 {
        (match d {
            0 => r.roll(SIDE),
            1 => r.roll(SIDE - span),
            _ => span + r.roll(SIDE - span),
        }) as i32
    };
    let (x, y) = (start(dx), start(dy));
    for (n, c) in word.chars().enumerate() {
        board[(y + dy * n as i32) as usize * SIDE + (x + dx * n as i32) as usize] = c
    }
    board
}
fn found(board: &[char], start: usize, end: usize, word: &str) -> bool {
    // Принимаем и случайную вторую копию слова, если она появилась на поле.
    let (x, y) = ((start % SIDE) as i32, (start / SIDE) as i32);
    let (dx, dy) = ((end % SIDE) as i32 - x, (end / SIDE) as i32 - y);
    let span = word.chars().count() as i32 - 1;
    if dx.abs().max(dy.abs()) != span || !(dx == 0 || dy == 0 || dx.abs() == dy.abs()) {
        return false;
    }
    word.chars().enumerate().all(|(i, c)| {
        let col = x + dx.signum() * i as i32;
        let row = y + dy.signum() * i as i32;
        board[row as usize * SIDE + col as usize] == c
    })
}
const STEP: usize = 14;
const FLASH: usize = 8;
// Сначала даём прочитать подсказку. В начале каждого следующего раунда
// эта пауза отделяет последний клик от первой вспышки новой цепочки.
const READY: usize = 13;
impl Set {
    pub fn new(index: usize, seed: u64) -> Self {
        let mut r = Rng(seed);
        let game = match index {
            0 => {
                let id = r.roll(WORDS.len());
                let letters: Vec<_> = WORDS[id].0.chars().collect();
                Game::Letters {
                    id,
                    pile: scramble(&mut r, &letters),
                    picked: vec![],
                    attempts: 0,
                }
            }
            1 => Game::Mask {
                id: r.roll(WORDS.len()),
                known: vec![],
                misses: 0,
            },
            2 => {
                let answer: Vec<_> = SAYINGS[r.roll(SAYINGS.len())].split_whitespace().collect();
                let tiles = scramble(&mut r, &answer);
                Game::Saying {
                    answer,
                    tiles,
                    selected: None,
                    moves: 0,
                }
            }
            3 => Game::Spy {
                pairs: sample(&mut r, TWINS.len(), 5),
                odd: r.roll(36),
                misses: 0,
            },
            4 => Game::Signs {
                word: r.roll(4),
                sign: r.roll(4),
                read: r.roll(2) == 0,
                done: 0,
                points: 0,
            },
            5 => Game::Number {
                goal: r.roll(81) + 1,
                lo: 1,
                hi: 81,
                tried: vec![],
            },
            6 => {
                // Конечная сумма всегда положительная и двузначная.
                let mut terms = [30 + r.roll(20) as i32, 0, 0, 0, 0];
                for (i, n) in terms[1..].iter_mut().enumerate() {
                    *n = (2 + r.roll(9) as i32) * if i % 2 == 0 { 1 } else { -1 };
                }
                r.shuffle(&mut terms[1..]);
                Game::Sum {
                    terms,
                    ticks: 0,
                    answer: String::new(),
                    tries: 0,
                }
            }
            7 => Game::Echo {
                path: vec![r.roll(9), r.roll(9)],
                ticks: 0,
                cursor: 0,
                misses: 0,
            },
            8 => {
                // Числа ровно от 1 до 9, значит квадрат всегда разрешим.
                let mut tiles = [8, 1, 6, 3, 5, 7, 4, 9, 2];
                r.shuffle(&mut tiles);
                if count(&tiles) == 8 {
                    tiles.swap(0, 1)
                }
                Game::Square {
                    tiles,
                    selected: None,
                    moves: 0,
                }
            }
            9 => Game::Stress {
                ids: sample(&mut r, ACCENTS.len(), 6),
                points: 0,
            },
            10 => {
                let nums = std::array::from_fn(|_| (r.roll(8) + 2) as i32);
                // Строим цель из допустимых операций. Игрок вправе найти
                // другой способ получить тот же результат.
                let goal = calc(&nums, &[r.roll(3), r.roll(3), r.roll(2)]);
                Game::Operators {
                    nums,
                    goal,
                    ops: vec![],
                    attempts: 0,
                }
            }
            _ => {
                let ids = sample(&mut r, HIDDEN.len(), 3);
                let board = grid(&mut r, HIDDEN[ids[2]]);
                Game::Search {
                    board,
                    ids,
                    from: None,
                    tries: 0,
                }
            }
        };
        Self {
            game,
            rng: r,
            note: String::new(),
            finished: false,
        }
    }

    pub fn act(&mut self, a: Action) {
        // После результата партия заморожена. Повторный запуск и переход
        // обратно в библиотеку выполняет общий экран игр.
        if self.finished {
            return;
        }
        use Action::*;
        let note = &mut self.note;
        let r = &mut self.rng;
        match &mut self.game {
            Game::Letters {
                id,
                pile,
                picked,
                attempts,
            } => {
                match a {
                    Cell(i) if i < pile.len() && !picked.contains(&i) => picked.push(i),
                    Button(0) | Left => {
                        picked.pop();
                    }
                    Button(1) => picked.clear(),
                    _ => return,
                }
                note.clear();
                if picked.len() == pile.len() {
                    *attempts += 1;
                    self.finished = glyphs(pile, picked) == WORDS[*id].0;
                    *note = if self.finished {
                        "Получилось!"
                    } else {
                        "Пока не сходится. Отмените букву."
                    }
                    .into();
                }
            }
            Game::Mask { id, known, misses } => {
                let Cell(i) = a else { return };
                let Some(c) = ABC.chars().nth(i) else { return };
                if known.contains(&c) {
                    return;
                }
                known.push(c);
                let word = WORDS[*id].0;
                if !word.contains(c) {
                    *misses += 1
                }
                if word.chars().all(|l| known.contains(&l)) {
                    *note = format!("Угадано! {word}");
                    self.finished = true;
                } else if *misses == 6 {
                    *note = format!("Попытки закончились. Ответ — {word}");
                    self.finished = true;
                }
            }
            Game::Saying {
                answer,
                tiles,
                selected,
                moves,
            } => {
                let Cell(i) = a else { return };
                swap(tiles, selected, i, moves);
                if tiles == answer {
                    self.finished = true;
                    *note = "Всё на своих местах!".into();
                }
            }
            Game::Spy { pairs, odd, misses } => {
                let Cell(i @ 0..36) = a else { return };
                if i == *odd {
                    pairs.pop();
                    *note = "Шпион найден!".into();
                    if pairs.is_empty() {
                        self.finished = true
                    } else {
                        *odd = (*odd + 1 + r.roll(35)) % 36
                    }
                } else {
                    *misses += 1;
                    *note = "Эта буква как все.".into();
                    if *misses == 3 {
                        self.finished = true;
                        *note = "Три промаха. Шпион подсвечен.".into()
                    }
                }
            }
            Game::Signs {
                word,
                sign,
                read,
                done,
                points,
            } => {
                let i = match a {
                    Left => 0,
                    Up => 1,
                    Right => 2,
                    Down => 3,
                    Button(i @ 0..4) => i,
                    _ => return,
                };
                let expected = if *read { *word } else { *sign };
                if i == expected {
                    *points += 1;
                    *note = "Верно!".into()
                } else {
                    *note = format!("Нужно было {}", SIGNS[expected]);
                }
                *done += 1;
                if *done == 10 {
                    self.finished = true;
                    *note = format!("Верно {} из 10", *points);
                } else {
                    *word = r.roll(4);
                    *sign = r.roll(4);
                    *read = r.roll(2) == 0;
                }
            }
            Game::Number {
                goal,
                lo,
                hi,
                tried,
            } => {
                let Cell(i @ 0..81) = a else { return };
                let n = i + 1;
                if n < *lo || n > *hi {
                    return;
                }
                tried.push(n);
                if n == *goal {
                    self.finished = true;
                    *note = format!("Угадали! Это {n}.")
                } else if tried.len() == 7 {
                    self.finished = true;
                    *note = format!("Ходы кончились. Было загадано {}", *goal)
                } else if n < *goal {
                    *lo = n + 1;
                    *note = format!("Больше {n}")
                } else {
                    *hi = n - 1;
                    *note = format!("Меньше {n}")
                }
            }
            Game::Sum {
                terms,
                ticks,
                answer,
                tries,
            } => {
                if *ticks < STEP * terms.len() {
                    if a == Tick {
                        *ticks += 1
                    }
                    return;
                }
                match a {
                    Cell(i @ 0..10) if answer.len() < 2 => {
                        note.clear();
                        answer.push((b'0' + i as u8) as char)
                    }
                    Button(0) | Left => {
                        answer.pop();
                    }
                    Button(1) | Space if !answer.is_empty() => {
                        *tries += 1;
                        let total = terms.iter().sum::<i32>();
                        if answer.parse::<i32>().ok() == Some(total) {
                            self.finished = true;
                            *note = format!("Сумма верна! {total}")
                        } else if *tries >= 3 {
                            self.finished = true;
                            *note = format!("Три промаха. Сумма равна {total}")
                        } else {
                            answer.clear();
                            *note = "Проверьте сумму.".into()
                        }
                    }
                    Button(2) => {
                        *ticks = 0;
                        answer.clear();
                        note.clear()
                    }
                    _ => {}
                }
            }
            Game::Echo {
                path,
                ticks,
                cursor,
                misses,
            } => {
                // Короткое гашение между вспышками позволяет отличить два
                // последовательных показа одной клетки от длинного показа.
                if *ticks < READY + FLASH * path.len() {
                    if a == Tick {
                        *ticks += 1
                    }
                    return;
                }
                let Cell(i @ 0..9) = a else { return };
                if i != path[*cursor] {
                    *misses += 1;
                    *cursor = 0;
                    if *misses == 3 {
                        self.finished = true;
                        *note = "Три промаха. Попробуйте ещё раз.".into();
                    } else {
                        *ticks = 0;
                        *note = "Повторяем ту же цепочку.".into();
                    }
                } else {
                    *cursor += 1;
                    *note = format!("Принято {} из {}", *cursor, path.len());
                    if *cursor == path.len() {
                        if path.len() == 6 {
                            self.finished = true;
                            *note = "Шесть вспышек без ошибки!".into()
                        } else {
                            path.push(r.roll(9));
                            *ticks = 0;
                            *cursor = 0;
                            *note = "Добавляем одну вспышку.".into();
                        }
                    }
                }
            }
            Game::Square {
                tiles,
                selected,
                moves,
            } => {
                let Cell(i) = a else { return };
                swap(tiles, selected, i, moves);
                if count(tiles) == 8 {
                    self.finished = true;
                    *note = "Все восемь сумм равны 15!".into()
                }
            }
            Game::Stress { ids, points } => {
                let Cell(i) = a else { return };
                let word = ACCENTS[*ids.last().unwrap()];
                let Some(c) = word.chars().nth(i) else { return };
                if !"аеёиоуыэюяАЕЁИОУЫЭЮЯ".contains(c) {
                    *note = "Выберите гласную.".into();
                    return;
                }
                if c.is_uppercase() {
                    *points += 1;
                    *note = format!("Верно! {word}")
                } else {
                    *note = format!("Правильно — {word}")
                }
                ids.pop();
                self.finished = ids.is_empty();
            }
            Game::Operators {
                nums,
                goal,
                ops,
                attempts,
            } => {
                match a {
                    Button(i @ 0..3) if ops.len() < 3 => ops.push(i),
                    Button(3) | Left => {
                        ops.pop();
                    }
                    Button(4) => ops.clear(),
                    _ => return,
                }
                note.clear();
                if ops.len() == 3 {
                    *attempts += 1;
                    self.finished = calc(nums, ops) == *goal;
                    *note = if self.finished {
                        "Точно в цель!"
                    } else {
                        "Мимо. Замените знак."
                    }
                    .into()
                }
            }
            Game::Search {
                board,
                ids,
                from,
                tries,
            } => {
                let Cell(i) = a else { return };
                if i >= board.len() {
                    return;
                }
                let Some(start) = from.take() else {
                    *from = Some(i);
                    note.clear();
                    return;
                };
                if start == i {
                    return;
                }
                *tries += 1;
                let word = HIDDEN[*ids.last().unwrap()];
                if found(board, start, i, word) {
                    ids.pop();
                    *note = format!("Найдено слово {word}!");
                    if let Some(&next) = ids.last() {
                        *board = grid(r, HIDDEN[next]);
                    } else {
                        self.finished = true;
                    }
                } else {
                    *note = "Попробуйте другую линию.".into()
                }
            }
        }
    }

    /// Отрисовка не потребляет случайных чисел и не продвигает часы.
    /// При скрытии экрана достаточно перестать посылать Tick.
    pub fn view(&self) -> View {
        use Tone::*;
        let mut v = View {
            finished: self.finished,
            status: self.note.clone(),
            cols: 1,
            ..View::default()
        };
        match &self.game {
            Game::Letters {
                id,
                pile,
                picked,
                attempts,
            } => {
                v.prompt = format!("{}. Нажимайте буквы по порядку.", WORDS[*id].1);
                v.cols = pile.len();
                for (i, c) in pile.iter().enumerate() {
                    v.cells.push(Cell::new(
                        c,
                        if picked.contains(&i) { Muted } else { Plain },
                    ))
                }
                v.score = format!("Попыток {attempts}");
                let mut s = glyphs(pile, picked);
                s.push_str(&"_".repeat(pile.len() - picked.len()));
                v.status = format!("{s}  {}", self.note);
                v.buttons = labels(&["Назад", "Сброс"]);
            }
            Game::Mask { id, known, misses } => {
                let (word, hint) = WORDS[*id];
                v.prompt = format!("{hint}. Откройте слово до шестой ошибки.");
                v.cols = 7;
                for c in ABC.chars() {
                    let tone = if !known.contains(&c) {
                        Plain
                    } else if word.contains(c) {
                        Good
                    } else {
                        Bad
                    };
                    v.cells.push(Cell::new(c, tone))
                }
                v.score = format!("Ошибок {misses}/6");
                if !self.finished {
                    v.status = word
                        .chars()
                        .map(|c| if known.contains(&c) { c } else { '_' })
                        .map(|c| c.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            }
            Game::Saying {
                answer,
                tiles,
                selected,
                moves,
            } => {
                v.prompt = "Соберите пословицу слева направо. Нажмите два слова для обмена.".into();
                v.cols = 2;
                let mut ok = 0;
                for (i, &word) in tiles.iter().enumerate() {
                    if word == answer[i] {
                        ok += 1
                    }
                    v.cells.push(Cell::new(
                        word,
                        if *selected == Some(i) {
                            Accent
                        } else if word == answer[i] {
                            Good
                        } else {
                            Plain
                        },
                    ));
                }
                v.score = format!("Ходов {moves}");
                if !self.finished {
                    v.status = format!("На месте {ok} из {}", tiles.len())
                }
            }
            Game::Spy { pairs, odd, misses } => {
                v.prompt =
                    "Нажмите отличающуюся букву. Пять полей, три ошибки на всю партию.".into();
                v.cols = 6;
                if let Some(&id) = pairs.last() {
                    let (base, other) = TWINS[id];
                    for i in 0..36 {
                        v.cells.push(Cell::new(
                            if i == *odd { other } else { base },
                            if i == *odd && self.finished {
                                Good
                            } else {
                                Plain
                            },
                        ))
                    }
                }
                v.score = format!("Найдено {}/5", 5 - pairs.len());
                v.status = format!("Ошибок {misses}/3  {}", self.note)
            }
            Game::Signs {
                word,
                sign,
                read,
                done,
                points,
            } => {
                v.prompt =
                    "Десять раундов. Выбирайте направление кнопкой или стрелкой на клавиатуре."
                        .into();
                v.cols = 2;
                v.cells.push(Cell::new(DIRECTIONS[*word], Blue));
                v.cells.push(Cell::new(SIGNS[*sign], Blue));
                v.score = format!("Верно {points}/{done}");
                if !self.finished {
                    v.status = format!(
                        "{}   {}",
                        if *read {
                            "Читайте СЛОВО"
                        } else {
                            "Смотрите на СТРЕЛКУ"
                        },
                        self.note
                    )
                }
                v.buttons = labels(&SIGNS)
            }
            Game::Number {
                goal,
                lo,
                hi,
                tried,
            } => {
                v.prompt =
                    "Угадайте число от 1 до 81 за семь ходов. Нажимайте числа на поле.".into();
                v.cols = 9;
                for n in 1..=81 {
                    let tone = if self.finished && n == *goal {
                        Good
                    } else if tried.contains(&n) {
                        Bad
                    } else if n < *lo || n > *hi {
                        Muted
                    } else {
                        Plain
                    };
                    v.cells.push(Cell::new(n, tone))
                }
                v.score = format!("Ходов {}/7", tried.len());
                if !self.finished {
                    v.status = format!("{}   Остались числа от {lo} до {hi}", self.note)
                }
            }
            Game::Sum {
                terms,
                ticks,
                answer,
                tries,
            } => {
                v.prompt =
                    "Сложите пять чисел со знаками. После показа наберите сумму и нажмите «Ответ»."
                        .into();
                v.score = format!("Попыток {tries}/3");
                if *ticks < STEP * terms.len() {
                    let n = *ticks / STEP;
                    v.ticking = true;
                    v.cols = 1;
                    v.cells.push(Cell::new(
                        format!("{:+}", terms[n]),
                        if terms[n] < 0 { Bad } else { Blue },
                    ));
                    v.status = format!("Число {} из 5", n + 1)
                } else {
                    v.cols = 5;
                    v.cells = (0..10).map(|i| Cell::new(i, Plain)).collect();
                    if !self.finished {
                        v.status = format!(
                            "Сумма = {}  {}",
                            if answer.is_empty() { "?" } else { answer },
                            self.note
                        )
                    }
                    v.buttons = labels(&["Стереть", "Ответ", "Повтор"]);
                }
            }
            Game::Echo {
                path,
                ticks,
                cursor,
                misses,
            } => {
                v.prompt =
                    "Запомните вспышки. После показа повторите их по порядку. Цель — шесть.".into();
                v.cols = 3;
                v.ticking = *ticks < READY + FLASH * path.len();
                let elapsed = ticks.saturating_sub(READY);
                for i in 0..9 {
                    let lit = *ticks >= READY
                        && v.ticking
                        && elapsed % FLASH < FLASH - 2
                        && path[elapsed / FLASH] == i;
                    let recent = !v.ticking && *cursor > 0 && path[*cursor - 1] == i;
                    v.cells.push(Cell::new(
                        if lit {
                            "●".to_owned()
                        } else {
                            (i + 1).to_string()
                        },
                        if lit {
                            Accent
                        } else if recent {
                            Good
                        } else {
                            Plain
                        },
                    ))
                }
                v.score = format!("Ошибок {misses}/3");
                if !self.finished {
                    v.status = if *ticks < READY {
                        format!("Приготовьтесь! {}", self.note)
                    } else if v.ticking {
                        format!(
                            "Смотрите. Вспышка {} из {}",
                            elapsed / FLASH + 1,
                            path.len()
                        )
                    } else {
                        format!("Ваш ход. Нажато {cursor} из {}", path.len())
                    }
                }
            }
            Game::Square {
                tiles,
                selected,
                moves,
            } => {
                v.prompt =
                    "Меняйте числа местами. Сумма в каждой строке, столбце и диагонали — 15."
                        .into();
                v.cols = 3;
                for (i, n) in tiles.iter().enumerate() {
                    let ok = LINES
                        .iter()
                        .filter(|l| l.contains(&i))
                        .all(|l| full(tiles, l));
                    v.cells.push(Cell::new(
                        n,
                        if *selected == Some(i) {
                            Accent
                        } else if ok {
                            Good
                        } else {
                            Plain
                        },
                    ))
                }
                v.score = format!("Ходов {moves}");
                if !self.finished {
                    let sums = |lines: &[[usize; 3]]| {
                        lines
                            .iter()
                            .map(|l| l.iter().map(|&i| tiles[i]).sum::<u8>().to_string())
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    v.status = format!(
                        "Строки {} / Столбцы {} / Диагонали {}",
                        sums(&LINES[..3]),
                        sums(&LINES[3..6]),
                        sums(&LINES[6..])
                    );
                }
            }
            Game::Stress { ids, points } => {
                v.prompt = "Нажмите ударную гласную. В партии шесть слов.".into();
                v.score = format!("Верно {points}/{}", 6 - ids.len());
                if let Some(&id) = ids.last() {
                    let word = ACCENTS[id].to_lowercase();
                    v.cols = word.chars().count();
                    for c in word.chars() {
                        v.cells.push(Cell::new(
                            c,
                            if "аеёиоуыэюя".contains(c) {
                                Blue
                            } else {
                                Muted
                            },
                        ))
                    }
                    if self.note.is_empty() {
                        v.status = "Гласные выделены.".into()
                    }
                }
            }
            Game::Operators {
                nums,
                goal,
                ops,
                attempts,
            } => {
                v.prompt = format!(
                    "Получите {goal}. Вставляйте знаки по порядку. Считаем строго слева направо."
                );
                v.cols = 7;
                for (i, n) in nums.iter().enumerate() {
                    if i > 0 {
                        v.cells
                            .push(Cell::new(ops.get(i - 1).map_or("?", |&op| OPS[op]), Accent))
                    }
                    v.cells.push(Cell::new(n, Plain))
                }
                v.score = format!("Попыток {attempts}");
                v.status = format!("Сейчас {} / Цель {goal}  {}", calc(nums, ops), self.note);
                v.buttons = labels(&["+", "−", "×", "Назад", "Сброс"])
            }
            Game::Search {
                board,
                ids,
                from,
                tries,
            } => {
                v.prompt="Нажмите первую и последнюю буквы слова по прямой. Можно по диагонали и задом наперёд.".into();
                v.cols = SIDE;
                for (i, c) in board.iter().enumerate() {
                    v.cells
                        .push(Cell::new(c, if *from == Some(i) { Accent } else { Plain }))
                }
                v.score = format!("Найдено {}/3", 3 - ids.len());
                if let Some(&id) = ids.last() {
                    v.status = format!("Ищите {}   {}", HIDDEN[id], self.note)
                } else {
                    v.status = format!("Все три слова найдены за {tries} ходов.")
                }
            }
        }
        if self.finished {
            v.buttons.clear();
            v.ticking = false
        }
        v
    }
}
fn labels(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::{Button as Press, Cell as Tap, Tick};

    fn check_frame(v: &View) {
        assert!(v.prompt.chars().count() <= 95, "{}", v.prompt);
        assert!(v.buttons.len() <= 5);
        assert!(v.cols <= 9 && v.cells.len() <= 9 * v.cols);
        assert!(v.cells.iter().all(|cell| !cell.text.is_empty()));
        if v.finished {
            assert!(!v.ticking && v.buttons.is_empty())
        }
    }

    /// Проверяем воспроизводимость и устойчивость к запоздавшему событию
    /// другого поля. Крайний индекс не должен приводить к переполнению.
    #[test]
    fn catalog_and_bounds() {
        for (index, (name, caption)) in LIST.iter().enumerate() {
            assert!(
                name.chars().count() <= 20 && caption.chars().count() <= 35,
                "{name}"
            );
            let mut s = Set::new(index, 91);
            let before = format!("{:?}", s.view());
            assert_eq!(before, format!("{:?}", Set::new(index, 91).view()));
            for action in [Tap(usize::MAX), Press(usize::MAX)] {
                s.act(action);
                assert_eq!(before, format!("{:?}", s.view()), "{name}");
            }
            check_frame(&s.view());
        }
        for word in ACCENTS {
            assert_eq!(word.chars().filter(|c| c.is_uppercase()).count(), 1);
            assert!(word.chars().any(|c| "АЕЁИОУЫЭЮЯ".contains(c)))
        }
    }

    /// Симулируем обычные нажатия. Помощник знает ответ, но не может
    /// менять состояние напрямую. Это ловит ошибки в индексации и выдаче
    /// результата, в том числе при повторяющихся словах и буквах.
    fn play(s: &mut Set) {
        for _ in 0..40 {
            let frame = s.view();
            check_frame(&frame);
            if frame.finished {
                let snapshot = format!("{frame:?}");
                for action in [Tap(0), Press(0), Tick, Action::Left] {
                    s.act(action)
                }
                assert_eq!(format!("{:?}", s.view()), snapshot);
                return;
            }
            let actions = match &s.game {
                Game::Letters {
                    id, pile, picked, ..
                } => {
                    let c = WORDS[*id].0.chars().nth(picked.len()).unwrap();
                    vec![Tap((0..pile.len())
                        .find(|i| pile[*i] == c && !picked.contains(i))
                        .unwrap())]
                }
                Game::Mask { id, known, .. } => {
                    let target = WORDS[*id].0.chars().find(|c| !known.contains(c)).unwrap();
                    vec![Tap(ABC.chars().position(|c| c == target).unwrap())]
                }
                Game::Saying { answer, tiles, .. } => {
                    let i = (0..tiles.len()).find(|&i| answer[i] != tiles[i]).unwrap();
                    let j = (i + 1..tiles.len())
                        .find(|&j| tiles[j] == answer[i])
                        .unwrap();
                    vec![Tap(i), Tap(j)]
                }
                Game::Spy { odd, .. } => vec![Tap(*odd)],
                Game::Signs {
                    read, word, sign, ..
                } => {
                    vec![
                        [Action::Left, Action::Up, Action::Right, Action::Down]
                            [if *read { *word } else { *sign }],
                    ]
                }
                Game::Number { lo, hi, .. } => vec![Tap((lo + hi) / 2 - 1)],
                Game::Sum { terms, .. } => {
                    let n = terms.iter().sum::<i32>() as usize;
                    assert!((10..=99).contains(&n));
                    let mut a = vec![Tick; STEP * 5];
                    a.extend([Tap(n / 10), Tap(n % 10), Action::Space]);
                    a
                }
                Game::Echo { path, .. } => {
                    let mut a = vec![Tick; READY + FLASH * path.len()];
                    a.extend(path.iter().copied().map(Tap));
                    a
                }
                Game::Square { tiles, .. } => {
                    let expected = [8, 1, 6, 3, 5, 7, 4, 9, 2];
                    let i = (0..9).find(|&i| tiles[i] != expected[i]).unwrap();
                    let j = (i + 1..9).find(|&j| tiles[j] == expected[i]).unwrap();
                    vec![Tap(i), Tap(j)]
                }
                Game::Stress { ids, .. } => {
                    let word = ACCENTS[*ids.last().unwrap()];
                    vec![Tap(word.chars().position(char::is_uppercase).unwrap())]
                }
                Game::Operators { nums, goal, .. } => {
                    let signs = (0..27)
                        .map(|k| [k % 3, k / 3 % 3, k / 9])
                        .find(|ops| calc(nums, ops) == *goal)
                        .unwrap();
                    signs.into_iter().map(Press).collect()
                }
                Game::Search { ids, board, .. } => {
                    let word = HIDDEN[*ids.last().unwrap()];
                    let (i, j) = (0..board.len())
                        .flat_map(|i| (0..board.len()).map(move |j| (i, j)))
                        .find(|&(i, j)| found(board, i, j, word))
                        .unwrap();
                    vec![Tap(i), Tap(j)]
                }
            };
            for a in actions {
                s.act(a)
            }
        }
        panic!("Партия не завершилась");
    }

    #[test]
    fn all_games_can_be_completed() {
        for seed in 0..40 {
            for i in 0..LIST.len() {
                let mut s = Set::new(i, seed);
                play(&mut s);
                match &s.game {
                    Game::Number { goal, tried, .. } => assert_eq!(tried.last(), Some(goal)),
                    Game::Spy { pairs, .. } => assert!(pairs.is_empty()),
                    Game::Signs { points, .. } => assert_eq!(*points, 10),
                    Game::Echo { cursor, .. } => assert_eq!(*cursor, 6),
                    Game::Stress { points, .. } => assert_eq!(*points, 6),
                    Game::Mask { misses, .. } => assert_eq!(*misses, 0),
                    Game::Sum { tries, .. } => assert_eq!(*tries, 1),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn timers_and_retries() {
        let mut s = Set::new(7, 17);
        for round in 0..3 {
            assert!(s.view().ticking);
            assert!(s.view().cells.iter().all(|cell| cell.tone != Tone::Accent));
            for _ in 0..READY {
                s.act(Tick)
            }
            let target = s
                .view()
                .cells
                .iter()
                .position(|cell| cell.tone == Tone::Accent)
                .unwrap();
            s.act(Tap(target));
            for _ in 0..2 * FLASH {
                s.act(Tick)
            }
            assert!(!s.view().ticking);
            s.act(Tap((target + 1) % 9));
            assert_eq!(s.view().finished, round == 2);
        }
        let mut s = Set::new(6, 29);
        for _ in 0..5 * STEP {
            s.act(Tick)
        }
        let frame = s.view();
        assert!(!frame.ticking);
        s.act(Tap(5));
        s.act(Press(0));
        assert_eq!(frame.status, s.view().status);
        s.act(Press(2));
        assert!(s.view().ticking);
        play(&mut s);
    }

    #[test]
    fn undo_and_limits() {
        let mut s = Set::new(0, 39);
        s.act(Tap(0));
        s.act(Tap(0));
        s.act(Press(0));
        assert_eq!(s.view().status, Set::new(0, 39).view().status);
        play(&mut s);
        let mut s = Set::new(10, 94);
        s.act(Press(2));
        s.act(Press(3));
        play(&mut s);
        let mut s = Set::new(1, 8);
        let Game::Mask { id, .. } = s.game else {
            unreachable!()
        };
        for (i, c) in ABC
            .chars()
            .enumerate()
            .filter(|(_, c)| !WORDS[id].0.contains(*c))
            .take(6)
        {
            assert!(!s.finished, "{c}");
            s.act(Tap(i));
            s.act(Tap(i));
        }
        assert!(s.finished);
    }
}
