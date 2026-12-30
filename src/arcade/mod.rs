//! Аркада отделена от распознавания. Здесь нет GPUI, файлов, микрофона
//! или сетевых клиентов. Пользователь сам решает, вызвать ли выигранный эффект.
mod action;
pub mod core;
mod logic;
mod luck;
mod mind;
pub mod prizes;
use self::core::{Action, Rng, View};

pub const COUNT: usize = 42;
const GROUPS: [(&str, std::ops::Range<usize>); 4] = [
    ("Удача", 0..6),
    ("Логика", 6..18),
    ("Реакция", 18..30),
    ("Слова и счёт", 30..42),
];
const GROUPS_EN: [(&str, std::ops::Range<usize>); 4] = [
    ("Luck", 0..6),
    ("Logic", 6..18),
    ("Reflexes", 18..30),
    ("Words & Math", 30..42),
];
pub fn groups() -> &'static [(&'static str, std::ops::Range<usize>)] {
    if crate::i18n::english() {
        &GROUPS_EN
    } else {
        &GROUPS
    }
}

pub fn title(i: usize) -> (&'static str, &'static str) {
    match i {
        0..=5 => luck::list()[i],
        6..=17 => logic::list()[i - 6],
        18..=29 => action::list()[i - 18],
        30..=41 => mind::list()[i - 30],
        _ => ("", ""),
    }
}
enum Game {
    Luck(luck::Set),
    Logic(logic::Set),
    Action(action::Set),
    Mind(mind::Set),
}
impl Game {
    fn view(&self) -> View {
        match self {
            Self::Luck(g) => g.view(),
            Self::Logic(g) => g.view(),
            Self::Action(g) => g.view(),
            Self::Mind(g) => g.view(),
        }
    }
    fn act(&mut self, a: Action) {
        match self {
            Self::Luck(g) => g.act(a),
            Self::Logic(g) => g.act(a),
            Self::Action(g) => g.act(a),
            Self::Mind(g) => g.act(a),
        }
    }
}
/// Храним только активную партию и список открытых инструментов текущего сеанса.
pub struct Arcade {
    rng: Rng,
    game: Option<Game>,
    pub index: Option<usize>,
    pub group: usize,
    pub paused: bool,
    pub tools: [bool; 8],
    pub frame: View,
}
impl Default for Arcade {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Self {
            rng: Rng(seed),
            game: None,
            index: None,
            group: 0,
            paused: false,
            tools: [false; 8],
            frame: View::default(),
        }
    }
}
impl Arcade {
    /// Смена языка обновляет надписи даже на паузе, не делая хода.
    pub fn refresh_language(&mut self) {
        if let Some(game) = &self.game {
            self.frame = game.view();
        }
    }
    pub fn home(&mut self, group: usize) {
        self.index = None;
        self.game = None;
        self.group = group.min(GROUPS.len());
        self.paused = false;
        self.frame = View::default();
    }
    pub fn random(&mut self) {
        let mut i = self.rng.roll(COUNT);
        if Some(i) == self.index {
            i = (i + 1 + self.rng.roll(COUNT - 1)) % COUNT
        }
        self.start(i)
    }
    pub fn start(&mut self, i: usize) {
        if i >= COUNT {
            return;
        }
        self.rng.roll(1);
        let seed = self.rng.0;
        self.group = GROUPS.iter().position(|(_, r)| r.contains(&i)).unwrap();
        self.index = Some(i);
        self.paused = false;
        let game = match i {
            0..=5 => Game::Luck(luck::Set::new(i, seed)),
            6..=17 => Game::Logic(logic::Set::new(i - 6, seed)),
            18..=29 => Game::Action(action::Set::new(i - 18, seed)),
            _ => Game::Mind(mind::Set::new(i - 30, seed)),
        };
        self.frame = game.view();
        self.game = Some(game);
    }
    pub fn prize(&self) -> Option<usize> {
        if let Some(Game::Luck(g)) = &self.game {
            g.prize()
        } else {
            None
        }
    }
    pub fn ticking(&self) -> bool {
        !self.paused && self.frame.ticking && !self.frame.finished
    }
    pub fn act(&mut self, a: Action) {
        if self.paused || self.frame.finished {
            return;
        }
        if let Action::Button(i) = a
            && i >= self.frame.buttons.len()
        {
            return;
        }
        if let Action::Cell(i) = a
            && i >= self.frame.cells.len()
        {
            return;
        }
        if a == Action::Tick && !self.ticking() {
            return;
        }
        if let Some(game) = &mut self.game {
            game.act(a);
            self.frame = game.view();
            if let Some(prize) = self.prize() {
                self.tools[prize] = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_42_unique_playable_entries() {
        let mut names = std::collections::BTreeSet::new();
        let mut a = Arcade::default();
        for i in 0..COUNT {
            assert!(names.insert(title(i).0));
            a.start(i);
            assert!(!a.frame.prompt.is_empty(), "{i}");
            assert!(GROUPS[a.group].1.contains(&i));
            for action in [
                Action::Cell(0),
                Action::Space,
                Action::Tick,
                Action::Up,
                Action::Right,
                Action::Button(0),
            ] {
                a.act(action);
                assert!(a.frame.cells.is_empty() || a.frame.cols > 0);
            }
            a.home(a.group);
            assert!(!a.ticking());
        }
    }
    #[test]
    fn prize_unlocks_only_after_spin() {
        let mut a = Arcade::default();
        a.start(0);
        a.act(Action::Space);
        a.paused = true;
        for _ in 0..25 {
            a.act(Action::Tick)
        }
        assert_eq!(a.prize(), None);
        a.paused = false;
        for _ in 0..25 {
            a.act(Action::Tick)
        }
        let i = a.prize().unwrap();
        a.home(0);
        assert!(a.tools[i] && !a.ticking());
    }
}
