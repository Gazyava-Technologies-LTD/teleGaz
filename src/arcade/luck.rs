//! Шесть игр с разными правилами и одним воспроизводимым источником
//! случайности. Время в автомате и на рыбалке идёт только по сигналу Tick.
//! Инструмент выбирается по номеру. Обращаться к расшифровкам игра не может.
use super::core::*;
use crate::i18n::{tr, tr_format};

const LIST: [(&str, &str); 6] = [
    ("Газовый автомат", "Крутите барабаны за инструмент"),
    ("Шахтёр", "Добывайте золото в шести штольнях"),
    ("Грозовой кубик", "Донесите 28 искр за четыре рейса"),
    ("Поплавок", "Поймайте три рыбы на пять наживок"),
    ("Почтовый дирижабль", "Погрузите ровно 15 кг за три ящика"),
    ("Дракон и щит", "Отражайте огонь и копите молнии"),
];
const LIST_EN: [(&str, &str); 6] = [
    ("Gas Slots", "Spin the reels to win a tool"),
    ("Gold Miner", "Dig for gold in six tunnels"),
    ("Thunder Dice", "Deliver 28 sparks in four trips"),
    ("Fishing Float", "Catch three fish with five baits"),
    ("Mail Airship", "Load exactly 15 kg in three crates"),
    ("Dragon and Shield", "Block fire and charge lightning"),
];
pub fn list() -> &'static [(&'static str, &'static str)] {
    if crate::i18n::english() {
        &LIST_EN
    } else {
        &LIST
    }
}

const STOPS: [usize; 3] = [8, 14, 20];
struct Machine {
    reels: [usize; 3],
    remaining: usize,
    spins: usize,
}
impl Machine {
    fn step(&mut self, rng: &mut Rng) {
        let frame = 21 - self.remaining;
        for (i, &stop) in STOPS.iter().enumerate() {
            // Финальный бросок независим для каждого барабана. Даже при
            // одинаковом темпе соседние столбцы прокручиваются по-разному.
            if frame == stop {
                self.reels[i] = rng.roll(8);
            } else if frame < stop {
                self.reels[i] = (self.reels[i] + 1 + rng.roll(3)) % 8;
            }
        }
        self.remaining -= 1;
        if self.remaining == 0 {
            self.spins = self.spins.saturating_add(1);
        }
    }
}

/// В каждой штольне две надёжные жилы и две осыпающиеся. Один из двух
/// рискованных проходов даёт четыре самородка. Второй ведёт к обвалу.
/// Двух проверок достаточно для победы, если разумно выбирать жилы.
struct Mine {
    seams: [[usize; 4]; 6],
    choices: Vec<usize>,
    scans: usize,
    checked: bool,
    helmet: bool,
    gold: usize,
}

struct Dice {
    bank: usize,
    load: usize,
    round: usize,
    last: usize,
}
enum Float {
    Ready,
    Waiting(usize),
    Bite(usize),
}
struct Fish {
    stage: Float,
    caught: usize,
    tries: usize,
}

/// Три случайно выбранных веса дают ровно 15 кг. Даже когда есть
/// несколько решений, засчитываем любую подходящую комбинацию.
struct Cargo {
    weights: [usize; 8],
    loaded: Vec<usize>,
    trip: usize,
}
impl Cargo {
    fn new(rng: &mut Rng, trip: usize) -> Self {
        let a = 1 + rng.roll(4);
        let b = 5 + rng.roll(3);
        let mut weights = std::array::from_fn(|_| rng.roll(9) + 1);
        weights[..3].copy_from_slice(&[a, b, 15 - a - b]);
        rng.shuffle(&mut weights);
        Self {
            weights,
            loaded: vec![],
            trip,
        }
    }
    fn weight(&self) -> usize {
        self.loaded.iter().map(|&i| self.weights[i]).sum()
    }
}

struct Dragon {
    life: usize,
    foe: usize,
    mana: usize,
    blow: usize,
}

enum Game {
    Machine(Machine),
    Mine(Mine),
    Dice(Dice),
    Fish(Fish),
    Cargo(Cargo),
    Dragon(Dragon),
}
pub struct Set {
    game: Game,
    rng: Rng,
    note: Note,
    finished: bool,
}

impl Set {
    pub fn new(index: usize, seed: u64) -> Self {
        let mut rng = Rng(seed);
        let game = match index {
            0 => Game::Machine(Machine {
                reels: [0, 3, 6],
                remaining: 0,
                spins: 0,
            }),
            1 => {
                let mut seams = [[1, 2, 4, 0]; 6];
                for row in &mut seams {
                    rng.shuffle(row);
                }
                Game::Mine(Mine {
                    seams,
                    choices: Vec::new(),
                    scans: 2,
                    checked: false,
                    helmet: true,
                    gold: 0,
                })
            }
            2 => Game::Dice(Dice {
                bank: 0,
                load: 0,
                round: 1,
                last: 0,
            }),
            3 => Game::Fish(Fish {
                stage: Float::Ready,
                caught: 0,
                tries: 0,
            }),
            4 => Game::Cargo(Cargo::new(&mut rng, 1)),
            _ => Game::Dragon(Dragon {
                life: 10,
                foe: 28,
                mana: 0,
                blow: [1, 3, 6][rng.roll(3)],
            }),
        };
        Self {
            game,
            rng,
            note: Note::default(),
            finished: false,
        }
    }

    /// Приз определяет центральное число правого барабана.
    /// При новом запуске прошлый инструмент сразу становится недоступен.
    pub fn prize(&self) -> Option<usize> {
        match &self.game {
            Game::Machine(m) if m.spins > 0 && m.remaining == 0 => Some(m.reels[2]),
            _ => None,
        }
    }

    pub fn act(&mut self, a: Action) {
        use Action::*;
        if self.finished {
            return;
        }
        match &mut self.game {
            Game::Machine(m) => match a {
                Button(0) | Space | Cell(0..9) if m.remaining == 0 => m.remaining = 20,
                Tick if m.remaining > 0 => m.step(&mut self.rng),
                _ => {}
            },
            Game::Mine(m) => {
                let row = m.choices.len();
                match a {
                    Button(0) | Space if m.scans > 0 && !m.checked => {
                        m.checked = true;
                        m.scans -= 1;
                    }
                    Cell(i) if i / 4 == row => {
                        let gold = m.seams[row][i % 4];
                        m.choices.push(i);
                        m.checked = false;
                        if gold == 0 {
                            if !m.helmet {
                                self.finished = true;
                                self.note = Note::new(
                                    "Обвал! Каска уже израсходована.",
                                    "Cave-in! You already used your helmet.",
                                );
                                return;
                            }
                            m.helmet = false;
                        }
                        m.gold += gold;
                        if m.gold >= 14 {
                            self.finished = true;
                            self.note = Note::new(
                                "Победа! Золота хватит на новый подъёмник.",
                                "You win! Enough gold for a new lift.",
                            );
                        } else if row == 5 {
                            self.finished = true;
                            self.note = Note::new(
                                "Шахта пройдена. Для победы не хватило золота.",
                                "Mine cleared. Not enough gold to win.",
                            );
                        }
                    }
                    _ => {}
                }
            }
            Game::Dice(d) => {
                match a {
                    Button(0) | Space | Cell(0) => {
                        d.last = 1 + self.rng.roll(6);
                        if d.last > 1 {
                            d.load += d.last;
                            if d.bank + d.load < 28 {
                                return;
                            }
                            d.bank += d.load;
                            self.finished = true;
                            self.note = Note::new(
                                "Победа! Грозой зажгли весь город.",
                                "You win! The storm lit up the whole city.",
                            );
                        } else {
                            self.note = Note::new(
                                "Единица! Искры этого рейса погасли.",
                                "Rolled a one! You lost this trip’s sparks.",
                            );
                        }
                    }
                    Button(1) if d.load > 0 => {
                        d.bank += d.load;
                        self.note = note!(
                            "Доставлено искр: {}. Начните новый рейс.",
                            "Sparks delivered: {}. Start a new trip.",
                            d.load
                        );
                    }
                    _ => return,
                }
                d.load = 0;
                if !self.finished {
                    if d.round == 4 {
                        self.finished = true;
                        self.note = Note::new(
                            "Рейсы закончились. Городу не хватило искр.",
                            "No trips left. The city still needs sparks.",
                        );
                    } else {
                        d.round += 1;
                    }
                }
            }
            Game::Fish(f) => {
                let pull = matches!(a, Button(0) | Space | Cell(0..5));
                match (&mut f.stage, a) {
                    (Float::Ready, _) if pull => {
                        f.stage = Float::Waiting(12 + self.rng.roll(23));
                        self.note.clear();
                        return;
                    }
                    (Float::Waiting(1), Tick) => {
                        f.stage = Float::Bite(10 - self.rng.roll(4));
                        return;
                    }
                    (Float::Bite(1), Tick) => {
                        self.note = Note::new(
                            "Уплыла! Рыба успела съесть наживку.",
                            "It got away with the bait!",
                        )
                    }
                    (Float::Waiting(n) | Float::Bite(n), Tick) => {
                        *n -= 1;
                        return;
                    }
                    (Float::Waiting(_), _) if pull => {
                        self.note = Note::new(
                            "Слишком рано! Рыба испугалась.",
                            "Too soon! You scared the fish away.",
                        )
                    }
                    (Float::Bite(_), _) if pull => {
                        f.caught += 1;
                        self.note = [
                            Note::new("Пойман карась!", "You caught a carp!"),
                            Note::new("Щука в ведре!", "A pike in the bucket!"),
                            Note::new("Вот это окунь!", "What a perch!"),
                        ][self.rng.roll(3)]
                        .clone();
                    }
                    _ => return,
                }
                f.tries += 1;
                f.stage = Float::Ready;
                if f.caught == 3 {
                    self.note = Note::new(
                        "Победа! Три рыбы к ужину.",
                        "You win! Three fish for dinner.",
                    );
                    self.finished = true;
                } else if f.tries == 5 {
                    self.note = Note::new(
                        "Наживка кончилась. Сегодня на ужин каша.",
                        "Out of bait. It’s porridge for dinner.",
                    );
                    self.finished = true;
                }
            }
            Game::Cargo(c) => {
                let Cell(i @ 0..8) = a else { return };
                if let Some(pos) = c.loaded.iter().position(|&k| k == i) {
                    c.loaded.remove(pos);
                } else if c.loaded.len() < 3 {
                    c.loaded.push(i);
                }
                if c.loaded.len() == 3 && c.weight() == 15 {
                    if c.trip == 3 {
                        self.finished = true;
                        self.note = Note::new(
                            "Победа! Все три дирижабля в воздухе.",
                            "You win! All three airships are airborne.",
                        );
                    } else {
                        *c = Cargo::new(&mut self.rng, c.trip + 1);
                    }
                }
            }
            Game::Dragon(d) => {
                // Удар щитом блокирует весь урон и даёт заряд. Сам щит
                // урона не наносит. При любой атаке дракон отвечает, если жив.
                let damage = match a {
                    Button(0) | Space => 4,
                    Button(1) => {
                        d.mana = (d.mana + 1).min(2);
                        0
                    }
                    Button(2) if d.mana == 2 => {
                        d.mana = 0;
                        10
                    }
                    _ => return,
                };
                d.foe = d.foe.saturating_sub(damage);
                if d.foe == 0 {
                    self.finished = true;
                    self.note = Note::new(
                        "Победа! Дракон уступил вам мост.",
                        "You win! The dragon yielded the bridge.",
                    );
                    return;
                }
                if damage > 0 {
                    d.life = d.life.saturating_sub(d.blow);
                }
                if d.life == 0 {
                    self.finished = true;
                    self.note = Note::new(
                        "Дракон удержал мост. Прикрывайтесь щитом от огня.",
                        "The dragon kept the bridge. Block fire with your shield.",
                    );
                } else {
                    // После сильного выдоха противник один ход отдыхает.
                    d.blow = if d.blow == 6 {
                        0
                    } else {
                        [1, 3, 6][self.rng.roll(3)]
                    };
                }
            }
        }
    }

    pub fn view(&self) -> View {
        use Tone::*;
        let mut v = View {
            finished: self.finished,
            ..View::default()
        };
        let mut button = |name: &str| v.buttons.push(name.into());
        let (cols, prompt) = match &self.game {
            Game::Machine(m) => {
                v.ticking = m.remaining > 0;
                for row in 0..3 {
                    for (i, &n) in m.reels.iter().enumerate() {
                        let stopped = 20 - m.remaining >= STOPS[i];
                        let tone = if row != 1 {
                            Muted
                        } else if !stopped {
                            Blue
                        } else if i == 2 && self.prize().is_some() {
                            Good
                        } else {
                            Accent
                        };
                        v.cells.push(Cell::new((n + row + 7) % 8 + 1, tone));
                    }
                }
                v.score = tr_format!("Вращений: {}", "Spins: {}", m.spins);
                v.status = if v.ticking {
                    tr("Барабаны вращаются…", "Reels spinning…").into()
                } else if let Some(i) = self.prize() {
                    tr_format!(
                        "Выпал инструмент №{}. Можно крутить ещё.",
                        "You won tool #{}. Spin again if you like.",
                        i + 1
                    )
                } else {
                    tr(
                        "Нажмите кнопку или пробел, чтобы начать.",
                        "Click the button or press Space to start.",
                    )
                    .into()
                };
                if !v.ticking {
                    button(if m.spins == 0 {
                        tr("Крутить", "Spin")
                    } else {
                        tr("Ещё раз", "Spin again")
                    });
                }
                (
                    3,
                    tr(
                        "Три барабана выбирают инструмент для текста. Номер приза в середине правого столбца.",
                        "Three reels pick a text tool. The prize number is in the middle of the right column.",
                    ),
                )
            }
            Game::Mine(m) => {
                let depth = m.choices.len();
                for i in 0..24 {
                    let amount = m.seams[i / 4][i % 4];
                    let selected = m.choices.contains(&i);
                    let active = i / 4 == depth;
                    v.cells.push(if selected || active && m.checked {
                        if amount == 0 {
                            Cell::new("×", Bad)
                        } else {
                            Cell::new(amount, if selected { Good } else { Blue })
                        }
                    } else if !active {
                        Cell::new("", Muted)
                    } else if amount == 4 || amount == 0 {
                        Cell::new("?", Accent)
                    } else {
                        Cell::new(amount, Blue)
                    });
                }
                v.score = tr_format!(
                    "Золото {}/14 / Сканов {}",
                    "Gold {}/14 / Scans {}",
                    m.gold,
                    m.scans
                );
                v.status = if m.helmet {
                    tr(
                        "Каска спасёт от одного обвала. Сканер покажет всю строку.",
                        "Your helmet stops one cave-in. The scanner reveals an entire row.",
                    )
                } else {
                    tr(
                        "Каска разбита. Следующий обвал завершит игру!",
                        "Helmet broken. The next cave-in ends the game!",
                    )
                }
                .into();
                if m.scans > 0 && !m.checked {
                    button(tr("Сканер", "Scan"));
                }
                (
                    4,
                    tr(
                        "Добудьте 14 самородков. Один ход на строку. Под «?» скрыты 4 самородка или обвал.",
                        "Collect 14 nuggets. Pick once per row. Each ? hides 4 nuggets or a cave-in.",
                    ),
                )
            }
            Game::Dice(d) => {
                v.score = tr_format!(
                    "Доставлено {}/28 / Рейс {}/4",
                    "Delivered {}/28 / Trip {}/4",
                    d.bank,
                    d.round
                );
                v.cells.push(if d.last == 0 {
                    Cell::new("?", Plain)
                } else {
                    Cell::new(d.last, if d.last == 1 { Bad } else { Accent })
                });
                v.status = if d.load != 0 {
                    tr_format!(
                        "На борту {} искр. До цели ещё {}.",
                        "Sparks on board: {}. Still needed: {}.",
                        d.load,
                        28 - d.bank - d.load
                    )
                } else if self.note.is_empty() {
                    tr(
                        "Бросьте кубик. Довезите 28 искр за четыре рейса.",
                        "Roll the die. Deliver 28 sparks in four trips.",
                    )
                    .into()
                } else {
                    self.note.to_string()
                };
                button(tr("Бросить", "Roll"));
                if d.load > 0 {
                    button(tr("Доставить", "Deliver"));
                }
                (
                    1,
                    tr(
                        "Соберите 28 искр. Единица сжигает груз рейса. Доставка сохраняет искры и завершает рейс.",
                        "Collect 28 sparks. A one burns this trip’s cargo. Deliver to save sparks and end the trip.",
                    ),
                )
            }
            Game::Fish(f) => {
                let waiting = matches!(f.stage, Float::Waiting(_));
                let bite = matches!(f.stage, Float::Bite(_));
                v.ticking = waiting || bite;
                for i in 0..5 {
                    v.cells.push(if i == 2 && bite {
                        Cell::new("!", Good)
                    } else if i == 2 && waiting {
                        Cell::new("●", Accent)
                    } else if let Float::Waiting(n) = f.stage
                        && (n / 3 + i) % 3 == 0
                    {
                        Cell::new("≈", Blue)
                    } else {
                        Cell::new("~", Muted)
                    });
                }
                v.score = tr_format!(
                    "Рыба {}/3 / Наживка {}",
                    "Fish {}/3 / Bait {}",
                    f.caught,
                    5 - f.tries
                );
                v.status = if bite {
                    tr("Клюёт! Подсекайте!", "A bite! Reel it in!").into()
                } else if waiting {
                    tr("Тише… Ждите поклёвки.", "Quiet… Wait for a bite.").into()
                } else if self.note.is_empty() {
                    tr("Можно забрасывать.", "Ready to cast.").into()
                } else {
                    self.note.to_string()
                };
                button(if v.ticking {
                    tr("Подсечь", "Reel in")
                } else {
                    tr("Забросить", "Cast")
                });
                (
                    5,
                    tr(
                        "Поймайте три рыбы. Забросьте леску и нажмите пробел или кнопку, когда появится «!».",
                        "Catch three fish. Cast your line and press Space or click the button when “!” appears.",
                    ),
                )
            }
            Game::Cargo(c) => {
                for (i, w) in c.weights.iter().enumerate() {
                    v.cells.push(Cell::new(
                        w,
                        if c.loaded.contains(&i) { Good } else { Plain },
                    ));
                }
                v.score = tr_format!(
                    "Рейс {}/3 / Вес {}/15 кг",
                    "Trip {}/3 / Load {}/15 kg",
                    c.trip,
                    c.weight()
                );
                v.status = if c.loaded.len() < 3 {
                    tr(
                        "Берите ящики по одному. Повторный щелчок снимает груз.",
                        "Choose one crate at a time. Click again to unload it.",
                    )
                } else if c.weight() < 15 {
                    tr(
                        "Слишком легко! Замените один из ящиков.",
                        "Too light! Swap a crate.",
                    )
                } else {
                    tr(
                        "Перегруз! Снимите ящик и возьмите другой.",
                        "Overloaded! Remove a crate and choose another.",
                    )
                }
                .into();
                (
                    4,
                    tr(
                        "Отправьте три дирижабля. Для взлёта каждому нужны ровно три ящика общим весом 15 кг.",
                        "Launch three airships. Each needs exactly three crates weighing a total of 15 kg.",
                    ),
                )
            }
            Game::Dragon(d) => {
                v.score = tr_format!(
                    "Вы {} / Дракон {} / Заряд {}/2",
                    "You {} / Dragon {} / Charge {}/2",
                    d.life,
                    d.foe,
                    d.mana
                );
                v.status = match d.blow {
                    0 => tr(
                        "Дракон отдыхает. Ответного удара не будет.",
                        "The dragon rests. No counterattack.",
                    ),
                    1 => tr(
                        "Следует взмах крыла. Урон 1.",
                        "Wing strike next. 1 damage.",
                    ),
                    3 => tr(
                        "Следует удар хвостом. Урон 3.",
                        "Tail strike next. 3 damage.",
                    ),
                    _ => tr(
                        "Дракон выдыхает пламя! Урон 6. Затем он отдохнёт.",
                        "The dragon breathes fire! 6 damage. It rests next.",
                    ),
                }
                .into();
                for i in 0..2 {
                    v.cells.push(if i < d.mana {
                        Cell::new("●", Blue)
                    } else {
                        Cell::new("○", Muted)
                    });
                }
                button(tr("Меч −4", "Sword −4"));
                button(tr("Щит +1", "Shield +1"));
                if d.mana == 2 {
                    button(tr("Молния −10", "Bolt −10"));
                }
                (
                    2,
                    tr(
                        "Победите дракона. Щит блокирует его удар и даёт заряд. Два заряда открывают молнию.",
                        "Defeat the dragon. Your shield blocks attacks and adds a charge. Two charges unlock lightning.",
                    ),
                )
            }
        };
        v.cols = cols;
        v.prompt = prompt.into();
        if self.finished {
            v.status = self.note.to_string();
            v.buttons.clear();
            v.ticking = false;
        }
        v
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use Action::{Button as Press, Cell as Tap, Space, Tick};

    #[test]
    fn catalog_and_bounds() {
        for (i, (name, subtitle)) in LIST.iter().enumerate() {
            assert!(name.chars().count() <= 20 && subtitle.chars().count() <= 35);
            let mut s = Set::new(i, 0);
            for a in [
                Tap(usize::MAX),
                Press(usize::MAX),
                Tick,
                Action::Up,
                Action::Down,
                Action::Left,
                Action::Right,
            ] {
                s.act(a);
            }
            let v = s.view();
            assert!(v.prompt.chars().count() <= 95 && !v.status.is_empty());
            assert!(v.cols <= 9 && v.cells.len() <= 9 * v.cols && v.buttons.len() <= 5);
            assert!(s.prize().is_none() && !v.finished && !v.ticking);
        }
    }

    #[test]
    fn machine_stops_in_order_and_restarts() {
        let mut s = Set::new(0, 53);
        let mut seen = [false; 8];
        for _ in 0..96 {
            s.act(Press(0));
            for frame in 1..=20 {
                assert!(s.prize().is_none() && s.view().ticking);
                let before = s.view();
                s.act(Space); // повторное нажатие при вращении не перезапускает таймер
                s.act(Tick);
                for (i, &stop) in STOPS.iter().enumerate() {
                    if frame > stop {
                        assert_eq!(s.view().cells[3 + i].text, before.cells[3 + i].text);
                    }
                }
            }
            let p = s.prize().unwrap();
            seen[p] = true;
            let v = s.view();
            assert_eq!(v.cells[5].text, (p + 1).to_string());
            assert_eq!(v.cells[5].tone, Tone::Good);
            assert!(!v.ticking && !v.finished);
        }
        assert!(seen.iter().all(|&b| b));
    }

    #[test]
    fn mine_winnable_by_visible_information() {
        for seed in 0..40 {
            let mut s = Set::new(1, seed);
            for row in 0..6 {
                if row < 2 {
                    s.act(Press(0));
                }
                let v = s.view();
                let target = if row < 2 { "4" } else { "2" };
                let p = (4 * row..4 * row + 4)
                    .find(|&i| v.cells[i].text == target)
                    .unwrap();
                s.act(Tap(p));
                if s.finished {
                    break;
                }
            }
            assert!(s.view().status.starts_with("Победа"));
        }
    }

    #[test]
    fn dice_race_has_both_outcomes() {
        let mut wins = 0;
        for seed in 0..100 {
            let mut s = Set::new(2, seed);
            for _ in 0..64 {
                let Game::Dice(d) = &s.game else {
                    unreachable!()
                };
                s.act(Press(usize::from(d.load >= 10 && d.round < 4)));
                if s.finished {
                    break;
                }
            }
            assert!(s.finished);
            wins += usize::from(s.view().status.starts_with("Победа"));
        }
        assert!(wins > 0 && wins < 100);
    }

    #[test]
    fn bites_and_missed_casts() {
        let mut s = Set::new(3, 77);
        for _ in 0..3 {
            s.act(Space);
            for _ in 0..40 {
                if s.view().cells[2].text == "!" {
                    break;
                }
                s.act(Tick);
            }
            s.act(Space);
        }
        assert!(s.finished && !s.view().ticking && s.view().status.starts_with("Победа"));
        let mut s = Set::new(3, 55);
        for _ in 0..5 {
            s.act(Space);
            for _ in 0..50 {
                s.act(Tick);
            }
        }
        assert!(s.finished && !s.view().ticking && !s.view().status.starts_with("Победа"));
    }

    #[test]
    fn every_cargo_has_a_solution() {
        for seed in 0..30 {
            let mut s = Set::new(4, seed);
            for _ in 0..3 {
                let Game::Cargo(c) = &s.game else {
                    unreachable!()
                };
                let w = c.weights;
                'search: for i in 0..6 {
                    for j in i + 1..7 {
                        for k in j + 1..8 {
                            if w[i] + w[j] + w[k] == 15 {
                                for p in [i, j, k] {
                                    s.act(Tap(p));
                                }
                                break 'search;
                            }
                        }
                    }
                }
            }
            assert!(s.finished);
        }
    }

    #[test]
    fn dragon_shield_and_lightning() {
        for seed in 0..25 {
            let mut s = Set::new(5, seed);
            for _ in 0..80 {
                let Game::Dragon(d) = &s.game else {
                    unreachable!()
                };
                let command = if d.foe <= 4 {
                    0
                } else if d.mana == 2 && (d.blow <= 1 || d.foe <= 10) {
                    2
                } else if d.blow == 0 {
                    0
                } else {
                    1
                };
                s.act(Press(command));
                if s.finished {
                    break;
                }
            }
            assert!(s.view().status.starts_with("Победа"));
        }
    }
}
