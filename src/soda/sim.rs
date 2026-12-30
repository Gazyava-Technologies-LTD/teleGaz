//! Все величины симуляции независимы от размеров окна. Порция хранится
//! в миллилитрах, положение в радиусах стакана, время в секундах.
use super::stock::{Shape, item};
use std::f32::consts::TAU;

pub const MAX_ML: f32 = 360.;
pub const HEIGHT: f32 = 2.64;
pub const BOTTOM: f32 = 0.13;
pub const TOP: f32 = 2.46;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Dose {
    pub id: usize,
    pub ml: u16,
}
impl Dose {
    pub fn new(id: usize, half: bool) -> Self {
        Self {
            id,
            ml: match (id / 42, half) {
                (0, false) => 100,
                (0, true) => 50,
                (1, false) => 20,
                (1, true) => 10,
                _ => 0,
            },
        }
    }
    pub fn valid(self) -> bool {
        // После пролива сохраняется фактический остаток каждой порции.
        match self.id {
            0..=41 => (1..=100).contains(&self.ml),
            42..=83 => (1..=20).contains(&self.ml),
            84..=125 => self.ml == 0,
            _ => false,
        }
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Body {
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
    pub angle: f32,
    spin: f32,
    pub r: f32,
    pub buoyancy: f32,
    pub tint: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Wave {
    height: f32,
    speed: f32,
}
impl Wave {
    // Собственная частота стоячей волны и вязкое затухание. Малым шагом
    // интегрируем сначала скорость, затем высоту, иначе амплитуда нарастает.
    fn advance(&mut self, dt: f32, frequency: f32, damping: f32) {
        self.speed -= dt * (frequency * frequency * self.height + damping * self.speed);
        self.height = (self.height + dt * self.speed).clamp(-0.2, 0.2);
    }
}

#[derive(Clone, Debug)]
pub struct Glass {
    pub contents: Vec<Dose>,
    pub bodies: Vec<Body>,
    pub double: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub time: f32,
    pub volume: f32,
    pub level: f32,
    pub swirl: f32,
    pub blend: f32,
    pub serving: f32,
    pub guest: usize,
    pub guest_view: f32,
    pub serve_ml: f32,
    pub manual: bool,
    pub pouring: bool,
    pub missed: f32,
    pub pour_at: (f32, f32),
    pub jet: f32,
    pub look: f32,
    finish: bool,
    pub tilt: f32,
    pub shake: f32,
    pub stick: Option<(f32, f32)>,
    pub spill: f32,
    pub spill_side: f32,
    pub puddle: f32,
    pub puddle_color: u32,
    pub puddle_yaw: f32,
    slope: f32,
    aim: f32,
    velocity: f32,
    residue: f32,
    last_motion: f32,
    motion: (f32, f32),
    pub spout: Option<usize>,
    waves: [Wave; 3],
    poured: usize,
    pub seed: u32,
    pub flare: f32,
}
impl Default for Glass {
    fn default() -> Self {
        Self {
            contents: vec![],
            bodies: vec![],
            double: true,
            yaw: 0.14,
            pitch: 0.34,
            time: 0.,
            volume: 0.,
            level: BOTTOM,
            swirl: 0.,
            blend: 0.,
            serving: 0.,
            guest: 0,
            guest_view: -0.98,
            serve_ml: 0.,
            manual: false,
            pouring: false,
            missed: 0.,
            pour_at: (0.12, 0.),
            jet: 0.,
            look: 0.,
            finish: false,
            tilt: 0.,
            shake: 0.,
            stick: None,
            spill: 0.,
            spill_side: 1.,
            puddle: 0.,
            puddle_color: 0,
            puddle_yaw: 0.,
            slope: 0.,
            aim: 0.,
            velocity: 0.,
            residue: 0.,
            last_motion: -1.,
            motion: (0., 0.),
            spout: None,
            waves: Default::default(),
            poured: 0,
            seed: 421319,
            flare: 0.,
        }
    }
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Refusal {
    Full,
    Crowded,
    Serving,
    Empty,
}
pub fn total(recipe: &[Dose]) -> u16 {
    recipe.iter().map(|d| d.ml).sum()
}
pub fn rng(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    ((*seed >> 8) as f32) / 16_777_216.
}
pub fn order(seed: &mut u32) -> [Dose; 4] {
    let a = (rng(seed) * 42.) as usize;
    let b = (a + 1 + (rng(seed) * 41.) as usize) % 42;
    [
        Dose::new(a, false),
        Dose::new(b, false),
        Dose::new(42 + (rng(seed) * 42.) as usize, false),
        Dose::new(84 + (rng(seed) * 42.) as usize, false),
    ]
}
pub fn amount(recipe: &[Dose], id: usize) -> u16 {
    recipe
        .iter()
        .filter(|d| d.id == id)
        .map(|d| d.ml.max(1))
        .sum()
}
/// Один балл за каждый точно отмеренный компонент, один за чистый рецепт.
/// Нельзя получить максимум, просто добавив все ингредиенты.
pub fn score(recipe: &[Dose], ticket: &[Dose; 4]) -> usize {
    let n = ticket
        .iter()
        .filter(|d| amount(recipe, d.id) == d.ml.max(1))
        .count();
    let extra = recipe.iter().any(|d| !ticket.iter().any(|v| v.id == d.id));
    if n == 4 && !extra {
        5
    } else if extra {
        n.saturating_sub(1)
    } else {
        n
    }
}

/// Радиус внутренней стенки. Объём усечённого конуса пропорционален
/// разности кубов радиусов. У дна та же доза сильнее поднимает уровень.
pub fn radius(y: f32) -> f32 {
    0.69 + 0.096 * y
}
fn level(ml: f32) -> f32 {
    let base = radius(BOTTOM).powi(3);
    let extent = radius(TOP).powi(3) - base;
    ((base + extent * (ml / MAX_ML).clamp(0., 1.09)).cbrt() - 0.69) / 0.096
}

impl Glass {
    pub fn clear(&mut self) {
        self.release();
        self.manual = false;
        self.finish = false;
        self.jet = 0.;
        self.puddle = 0.;
        self.puddle_color = 0;
        self.spill_side = 1.;
        self.tilt = 0.;
        self.shake = 0.;
        self.slope = 0.;
        self.spill = 0.;
        self.velocity = 0.;
        self.residue = 0.;
        self.contents.clear();
        self.bodies.clear();
        self.volume = 0.;
        self.level = BOTTOM;
        self.poured = 0;
        self.spout = None;
        self.swirl = 0.;
        self.blend = 0.;
        self.serving = 0.;
        self.waves = Default::default()
    }
    pub fn add(&mut self, d: Dose) -> Result<(), Refusal> {
        if self.serving > 0. {
            return Err(Refusal::Serving);
        }
        if !d.valid() || self.contents.len() >= 44 || total(&self.contents) + d.ml > 2000 {
            return Err(Refusal::Full);
        }
        if d.ml == 0 && self.contents.iter().filter(|d| d.ml == 0).count() >= 8 {
            return Err(Refusal::Crowded);
        }
        self.contents.push(d);
        if d.ml > 0 {
            self.blend *= 0.62;
        }
        Ok(())
    }
    pub fn undo(&mut self) {
        if self.serving > 0. {
            return;
        }
        if let Some(last) = self.contents.pop() {
            if self.poured > self.contents.len() && last.ml == 0 {
                let n = pieces(item(last.id).shape).0;
                self.bodies.truncate(self.bodies.len().saturating_sub(n));
            }
            self.volume = self.volume.min(total(&self.contents) as f32);
            self.spout = None;
            self.poured = self.poured.min(self.contents.len());
            self.waves[0].speed -= 0.5;
        }
    }
    pub fn stir(&mut self) {
        self.swirl = 5.6;
        self.waves[0].speed += 1.;
        self.waves[1].speed -= 1.1;
    }
    /// Круговое движение передаёт жидкости момент, рывок возбуждает волну.
    /// Перемещение за границу стакана берёт его за край и меняет наклон.
    pub fn drag(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        if self.serving > 0. {
            return;
        }
        let scale = x.hypot(y).max(1.);
        let (u, v) = (x / scale, y / scale);
        self.aim = x.signum() * ((x.abs() - 0.78) * 1.62).clamp(0., 1.2);
        self.stick = (self.aim.abs() < 0.08).then_some((u * 0.78, v * 0.78));
        let dt = (self.time - self.last_motion).clamp(0.001, 0.12);
        let (vx, vy) = self.motion;
        let (ax, ay) = (dx.clamp(-1., 1.), dy.clamp(-1., 1.));
        if self.stick.is_some() {
            self.swirl = (self.swirl + (u * ay - v * ax) * 3.3).clamp(-6.5, 6.5);
        }
        let reversal = (-(vx * ax + vy * ay) / vx.hypot(vy).max(0.0001)).max(0.);
        let impulse = (ax.hypot(ay) - dt * 4.).max(0.);
        self.shake = (self.shake + reversal * 1.6 + impulse * 0.47).min(1.);
        self.motion = (ax, ay);
        self.last_motion = self.time;
        let (s, c) = self.yaw.sin_cos();
        self.waves[0].speed = (self.waves[0].speed - 2.7 * (ax * c + ay * s)).clamp(-3.2, 3.2);
        self.waves[1].speed = (self.waves[1].speed - 2.7 * (ay * c - ax * s)).clamp(-3.2, 3.2);
        self.waves[2].speed = (self.waves[2].speed - reversal * 2.).max(-3.);
    }
    pub fn release(&mut self) {
        if !self.finish {
            self.pouring = false;
        }
        self.stick = None;
        self.aim = 0.;
        self.motion = (0., 0.);
        self.last_motion = -1.;
    }
    pub fn rotate(&mut self, dx: f32, dy: f32) {
        if self.serving > 0. {
            if self.manual {
                self.look = (self.look + dx * 0.004).clamp(-0.49, 0.49);
            } else {
                self.guest_view = (self.guest_view + dx * 0.009).clamp(-1.64, 1.64);
            }
            return;
        }
        self.yaw += dx * 0.012;
        self.pitch = (self.pitch + dy * 0.005).clamp(0.13, 0.87);
        self.waves[0].speed = (self.waves[0].speed + dx * 0.023).clamp(-2., 2.);
        self.waves[1].speed = (self.waves[1].speed + dy * 0.017).clamp(-1.7, 1.7);
    }
    pub fn ready(&self) -> bool {
        self.poured == self.contents.len() && self.serving <= 0.
    }
    pub fn serve(&mut self) -> Result<(), Refusal> {
        if !self.ready() {
            return Err(Refusal::Serving);
        }
        if self.volume < 0.5 {
            return Err(Refusal::Empty);
        }
        self.release();
        self.missed = 0.;
        self.manual = false;
        self.finish = false;
        self.pouring = false;
        self.serve_ml = self.volume;
        self.guest ^= 1;
        self.serving = 1.;
        self.flare = 1.;
        self.waves[0].speed += 1.2;
        Ok(())
    }
    /// Ручная подача не привязана к таймеру обычного ролика. Пока кнопка
    /// отпущена, гость ждёт. В зачёт попадает только объём внутри губ.
    pub fn serve_manual(&mut self) -> Result<(), Refusal> {
        self.serve()?;
        self.manual = true;
        self.look = 0.;
        self.pour_at = (0.12, 0.);
        self.serving = 0.76;
        Ok(())
    }
    pub fn aim_at(&mut self, x: f32, y: f32, down: bool) {
        if !self.manual || self.finish || self.volume <= 0. {
            return;
        }
        self.pour_at = (x.clamp(-0.73, 0.84), y.clamp(-0.73, 0.79));
        self.pouring = down;
    }
    pub fn hits_mouth(&self) -> bool {
        let (x, y) = self.pour_at;
        let width = 0.325 * self.look.cos();
        ((x - 0.12) / width).powi(2) + (y / 0.242).powi(2) <= 1.
    }
    pub fn finish_manual(&mut self) {
        if self.manual {
            self.finish = true;
            self.pour_at = (0.12, 0.);
            self.pouring = true;
        }
    }
    fn serve_step(&mut self, dt: f32) {
        if self.manual {
            if self.volume > 0. {
                if self.pouring {
                    let rate = if self.finish {
                        245.
                    } else {
                        self.serve_ml.min(88.)
                    };
                    let sent = (dt * rate).min(self.volume);
                    if !self.hits_mouth() {
                        self.missed += sent;
                    }
                    self.volume = (self.volume - sent).max(0.);
                    self.serving = 0.275 + 0.485 * self.volume / self.serve_ml;
                }
                if self.volume <= 0. {
                    self.pouring = false;
                }
            } else {
                self.serving -= dt / 3.3;
            }
            self.jet = (self.jet + if self.pouring { dt * 8. } else { -dt * 7. }).clamp(0., 1.);
        } else {
            self.serving -= dt / 4.6;
            let t = ((self.serving - 0.26) / 0.56).clamp(0., 1.);
            self.volume = self.serve_ml * t * t * (3. - 2. * t);
        }
        if self.serving <= 0. {
            self.clear();
            self.pouring = false;
        }
    }
    fn drop_garnish(&mut self, id: usize) {
        let v = item(id);
        let (n, r, buoyancy) = pieces(v.shape);
        for i in 0..n {
            let theta = (rng(&mut self.seed) + i as f32 / n as f32) * TAU;
            let dist = 0.16 + rng(&mut self.seed) * 0.36;
            let tint = if v.shape == Shape::Rainbow {
                [0xff4791, 0x6aeecc, 0xffcf28, 0x875dff][i % 4]
            } else {
                v.color
            };
            let size = r * (0.9 + 0.18 * rng(&mut self.seed));
            self.bodies.push(Body {
                id,
                x: theta.cos() * dist,
                y: 3.18 + i as f32 * 0.11,
                z: theta.sin() * dist,
                vy: -1.6,
                vx: theta.cos() * 0.32,
                vz: theta.sin() * 0.32,
                angle: theta,
                spin: theta.sin() * 3.,
                r: size,
                buoyancy,
                tint,
            });
        }
    }
    /// Волна — функция двух горизонтальных координат, одна для оптики
    /// и плавучести. Средний уровень остаётся привязан к объёму налитого.
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        let r2 = x * x + z * z;
        let mut tilt = self.waves[0].height * x + self.waves[1].height * z;
        if self.slope != 0. {
            tilt += self.slope * (x * self.yaw.cos() - z * self.yaw.sin());
        }
        let bowl = self.waves[2].height * (1. - 2.4 * r2);
        let vortex = self.swirl * self.swirl * 0.006 * (r2 - 0.39);
        (self.level + tilt + bowl + vortex).clamp(BOTTOM, HEIGHT - 0.016)
    }
    pub fn animate(&mut self, seconds: f32) {
        let dt = seconds.clamp(0., 0.12);
        let steps = (dt * 120.).ceil().max(1.) as usize;
        for _ in 0..steps {
            self.step(dt / steps as f32)
        }
    }
    // Списываем целые миллилитры. В покое переливается верхний слой,
    // после перемешивания каждая порция имеет шанс пропорционально объёму.
    // Дозы в очереди остаются нетронутыми, даже если струя ещё течёт.
    fn drain(&mut self, ml: u16) {
        for _ in 0..ml {
            let count = self.volume.floor() as u16;
            if count == 0 {
                break;
            }
            let mut k = if rng(&mut self.seed) < self.blend {
                (rng(&mut self.seed) * count as f32) as u16
            } else {
                count - 1
            };
            let Some(i) = self.contents.iter().position(|d| {
                if k < d.ml {
                    true
                } else {
                    k -= d.ml;
                    false
                }
            }) else {
                break;
            };
            let ink = item(self.contents[i].id).color;
            let mut mix = 0;
            for shift in [0, 8, 16] {
                let old = ((self.puddle_color >> shift) & 255u32) as f32;
                let new = ((ink >> shift) & 255u32) as f32;
                let weight = 1. / (1. + self.puddle.min(24.));
                mix |= ((old + (new - old) * weight).round() as u32) << shift;
            }
            self.puddle_color = mix;
            self.puddle += 1.;
            self.puddle_yaw = self.yaw;
            self.volume -= 1.;
            self.contents[i].ml -= 1;
            if self.contents[i].ml == 0 {
                self.contents.remove(i);
                if i < self.poured {
                    self.poured -= 1;
                }
            }
        }
    }

    fn overflow(&mut self, dt: f32) {
        // Пружина возвращает стакан в исходное положение, волна живёт дольше.
        self.velocity += dt * ((self.aim - self.tilt) * 228. - self.velocity * 25.);
        self.tilt = (self.tilt + dt * self.velocity).clamp(-1.2, 1.2);
        if self.aim == 0. && self.tilt.abs() < 0.0004 && self.velocity.abs() < 0.006 {
            self.tilt = 0.;
            self.velocity = 0.;
        }
        self.slope = self.tilt.tan();
        self.shake = (self.shake - dt * 1.65).max(0.);
        self.spill = (self.spill - dt * 2.35).max(0.);
        if self.volume < 1. {
            return;
        }
        let (s, c) = self.yaw.sin_cos();
        let wave = c * self.waves[0].height - s * self.waves[1].height;
        let edge = (self.slope + wave * (self.shake * 3. + self.tilt.abs() * 2.).min(1.)).abs()
            * radius(HEIGHT);
        let rise = (edge + 0.41 * self.shake + 0.003 * self.swirl.powi(2) - 0.115).max(0.);
        // При сильном наклоне свободная поверхность пересекает дно.
        // Остаток в клине у нижней стенки убывает до нуля при 69 градусах.
        let depth = (1. - rise / (HEIGHT - BOTTOM)).clamp(0., 1.);
        let hold = MAX_ML * depth.powf(1.16) * ((1.2 - self.tilt.abs()) * 4.).clamp(0., 1.);
        let excess = (self.volume - hold).max(0.);
        if excess > 0. {
            let flow = (45. + 3.4 * excess + 230. * self.shake + 150. * self.tilt.abs()).min(670.);
            let amount = excess.min(flow * dt);
            self.residue += amount;
            let mandatory = (self.volume - MAX_ML).max(0.).ceil() as u16;
            let lost = (self.residue.floor() as u16).max(mandatory);
            if lost > 0 {
                // Небольшие волны при доливе не должны переносить всю лужу
                // с одного края стакана на другой за один кадр.
                if self.tilt.abs() > 0.08 {
                    self.spill_side = self.tilt.signum();
                }
                self.spill = self.spill.max((flow / 245.).clamp(0.35, 1.));
                self.drain(lost);
                self.residue = (self.residue - lost as f32).max(0.);
            }
        } else {
            self.residue = 0.;
        }
    }
    fn step(&mut self, dt: f32) {
        self.time += dt;
        self.flare = (self.flare - dt * 0.76).max(0.);
        self.spout = None;
        if self.serving > 0. {
            self.serve_step(dt);
            return;
        } else if let Some(d) = self.contents.get(self.poured).copied() {
            if d.ml == 0 {
                self.drop_garnish(d.id);
                self.poured += 1;
            } else {
                let target = total(&self.contents[..=self.poured]) as f32;
                let rate = if d.id < 42 { 122. } else { 46. };
                self.spout = Some(d.id);
                self.volume = (self.volume + dt * rate).min(target);
                self.waves[2].speed -= dt * 5.2;
                self.waves[1].speed += dt * 6. * (self.time * 10.).sin();
                self.waves[0].speed += dt * 6. * (self.time * 8.).cos();
                if self.volume >= target {
                    self.poured += 1;
                    self.waves[2].speed += 1.1
                }
            }
        }
        if self.serving <= 0. {
            self.overflow(dt);
        }
        // Вытеснение небольшими твёрдыми частицами. Доля погружения
        // меняется непрерывно, так что уровень не скачет в момент удара.
        let displaced: f32 = self
            .bodies
            .iter()
            .map(|b| {
                let f = ((self.level - b.y + b.r) / (b.r * 2.)).clamp(0., 1.);
                295. * b.r.powi(3) * f
            })
            .sum();
        self.level = level(self.volume + displaced.min(24.) * (self.volume / 20.).min(1.));
        self.swirl *= (-1.42 * dt).exp();
        self.blend += dt * (0.008 + self.swirl.abs() * 0.48 + self.shake * 1.5) * (1. - self.blend);
        self.waves[0].advance(dt, 8.2, 2.4);
        self.waves[1].advance(dt, 9.3, 2.6);
        self.waves[2].advance(dt, 13.4, 3.8);
        for i in 0..self.bodies.len() {
            let b = self.bodies[i];
            let h = self.surface(b.x, b.z);
            let submerged =
                ((h - b.y + b.r) / (2. * b.r)).clamp(0., 1.) * (self.volume / 12.).min(1.);
            let drag = 0.28 + submerged * 5.8;
            let spin = self.swirl * submerged;
            let p = &mut self.bodies[i];
            p.vy += dt * (19.5 * (submerged * p.buoyancy - 1.) - p.vy * drag);
            p.vx += dt * (-spin * p.z * 6. - p.vx * drag);
            p.vz += dt * (spin * p.x * 6. - p.vz * drag);
            p.angle += (p.spin + spin) * dt;
            p.spin *= (-dt * (0.3 + submerged * 2.)).exp();
            p.x += dt * p.vx;
            p.y += dt * p.vy;
            p.z += dt * p.vz;
            if b.y >= h + b.r && p.y < h + b.r && self.volume > 0. {
                let impulse = (b.vy * b.r * 0.48).clamp(-1., 0.);
                self.waves[0].speed += b.x * impulse;
                self.waves[1].speed += b.z * impulse;
                self.waves[2].speed += impulse;
            }
        }
        // Короткий импульс пары частиц и небольшое разделение центров.
        // Для ломтиков и льда используем ограничивающие сферы.
        for i in 0..self.bodies.len() {
            let (left, right) = self.bodies.split_at_mut(i + 1);
            let a = &mut left[i];
            for b in right {
                let (x, y, z) = (b.x - a.x, b.y - a.y, b.z - a.z);
                let d2 = x * x + y * y + z * z;
                let bound = (a.r + b.r) * 0.98;
                if d2 >= bound * bound || d2 < 1e-10 {
                    continue;
                }
                let d = d2.sqrt();
                let shift = 0.5 * (bound - d) / d;
                let impulse =
                    0.61 * ((b.vx - a.vx) * x + (b.vy - a.vy) * y + (b.vz - a.vz) * z).min(0.) / d2;
                a.x -= shift * x;
                a.y -= shift * y;
                a.z -= shift * z;
                b.x += shift * x;
                b.y += shift * y;
                b.z += shift * z;
                a.vx += impulse * x;
                a.vy += impulse * y;
                a.vz += impulse * z;
                b.vx -= impulse * x;
                b.vy -= impulse * y;
                b.vz -= impulse * z;
            }
            if a.y < BOTTOM + a.r {
                a.y = BOTTOM + a.r;
                a.vy = a.vy.abs() * 0.28;
                a.vx *= 0.94;
                a.vz *= 0.94;
                a.spin *= 0.9;
            }
            let wall = radius(a.y.min(HEIGHT)) - a.r;
            let dist = a.x.hypot(a.z);
            if dist > wall {
                a.x *= wall / dist;
                a.z *= wall / dist;
                let v = ((a.vx * a.x + a.vz * a.z) / (wall * wall)).max(0.) * 1.38;
                a.vx -= v * a.x;
                a.vz -= v * a.z;
            }
        }
    }
}

fn pieces(shape: Shape) -> (usize, f32, f32) {
    use Shape::*;
    match shape {
        Ice => (3, 0.223, 1.43),
        Shard => (7, 0.112, 1.7),
        Crystal => (2, 0.25, 1.5),
        Citrus | Kiwi => (1, 0.347, 2.5),
        Cherry | Berry => (3, 0.154, 1.78),
        Pearl => (9, 0.089, 0.72),
        Bean => (5, 0.092, 0.83),
        Leaf => (3, 0.196, 4.8),
        Star | Heart => (2, 0.216, 1.68),
        Puff => (4, 0.154, 3.1),
        Scoop => (1, 0.335, 3.1),
        Cube | Rainbow => (4, 0.146, 1.24),
        Soda | Syrup => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settle(g: &mut Glass) {
        for _ in 0..180 {
            g.animate(0.033)
        }
    }
    #[test]
    fn pour_undo_and_serve_conserve_volume() {
        let mut g = Glass::default();
        for id in [0, 1, 2, 42, 42, 42] {
            g.add(Dose::new(id, false)).unwrap()
        }
        assert_eq!(g.add(Dose { id: 126, ml: 0 }), Err(Refusal::Full));
        g.animate(0.1);
        assert_eq!(g.serve(), Err(Refusal::Serving));
        settle(&mut g);
        assert_eq!(g.volume, 360.);
        g.undo();
        assert_eq!(g.volume, 340.);
        g.serve().unwrap();
        settle(&mut g);
        assert_eq!(g.volume, 0.);
        assert!(g.contents.is_empty());
    }
    #[test]
    fn overfill_hits_floor_and_never_comes_back_on_undo() {
        let mut g = Glass::default();
        for id in [0, 1, 2, 3, 42] {
            g.add(Dose::new(id, false)).unwrap()
        }
        settle(&mut g);
        assert!(g.ready());
        assert_eq!((g.volume, g.puddle), (360., 60.));
        assert_eq!(total(&g.contents), 360);
        assert!(g.contents.iter().all(|d| d.valid()));
        let last = g.contents.last().unwrap().ml;
        g.undo();
        settle(&mut g);
        assert_eq!(g.volume, 360. - last as f32);
        assert_eq!(g.puddle, 60.);
        g.clear();
        assert_eq!(g.puddle, 0.);
    }
    #[test]
    fn motion_mixes_both_ways_and_tipping_empties_at_any_refresh_rate() {
        for hz in [30, 60, 144, 240] {
            let mut g = Glass::default();
            for id in [0, 1, 42] {
                g.add(Dose::new(id, false)).unwrap()
            }
            settle(&mut g);
            for sign in [1., -1.] {
                for i in 1..=hz {
                    let a = sign * TAU * (i as f32) / hz as f32;
                    let prev = a - sign * TAU / hz as f32;
                    g.drag(
                        0.6 * a.cos(),
                        0.6 * a.sin(),
                        0.6 * (a.cos() - prev.cos()),
                        0.6 * (a.sin() - prev.sin()),
                    );
                    g.animate(1. / hz as f32);
                }
                assert!(g.swirl * sign > 1.);
            }
            assert!(g.blend > 0.8);
            g.drag(0.4, 0., 0.8, 0.);
            g.drag(-0.4, 0., -0.8, 0.);
            assert!(g.shake > 0.6);
            g.drag(-1.61, 0., -0.9, 0.);
            for _ in 0..hz * 2 {
                g.animate(1. / hz as f32);
            }
            assert_eq!(g.volume, 0.);
            assert_eq!(g.puddle, 220.);
            assert!(g.contents.is_empty());
            g.release();
            settle(&mut g);
            assert_eq!(g.tilt, 0.);
            assert_eq!(g.serve(), Err(Refusal::Empty));
        }
    }
    #[test]
    fn ice_floats_pearls_sink_and_bodies_stay_inside() {
        let mut g = Glass::default();
        for id in [0, 1, 84, 107] {
            g.add(Dose::new(id, false)).unwrap()
        }
        g.stir();
        settle(&mut g);
        assert!(g.bodies[0].y > g.level - 0.2);
        assert!(g.bodies.last().unwrap().y < 0.4);
        for b in g.bodies {
            assert!(b.x.hypot(b.z) + b.r <= radius(b.y) + 0.001);
            assert!(b.y >= BOTTOM + b.r - 0.001)
        }
    }
    #[test]
    fn manual_pour_waits_and_counts_misses_only_while_pressed() {
        let mut g = Glass::default();
        g.add(Dose::new(0, false)).unwrap();
        settle(&mut g);
        g.serve_manual().unwrap();
        settle(&mut g);
        assert!(g.manual && !g.ready());
        assert_eq!(g.volume, 100.);
        g.aim_at(0.12, 0., true);
        g.animate(0.1);
        assert!(g.volume < 92. && g.missed == 0.);
        g.aim_at(-0.7, 0.7, true);
        g.animate(0.1);
        assert!((g.missed - 8.8).abs() < 0.01);
        let left = g.volume;
        g.release();
        settle(&mut g);
        assert_eq!(g.volume, left);
        g.finish_manual();
        settle(&mut g);
        assert!(g.ready() && !g.manual);
        assert!((g.missed - 8.8).abs() < 0.01 && g.serve_ml == 100.);
    }
    #[test]
    fn recipe_scoring_combines_half_measures() {
        let ticket = order(&mut 41);
        assert_eq!(score(&ticket, &ticket), 5);
        let mut mix = ticket.to_vec();
        let d = mix.remove(0);
        mix.extend([Dose::new(d.id, true); 2]);
        assert_eq!(score(&mix, &ticket), 5);
        mix.push(Dose::new(0, true));
        assert!(score(&mix, &ticket) < 5);
    }
}
