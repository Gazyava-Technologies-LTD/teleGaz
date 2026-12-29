//! Общий язык мини-игр. Игры не видят окон, микрофона, сети и диска.
//! GPUI рисует только готовый кадр. Каждая партия управляется событиями.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Cell(usize),
    Button(usize),
    Up,
    Down,
    Left,
    Right,
    Space,
    Tick,
}
/// Тематический акцент, удача, опасность, подсказка и фон.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Accent,
    Good,
    Bad,
    Blue,
    Muted,
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub text: String,
    pub tone: Tone,
}
impl Cell {
    pub fn new(text: impl ToString, tone: Tone) -> Self {
        Self {
            text: text.to_string(),
            tone,
        }
    }
}

/// Клетки — построчно, кнопки — слева направо. Нумерация с нуля.
/// Пустое поле допускается для викторин. Таймер включается только по запросу.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub prompt: String,
    pub status: String,
    pub score: String,
    pub cols: usize,
    pub cells: Vec<Cell>,
    pub buttons: Vec<String>,
    pub ticking: bool,
    pub finished: bool,
}

/// Быстрые воспроизводимые игровые броски. Состояние ограничено одной партией.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);
impl Rng {
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 32) as usize) % n.max(1)
    }
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.roll(i + 1);
            v.swap(i, j);
        }
    }
}
