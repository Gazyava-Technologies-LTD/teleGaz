//! Вечерний зал. Все размеры в метрах, Y вверх, нулевой азимут направлен к −Z.
//! Интерьер статичен. Один раз строим мебель, стены и город из многоугольников
//! и растрируем их с буфером глубины на шесть граней вокруг точки обзора.
//! Поворот камеры меняет направления лучей, геометрию повторно не обходим.
use super::render::{H, W};
use std::{
    cell::RefCell,
    f32::consts::{FRAC_PI_2, PI, TAU},
    ops::{Add, Mul, Sub},
    sync::OnceLock,
};

pub(super) const SIDE: usize = 800;
// Запас на границе проекции нужен для фильтра размытия в углах куба.
const HALF: f32 = SIDE as f32 * 0.5;
pub(super) const SCALE: f32 = HALF - 25.;
const EYE: V = V(0., 1.43, 0.);
pub(super) const FOCAL: f32 = 306.;
const HEIGHT: f32 = 4.8;

#[derive(Clone, Copy, Debug, Default)]
struct V(f32, f32, f32);
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        V(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        V(self.0 * b, self.1 * b, self.2 * b)
    }
}
const UP: V = V(0., 1., 0.);
const X: V = V(1., 0., 0.);
const Z: V = V(0., 0., 1.);
impl V {
    fn spin(self, c: f32, s: f32) -> V {
        V(self.0 * c + self.2 * s, self.1, self.2 * c - self.0 * s)
    }
    fn mix(self, b: V, t: f32) -> V {
        self + (b - self) * t
    }
    fn bgra(self) -> [u8; 4] {
        [self.2 as u8, self.1 as u8, self.0 as u8, 255]
    }
}
fn rgb(c: u32) -> V {
    V((c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32)
}
fn ring(angle: f32, r: f32) -> V {
    let (s, c) = angle.sin_cos();
    V(c * r, 0., s * r)
}
fn light(t: f32) -> f32 {
    1. / (1. + t * t)
}
// Одинаковый узор кирпичей, окон и сучков во всех проекциях и на всех кадрах.
fn noise(x: i32, y: i32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0xb5297a4d);
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    (v >> 8) as f32 / 16_777_216.
}
#[derive(Clone, Copy, Default)]
enum Finish {
    #[default]
    Plain,
    Wood,
    Marble,
    Brick,
    Floor,
    Ceiling,
    Brass,
    Lamp,
    Glass,
}
#[derive(Clone, Copy)]
struct Paint(V, Finish);
impl From<u32> for Paint {
    fn from(v: u32) -> Self {
        Self(rgb(v), Finish::Plain)
    }
}
fn wood(c: u32) -> Paint {
    Paint(rgb(c), Finish::Wood)
}
fn marble(c: u32) -> Paint {
    Paint(rgb(c), Finish::Marble)
}
fn gold() -> Paint {
    Paint(rgb(0xc58b46), Finish::Brass)
}
fn lamp(c: u32, power: f32) -> Paint {
    Paint(rgb(c) * power, Finish::Lamp)
}
#[derive(Clone, Copy)]
struct Quad {
    p: [V; 4],
    paint: Paint,
}
#[derive(Default)]
struct Room(Vec<Quad>);
impl Room {
    fn quad(&mut self, p: [V; 4], m: impl Into<Paint>) {
        self.0.push(Quad { p, paint: m.into() })
    }
    fn panel(&mut self, c: V, a: V, b: V, m: impl Into<Paint>) {
        self.quad([c - a - b, c + a - b, c + a + b, c - a + b], m)
    }
    fn place(&mut self, from: usize, base: V, angle: f32) {
        let (s, c) = angle.sin_cos();
        for q in &mut self.0[from..] {
            for p in &mut q.p {
                *p = base + p.spin(c, s)
            }
        }
    }
    fn block(&mut self, c: V, size: V, m: impl Into<Paint>) {
        let a = X * (size.0 * 0.5);
        let b = UP * (size.1 * 0.5);
        let d = Z * (size.2 * 0.5);
        let p = m.into();
        let shadow = |s| Paint(p.0 * s, p.1);
        self.panel(c + d, a, b, p);
        self.panel(c - d, a, b, shadow(0.86));
        self.panel(c + a, d, b, shadow(0.68));
        self.panel(c - a, d, b, shadow(0.84));
        self.panel(c + b, a, d, shadow(1.18));
        self.panel(c - b, a, d, shadow(0.54));
    }
    // Поверхность вращения с произвольным профилем. Плафоны, стёкла,
    // бутылки и круглые столешницы состоят из усечённых конусов.
    fn lathe(&mut self, origin: V, n: usize, profile: &[(f32, f32)], m: impl Into<Paint>) {
        let m = m.into();
        let point = |a: V, (h, r): (f32, f32)| origin + UP * h + a * r;
        for i in 0..n {
            let a = ring(TAU * (i as f32) / n as f32, 1.);
            let b = ring(TAU * (i as f32 + 1.) / n as f32, 1.);
            let v = (a + b) * 0.5;
            let t = match m.1 {
                Finish::Lamp => 1.,
                Finish::Glass => {
                    0.63 + 0.38 * v.2.abs()
                        + 1.27 * light((v.0 + 0.48) * 15.)
                        + 0.6 * light((v.0 - 0.77) * 18.)
                }
                Finish::Brass => 0.42 + 1.19 * light((v.0 + 0.42) * 6.) + 0.38 * v.2.abs(),
                _ => 0.8 - 0.25 * v.0 + 0.08 * v.2,
            };
            for pair in profile.windows(2) {
                let (h1, r1) = pair[0];
                let (h2, r2) = pair[1];
                let slope = (r1 - r2) / ((h1 - h2).abs() + (r1 - r2).abs()).max(0.0001);
                let gain = if matches!(m.1, Finish::Lamp) {
                    1.
                } else if (h1 - h2).abs() < 0.0001 {
                    1.08
                } else {
                    t * (1. + slope * 0.3)
                };
                self.quad(
                    [
                        point(a, pair[0]),
                        point(b, pair[0]),
                        point(b, pair[1]),
                        point(a, pair[1]),
                    ],
                    Paint(m.0 * gain, m.1),
                )
            }
        }
    }
    fn tube(&mut self, p: V, h: f32, r: f32, m: impl Into<Paint>) {
        self.lathe(p, 12, &[(0., r), (h, r), (h, 0.)], m)
    }
    fn bottle(&mut self, p: V, k: i32) {
        let h = 0.25 + noise(k, 5) * 0.16;
        let r = 0.036 + noise(k, 7) * 0.018;
        let c = [
            0x304c39, 0xa44b16, 0x18424e, 0x685728, 0x722826, 0x5c988e, 0x224836,
        ][(k as usize) % 7];
        self.lathe(
            p,
            8,
            &[(0., r), (h * 0.59, r), (h * 0.71, r * 0.41), (h, r * 0.41)],
            Paint(rgb(c), Finish::Glass),
        );
        let label = if k % 3 == 0 { 0x38222a } else { 0xd5b781 };
        self.lathe(p, 8, &[(h * 0.15, r + 0.002), (h * 0.42, r + 0.002)], label);
        self.lathe(
            p,
            8,
            &[(h * 0.9, r * 0.5), (h, r * 0.5)],
            if k % 4 == 0 { 0xb23b21 } else { 0xd6aa54 },
        );
    }
    fn pendant(&mut self, p: V, r: f32) {
        let bulb = lamp(0xffd48c, 1.56);
        self.tube(
            p + UP * (r * 0.86),
            HEIGHT - p.1 - r * 0.86,
            0.008,
            0x241d19,
        );
        self.tube(p + UP * (r * 0.78), r * 0.44, r * 0.136, gold());
        let profile = [
            (0., 1.),
            (0.12, 0.99),
            (0.37, 0.9),
            (0.6, 0.69),
            (0.8, 0.42),
            (0.87, 0.15),
        ];
        self.lathe(p, 36, &profile.map(|(y, d)| (y * r, d * r)), gold());
        self.lathe(
            p,
            36,
            &[(-0.02 * r, 0.), (-0.02 * r, r), (0.018 * r, r)],
            lamp(0xffab4c, 1.05),
        );
        self.lathe(
            p,
            20,
            &[
                (-0.31 * r, 0.),
                (-0.27 * r, r * 0.17),
                (-0.13 * r, r * 0.26),
                (0., r * 0.24),
            ],
            bulb,
        );
        self.lathe(p, 36, &[(0.045 * r, r), (0.085 * r, r)], 0x5d321d);
    }
    fn plant(&mut self, p: V, size: f32) {
        self.lathe(
            p,
            20,
            &[
                (0., size * 0.15),
                (size * 0.44, size * 0.23),
                (size * 0.44, 0.),
            ],
            0x293f3e,
        );
        self.lathe(
            p,
            20,
            &[(size * 0.4, size * 0.232), (size * 0.43, size * 0.232)],
            gold(),
        );
        for i in 0..36 {
            let a = i as f32 * 2.39996;
            let radius = 0.26 + noise(i, 12) * 0.44;
            let h = 1.28 + noise(i, 8) * 0.6 - radius * 0.9;
            let base = p + UP * (size * 0.36);
            let tip = base + (UP * h + ring(a, radius)) * size;
            let w = ring(a + FRAC_PI_2, 0.08 * size);
            let mid = (base + tip) * 0.5 + UP * (size * 0.31);
            let c = rgb(0x326544) * (0.48 + noise(i, 2) * 0.98);
            for sign in [-1., 1.] {
                let curve = |t: f32| {
                    let q = t * (1. - t) * 4.;
                    let p = base.mix(tip, t) + (mid - (base + tip) * 0.5) * q;
                    (p, p + (w * sign - UP * (0.042 * size)) * q)
                };
                for seg in 0..5 {
                    let (a, b) = curve(seg as f32 * 0.2);
                    let (d, e) = curve((seg + 1) as f32 * 0.2);
                    self.quad(
                        [a, b, e, d],
                        Paint(c * (0.65 + 0.26 * sign + 0.104 * seg as f32), Finish::Plain),
                    )
                }
            }
        }
    }
    fn chair(&mut self, base: V, a: f32, velvet: u32) {
        let start = self.0.len();
        for sign in [-1., 1.] {
            for d in [-1., 1.] {
                let foot = V(sign * 0.19, 0., d * 0.19);
                self.tube(foot, 0.44, 0.021, wood(0x392020));
                self.tube(foot, 0.062, 0.022, gold());
            }
        }
        self.block(V(0., 0.405, 0.), V(0.47, 0.09, 0.44), wood(0x512d1b));
        self.block(V(0., 0.478, 0.), V(0.49, 0.095, 0.45), velvet);
        // Спинка изгибается дугой. Полосы обивки отделены латунным кантом.
        for i in -4..=4 {
            let az = i as f32 * 0.173;
            let from = self.0.len();
            let top = 1.008 - az * az * 0.12;
            self.block(
                V(0., (top + 0.45) * 0.5, -0.356),
                V(0.061, top - 0.45, 0.062),
                velvet,
            );
            self.block(V(0., top, -0.356), V(0.066, 0.016, 0.065), gold());
            self.place(from, V(0., 0., 0.116), az);
        }
        self.place(start, base, a)
    }
    fn dining(&mut self, p: V, seed: i32) {
        let start = self.0.len();
        let stone = marble(0xb78a63);
        self.lathe(
            V::default(),
            24,
            &[(0.005, 0.34), (0.044, 0.32), (0.08, 0.07), (0.7, 0.07)],
            0x292022,
        );
        self.tube(UP * 0.09, 0.045, 0.076, gold());
        self.lathe(
            V::default(),
            40,
            &[(0.69, 0.558), (0.751, 0.558), (0.751, 0.)],
            stone,
        );
        self.lathe(V::default(), 40, &[(0.706, 0.559), (0.73, 0.559)], gold());
        self.tube(UP * 0.752, 0.096, 0.047, gold());
        self.tube(UP * 0.847, 0.125, 0.051, lamp(0xffaf45, 1.52));
        self.tube(UP * 0.972, 0.008, 0.052, gold());
        for i in 0..3 {
            let a = i as f32 * TAU / 3. + 0.41 * seed as f32;
            let point = |r| V(r * a.sin(), 0., r * a.cos());
            let b = point(0.36) + UP * 0.752;
            self.lathe(
                b,
                20,
                &[
                    (0., 0.),
                    (0., 0.076),
                    (0.015, 0.129),
                    (0.022, 0.12),
                    (0.01, 0.),
                ],
                0xefe1c9,
            );
            let v = point(0.208) + UP * 0.755 + V(a.cos() * 0.126, 0., -a.sin() * 0.126);
            self.lathe(
                v,
                10,
                &[
                    (0., 0.028),
                    (0.007, 0.006),
                    (0.083, 0.006),
                    (0.106, 0.041),
                    (0.168, 0.035),
                ],
                Paint(rgb(0x8c8787), Finish::Glass),
            );
            self.lathe(v, 12, &[(0.165, 0.036), (0.17, 0.036)], 0xffdda8);
            self.chair(
                point(0.774),
                a + PI,
                if seed % 2 == 0 { 0x215257 } else { 0x812d27 },
            );
        }
        self.place(start, p, 0.)
    }
    // Бар с деревянными филёнками и тремя подсвеченными полками.
    fn bar(&mut self) {
        let wood = wood(0x603720);
        self.block(V(0., 1.62, 0.07), V(4.7, 3.04, 0.1), wood);
        self.block(V(0., 2.08, 0.15), V(4.49, 1.93, 0.09), 0x241c1b);
        for x in [-2.3, -0.78, 0.78, 2.3] {
            self.block(V(x, 2.03, 0.235), V(0.084, 2.16, 0.27), wood);
            self.block(V(x, 2.03, 0.39), V(0.019, 2.16, 0.022), gold());
        }
        for i in 0..=3 {
            let h = 1.21 + i as f32 * 0.59;
            self.block(V(0., h, 0.286), V(4.65, 0.062, 0.215), wood);
            self.block(V(0., h + 0.013, 0.4), V(4.65, 0.021, 0.008), gold());
            self.panel(
                V(0., h - 0.047, 0.353),
                X * 2.28,
                UP * 0.009,
                lamp(0xff9d36, 1.6),
            );
            if i < 3 {
                for n in 0..29 {
                    let x = (n as f32 - 14.) * 0.152;
                    if (x.abs() - 0.78).abs() < 0.083 {
                        continue;
                    }
                    self.bottle(V(x, h + 0.032, 0.293), n + i * 33);
                }
            }
        }
        self.block(V(0., 0.53, 1.19), V(4.97, 1.06, 0.75), wood);
        for i in -29..=29 {
            self.block(
                V(i as f32 * 0.084, 0.55, 1.586),
                V(0.042, 0.86, 0.042),
                wood,
            );
        }
        self.block(V(0., 0.18, 1.678), V(4.96, 0.031, 0.037), gold());
        self.block(V(0., 1.094, 1.18), V(5.1, 0.11, 1.), marble(0xceb08f));
        self.block(
            V(0., 1.023, 1.62),
            V(5.01, 0.026, 0.044),
            lamp(0xff8832, 1.62),
        );
        for x in [-1.76, -0.55, 0.55, 1.76] {
            let p = V(x, 0., 2.005);
            self.lathe(
                p,
                16,
                &[(0., 0.224), (0.054, 0.197), (0.091, 0.032), (0.734, 0.032)],
                gold(),
            );
            self.tube(p + UP * 0.31, 0.024, 0.148, gold());
            self.tube(p + UP * 0.724, 0.114, 0.223, 0x204846);
        }
        for i in 0..7 {
            self.bottle(V(-1.9 + i as f32 * 0.133, 1.151, 1.), i + 17)
        }
        for x in [0.46, 0.77, 1.12] {
            self.tube(V(x, 1.153, 1.2), 0.34, 0.031, gold());
            self.block(V(x, 1.45, 1.27), V(0.044, 0.047, 0.19), gold());
        }
    }
    // Ночные огни за окном. Дома стоят за пределами зала в разных рядах,
    // с отдельными светящимися окнами и световыми точками на крышах.
    fn skyline(&mut self, seed: i32) {
        for row in 0..3 {
            for i in -8..=8 {
                let k = seed + row * 53 + i;
                let x = i as f32 * 2.42 + noise(k, 72);
                let z = -2.9 - row as f32 * 4.2;
                let w = 1.25 + noise(k, 9) * 1.32;
                let h = 1.1 + noise(k, 4) * 2.96 + row as f32 * 1.63;
                let c = rgb([0x132339, 0x203551, 0x30486a][row as usize])
                    * (0.66 + noise(k, 15) * 0.55);
                self.block(
                    V(x, h * 0.5 - 2., z),
                    V(w, h + 4., 1.25),
                    Paint(c, Finish::Plain),
                );
                if i % 3 == 0 {
                    self.tube(V(x, h, z), 0.93, 0.025, 0x22334d);
                    self.tube(V(x, h + 0.95, z), 0.08, 0.036, lamp(0xff3243, 2.7));
                    self.block(
                        V(x, h - 0.026, z + 0.65),
                        V(w, 0.049, 0.027),
                        lamp(0x41b5ff, 1.4),
                    );
                }
                for j in 0..((h + 1.6) / 0.42) as i32 {
                    for l in 0..5 {
                        let rand = noise(k * 277 + l, j);
                        if rand < 0.44 {
                            continue;
                        }
                        let light = if rand < 0.65 { 0xfea359 } else { 0x6ab7f9 };
                        self.panel(
                            V(
                                x + (l as f32 - 2.) * w * 0.177,
                                h - 0.29 - j as f32 * 0.42,
                                z + 0.631,
                            ),
                            X * (w * 0.055),
                            UP * 0.087,
                            lamp(light, 0.22 + noise(j, k * 77 + l).powi(5) * 1.87),
                        );
                    }
                }
            }
        }
    }
    // Полноразмерное окно с медными переплётами. Стену в проёме не строим.
    fn window(&mut self, x: f32, w: f32) {
        let trim = wood(0x322224);
        self.block(V(x, 0.35, 0.), V(w, 0.7, 0.22), trim);
        self.block(V(x, 0.71, 0.12), V(w, 0.077, 0.31), marble(0x977154));
        self.block(V(x, 4.46, 0.), V(w, 0.68, 0.22), trim);
        for i in 0..=4 {
            let u = x + w * (i as f32 * 0.25 - 0.5);
            self.block(V(u, 2.416, 0.039), V(0.065, 3.54, 0.2), trim);
            self.block(V(u - 0.025, 2.426, 0.147), V(0.013, 3.51, 0.02), gold());
        }
        for h in [0.77, 1.27, 3.38, 4.04] {
            self.block(V(x, h, 0.058), V(w, 0.063, 0.16), trim)
        }
        self.block(V(x, 4.16, 0.133), V(w, 0.043, 0.125), lamp(0xffb152, 1.48));
    }
    fn brick(&mut self, x: f32, w: f32) {
        self.panel(
            V(x, HEIGHT * 0.5, 0.),
            X * (w * 0.5),
            UP * (HEIGHT * 0.5),
            Paint(rgb(0x73402d), Finish::Brick),
        );
        self.block(V(x, 0.51, 0.065), V(w, 1.02, 0.11), wood(0x482725));
        self.block(V(x, 1.035, 0.1), V(w, 0.073, 0.15), gold());
        for i in 0..(w * 4.) as i32 {
            self.block(
                V(x - w * 0.5 + 0.125 + i as f32 * 0.25, 0.5, 0.13),
                V(0.026, 1., 0.041),
                wood(0x663124),
            )
        }
    }
    fn build() -> Self {
        let mut m = Room::default();
        m.panel(
            V(0., 0., 0.),
            X * 6.,
            Z * 6.,
            Paint(rgb(0x603825), Finish::Floor),
        );
        m.panel(
            UP * HEIGHT,
            X * 6.,
            Z * 6.,
            Paint(rgb(0x382a29), Finish::Ceiling),
        );
        for i in -3..=3 {
            let x = i as f32 * 1.95;
            m.block(V(x, 4.61, 0.), V(0.18, 0.31, 12.), wood(0x37201e));
            m.block(V(0., 4.62, x), V(12., 0.26, 0.18), wood(0x37201e));
            m.block(V(x + 0.07, 4.452, 0.), V(0.018, 0.018, 12.), gold());
        }
        for side in 0..4 {
            let first = m.0.len();
            if side == 0 {
                m.brick(-2.87, 6.26);
                m.window(3.13, 5.74);
                let pos = m.0.len();
                m.bar();
                m.place(pos, V(-3.16, 0., 0.), 0.);
                m.skyline(88)
            } else if side == 3 {
                m.window(0., 11.98);
                m.skyline(171)
            } else {
                m.brick(0., 12.);
                for x in [-4., -2., 0., 2., 4.] {
                    let p = V(x, 2.4, 0.133);
                    m.block(p, V(1.43, 1.94, 0.13), gold());
                    m.block(p + Z * 0.08, V(1.35, 1.86, 0.07), 0x132732);
                    // Авторские миниатюры из отдельных слоёв металла и эмали.
                    let key = (x as i32) + side * 19;
                    let sun = p + V(
                        (noise(key, 9) - 0.5) * 0.65,
                        0.22 + noise(key, 3) * 0.19,
                        0.118,
                    );
                    for i in 0..24 {
                        let circle = |v: f32| {
                            let a = v * TAU / 24.;
                            sun + V(a.cos() * 0.22, a.sin() * 0.22, 0.)
                        };
                        m.quad(
                            [sun, circle(i as f32), circle(i as f32 + 1.), sun],
                            0xebaf68,
                        );
                    }
                    for i in 0..4 {
                        let c = [0x986039, 0x346766, 0x233d44, 0x141d2e][i];
                        let at = |j: i32, h| {
                            p + V(j as f32 * 0.142 - 0.568, h, 0.121 + i as f32 * 0.002)
                        };
                        let peak = |j: i32| {
                            at(j, noise(key + j, i as i32) * 0.38 - 0.135 - i as f32 * 0.18)
                        };
                        for j in 0..8 {
                            m.quad([at(j, -0.79), at(j + 1, -0.79), peak(j + 1), peak(j)], c)
                        }
                    }
                    m.block(p + V(0., 0.99, 0.22), V(1.04, 0.047, 0.16), gold());
                    m.panel(
                        p + V(0., 0.956, 0.234),
                        X * 0.41,
                        UP * 0.021,
                        lamp(0xffaf55, 1.4),
                    );
                }
            }
            for x in [-5.91, 0., 5.91] {
                m.block(V(x, 2.399, 0.14), V(0.21, 4.79, 0.32), wood(0x4c2921));
                m.block(V(x, 2.37, 0.312), V(0.021, 4.74, 0.019), gold());
                m.tube(V(x, 1.73, 0.414), 0.84, 0.058, gold());
                m.tube(V(x, 1.875, 0.414), 0.549, 0.077, lamp(0xffbe6c, 1.63));
            }
            m.block(V(0., 4.297, 0.219), V(12., 0.23, 0.39), wood(0x492b18));
            m.block(
                V(0., 4.162, 0.24),
                V(12., 0.03, 0.241),
                lamp(0xffad48, 1.92),
            );
            let a = -(side as f32) * FRAC_PI_2;
            let pos = V(0., 0., -6.).spin(a.cos(), a.sin());
            m.place(first, pos, a);
        }
        for (i, &(x, z)) in TABLES.iter().enumerate() {
            m.dining(V(x, 0., z), i as i32);
            if i > 1 {
                m.pendant(V(x, 2.39, z), 0.244);
            }
        }
        for &(x, z) in &[
            (-5.3, -3.3),
            (0.14, -4.76),
            (5.15, -5.),
            (5.3, 1.),
            (-5.1, 4.98),
            (-5.12, -0.43),
        ] {
            m.plant(V(x, 0., z), 1.31)
        }
        for &(x, z) in &[
            (-3.8, -4.8),
            (-2.3, -4.8),
            (-1.1, -4.8),
            (1.2, -4.8),
            (3., -4.8),
            (4.8, -4.8),
        ] {
            m.pendant(V(x, 2.76, z), 0.197)
        }
        m.pendant(V(-1.35, 2.195, -2.41), 0.249);
        m.pendant(V(1.084, 2.345, -2.68), 0.221);
        for q in &mut m.0 {
            for p in &mut q.p {
                *p = *p - EYE
            }
        }
        m
    }
}
const TABLES: &[(f32, f32)] = &[
    (-1.93, -2.18),
    (1.492, -2.58),
    (4.16, -3.79),
    (-4.2, 0.1),
    (4.1, -0.05),
    (-3.813, 3.8),
    (-0.15, 3.7),
    (3.36, 3.77),
];

// Цвет материалов задан в диапазоне 0..255, но до обработки линз не
// ограничиваем яркость. Пересвет от ламп даст тёплый ореол вокруг плафона.
// Эмалированные ножки и сиденья отбрасывают тени на деревянный пол.
// Проецируем треугольники вдоль направления основного света. Каналы
// карты разделяют плотную контактную тень и размытую дальнюю полутень.
fn shadows(room: &Room) -> Vec<f32> {
    let mut mask = vec![V::default(); SIDE * SIDE];
    for quad in &room.0 {
        let p = quad.p.map(|p| p + EYE);
        if p.iter()
            .any(|v| v.1 < -0.01 || v.1 > 1.8 || v.0.abs() > 6. || v.2.abs() > 6.)
            || p.iter().all(|v| v.1 < 0.003)
        {
            continue;
        }
        let projected = p.map(|v| {
            V(
                (v.0 + v.1 * 0.52) * (SIDE as f32 / 12.) + HALF,
                (v.2 + v.1 * 0.32) * (SIDE as f32 / 12.) + HALF,
                v.1,
            )
        });
        for q in [[0, 1, 2], [0, 2, 3]] {
            let [a, b, c] = q.map(|i| projected[i]);
            let e = b - a;
            let f = c - a;
            let area = e.0 * f.1 - e.1 * f.0;
            if area.abs() < 0.0001 {
                continue;
            }
            let end = |v: f32| (v as usize + 1).min(SIDE);
            for j in (a.1.min(b.1).min(c.1) as usize)..end(a.1.max(b.1).max(c.1)) {
                for i in (a.0.min(b.0).min(c.0) as usize)..end(a.0.max(b.0).max(c.0)) {
                    let x = i as f32 + 0.5 - a.0;
                    let y = j as f32 + 0.5 - a.1;
                    let u = (x * f.1 - y * f.0) / area;
                    let v = (e.0 * y - e.1 * x) / area;
                    if u >= 0. && v >= 0. && u + v <= 1. {
                        let height = a.2 + e.2 * u + f.2 * v;
                        let s = &mut mask[j * SIDE + i];
                        s.0 = s.0.max(0.61 / (1. + height * 3.1));
                        s.1 = 0.37;
                    }
                }
            }
        }
    }
    let mut tmp = vec![V::default(); SIDE * SIDE];
    blur(&mask, &mut tmp, 1);
    blur(&tmp, &mut mask, 5);
    mask.iter()
        .zip(tmp)
        .map(|(far, near)| 1. - (near.0 + far.1).clamp(0., 0.87))
        .collect()
}
fn surface(p: V, mat: Paint, shadows: &[f32]) -> V {
    let V(x, h, z) = p;
    let u = if x.abs() > z.abs() { z } else { x };
    let base = mat.0;
    match mat.1 {
        Finish::Brick => {
            let row = h * 6.;
            let col = u * 2.35 + 0.5 * (row.floor() as i32 % 2) as f32;
            let a = row.fract();
            let b = col - col.floor();
            let grout = (a.min(1. - a) * 1.0).min(b.min(1. - b) * 2.5);
            let brick = noise(row.floor() as i32, col.floor() as i32);
            let grain = noise((u * 143.) as i32, (h * 143.) as i32);
            let wall = if grout < 0.042 {
                rgb(0x603a2e)
            } else {
                base * (0.56 + brick * 0.49 + grain * 0.3)
            };
            let d = (u.abs() - 3.).abs() - 3.;
            wall * (0.64 + 0.35 * light(h - 3.8) + 2.5 * light(d * 3.) * light((h - 2.12) * 1.68))
        }
        Finish::Wood => {
            let t = u * 57. + h * 7.4;
            base * (0.86
                + 0.072 * (t + (h * 3.).sin()).sin()
                + 0.142 * noise((u * 133.) as i32, (h * 6.) as i32))
        }
        Finish::Marble => {
            let vein = (x * 4.8
                + z * 2.36
                + (x * 7. + z * 8.).sin() * 0.55
                + (x * 39. - z * 19.).sin() * 0.08)
                .sin();
            let d = TABLES.iter().fold(10f32, |d, &(tx, tz)| {
                d.min((x - tx).powi(2) + (z - tz).powi(2))
            });
            base * (0.83 - 0.25 * light(vein * 15.)) + V(122., 79., 27.) * (1. / (1. + d * 27.))
        }
        Finish::Brass => {
            let reflection = (u * 4.7 + h * 0.9 + (x + z) * 1.1).sin();
            base * (0.48 + 0.46 * reflection.abs() + 1.29 * light(11. * reflection))
                + V(16., 12., 16.)
        }
        Finish::Floor => {
            let a = x * 4.;
            let row = a.floor() as i32;
            let b = z * 0.78 + noise(row, 17);
            let seam = (a - a.floor()) < 0.017 || (b - b.floor()) < 0.004;
            let grain = ((x * 43. + 0.7 * (z * 2.).sin()).sin() * 0.067
                + noise((x * 163.) as i32, (z * 7.) as i32) * 0.148)
                + 0.4 * noise(row, b.floor() as i32);
            let mut c = base * if seam { 0.29 } else { 0.54 + grain };
            let index = |v: f32| ((v * (SIDE as f32 / 12.) + HALF) as usize).min(SIDE - 1);
            let mut occlusion = shadows[index(z) * SIDE + index(x)];
            for &(tx, tz) in TABLES {
                let dx = x - tx;
                let dz = z - tz;
                let r2 = dx * dx + dz * dz;
                if r2 < 2.6 {
                    occlusion *= 1. - 0.74 / (1. + r2 * 1.85);
                    c = c + V(109., 57., 10.) * light(dx * 5.) * light(dz * 1.1);
                }
            }
            let reflection = light((x - 3.35) * 0.85) * light((z + 2.61) * 0.68);
            (c + V(8., 34., 83.) * reflection)
                * (occlusion * (0.78 - 0.19 * (x.abs().max(z.abs()) * 0.8 - 3.9).max(0.)))
        }
        Finish::Ceiling => base * (0.53 + 0.28 * (x * 3.21).cos() * (z * 3.21).cos()),
        _ => base,
    }
}
// Локальные оси граней и обратное преобразование луча к мировым осям.
fn to_face(p: V, id: usize) -> V {
    let V(x, y, z) = p;
    match id {
        0 => V(x, -y, z),
        1 => V(-x, -y, -z),
        2 => V(z, -y, x),
        3 => V(-z, -y, -x),
        4 => V(x, z, y),
        _ => V(x, -z, -y),
    }
}
fn from_face(p: V, id: usize) -> V {
    match id {
        3 => V(-p.2, -p.1, -p.0),
        5 => V(p.0, -p.2, -p.1),
        _ => to_face(p, id),
    }
}
fn sky(ray: V) -> V {
    let t = (ray.1 * 0.997 + 0.092).clamp(0., 1.);
    V(53., 84., 135.).mix(V(11., 23., 56.), t.sqrt()) + V(31., 11., 4.) * light((ray.1 - 0.08) * 5.)
}
struct Tile {
    id: usize,
    depth: Vec<f32>,
    colors: Vec<V>,
}
impl Tile {
    fn bake(room: &Room, id: usize, shadows: &[f32]) -> Vec<[u8; 4]> {
        let mut tile = Self {
            id,
            depth: vec![0.; SIDE * SIDE],
            colors: vec![V::default(); SIDE * SIDE],
        };
        for q in &room.0 {
            let xyz = q.p.map(|p| to_face(p, id));
            let near = 0.08;
            if xyz.iter().all(|p| p.2 <= near)
                || xyz.iter().all(|p| p.0 > p.2 * 1.07)
                || xyz.iter().all(|p| p.0 < -p.2 * 1.07)
                || xyz.iter().all(|p| p.1 > p.2 * 1.07)
                || xyz.iter().all(|p| p.1 < -p.2 * 1.07)
            {
                continue;
            }
            // Плоскость стены нередко пересекает плоскость камеры. Отсекаем её
            // до деления на глубину, чтобы она не отразилась за спиной зрителя.
            let mut clipped = [V::default(); 8];
            let mut n = 0;
            let mut prev = xyz[3];
            for p in xyz {
                if (prev.2 > near) != (p.2 > near) {
                    clipped[n] = prev.mix(p, (near - prev.2) / (p.2 - prev.2));
                    n += 1;
                }
                if p.2 > near {
                    clipped[n] = p;
                    n += 1;
                }
                prev = p;
            }
            for p in &mut clipped[..n] {
                let inv = p.2.recip();
                *p = V(HALF + p.0 * SCALE * inv, HALF + p.1 * SCALE * inv, inv)
            }
            for k in 2..n {
                tile.triangle(clipped[0], clipped[k - 1], clipped[k], q.paint, shadows)
            }
        }
        for i in 0..tile.colors.len() {
            if tile.depth[i] == 0. {
                tile.colors[i] = sky(tile.ray(i % SIDE, i / SIDE))
            }
        }
        tile.finish()
    }
    fn ray(&self, x: usize, y: usize) -> V {
        from_face(
            V(
                (x as f32 + 0.5 - HALF) / SCALE,
                (y as f32 + 0.5 - HALF) / SCALE,
                1.,
            ),
            self.id,
        )
    }
    fn triangle(&mut self, a: V, b: V, c: V, paint: Paint, shadows: &[f32]) {
        let x0 = (a.0.min(b.0).min(c.0) as usize).min(SIDE);
        let y0 = (a.1.min(b.1).min(c.1) as usize).min(SIDE);
        let x1 = (a.0.max(b.0).max(c.0) as usize + 1).min(SIDE);
        let y1 = (a.1.max(b.1).max(c.1) as usize + 1).min(SIDE);
        let e = b - a;
        let f = c - a;
        let det = e.0 * f.1 - e.1 * f.0;
        if det.abs() < 0.0001 || x0 >= x1 || y0 >= y1 {
            return;
        }
        let du_dx = f.1 / det;
        let dv_dx = -e.1 / det;
        for y in y0..y1 {
            let dy = y as f32 + 0.5 - a.1;
            let dx = x0 as f32 + 0.5 - a.0;
            let mut u = du_dx * dx - f.0 * dy / det;
            let mut v = dv_dx * dx + e.0 * dy / det;
            for x in x0..x1 {
                let i = y * SIDE + x;
                if u >= -0.000012 && v >= -0.000012 && u + v <= 1.000012 {
                    let z = a.2 + e.2 * u + f.2 * v;
                    if z > self.depth[i] {
                        self.depth[i] = z;
                        self.colors[i] = surface(self.ray(x, y) * z.recip() + EYE, paint, shadows);
                    }
                }
                u += du_dx;
                v += dv_dx;
            }
        }
    }
    fn finish(self) -> Vec<[u8; 4]> {
        let mut glow = Vec::with_capacity(SIDE * SIDE);
        for c in &self.colors {
            let bright = c.0.max(c.1).max(c.2);
            glow.push(*c * ((bright - 176.) / 192.).clamp(0., 1.))
        }
        let mut scratch = vec![V::default(); SIDE * SIDE];
        blur(&glow, &mut scratch, 8);
        blur(&scratch, &mut glow, 14);
        blur(&self.colors, &mut scratch, 2);
        let mut frame = vec![[0; 4]; SIDE * SIDE];
        for i in 0..frame.len() {
            let softness = (1.055 - self.depth[i] * 0.34).clamp(0.6, 0.985);
            let V(r, g, b) = self.colors[i].mix(scratch[i], softness) + glow[i] * 0.39;
            // Сжимаем только пересветы, сохраняя различия матовых поверхностей.
            let shoulder = |x: f32| {
                let a = (x - 127.).max(0.);
                x.min(127.) * 0.9 + a * 142. / (136. + a)
            };
            frame[i] = V(shoulder(r), shoulder(g), shoulder(b)).bgra()
        }
        frame
    }
}
// Сумма скользящего окна позволяет получить широкий ореол без большого
// количества чтений на каждый тексель. Края грани вне поля выборки.
fn blur(src: &[V], out: &mut [V], r: usize) {
    let mut cols = [V(0., 0., 0.); SIDE];
    let gain = 1. / ((2 * r + 1) * (2 * r + 1)) as f32;
    for y in 0..SIDE {
        let plus = y * SIDE;
        let minus = y.saturating_sub(2 * r + 1) * SIDE;
        for x in 0..SIDE {
            cols[x] = cols[x] + src[plus + x];
            if y > 2 * r {
                cols[x] = cols[x] - src[minus + x]
            }
        }
        if y < 2 * r {
            continue;
        }
        let mut acc = V::default();
        for x in 0..SIDE {
            acc = acc + cols[x];
            if x > 2 * r {
                acc = acc - cols[x - 2 * r - 1]
            }
            if x >= 2 * r {
                out[(y - r) * SIDE + x - r] = acc * gain;
            }
        }
    }
}
// Дальний свет и геометрию зала готовим один раз. CPU читает эти грани
// напрямую, GPU хранит их в массиве текстур и сам проецирует каждый луч.
pub(super) type Panorama = [Vec<[u8; 4]>; 6];
pub(super) fn panorama() -> &'static Panorama {
    static MAP: OnceLock<Panorama> = OnceLock::new();
    MAP.get_or_init(|| {
        let room = Room::build();
        let shadow_map = shadows(&room);
        std::thread::scope(|s| {
            let room = &room;
            let shadows = &shadow_map;
            let jobs: [_; 6] =
                std::array::from_fn(|i| s.spawn(move || Tile::bake(room, i, shadows)));
            jobs.map(|j| j.join().expect("restaurant tile"))
        })
    })
}
#[inline]
fn lookup(ray: V) -> (usize, i32, i32) {
    let V(x, y, z) = ray;
    let id = if z.abs() >= x.abs().max(y.abs()) {
        usize::from(z < 0.)
    } else if x.abs() >= y.abs() {
        2 + usize::from(x < 0.)
    } else {
        4 + usize::from(y < 0.)
    };
    let p = to_face(ray, id);
    let k = (SCALE * 65536.) / p.2;
    (
        id,
        (HALF * 65536. + p.0 * k) as i32,
        (HALF * 65536. + p.1 * k) as i32,
    )
}
fn camera(yaw: f32, pitch: f32, width: usize, output: &mut Vec<u8>) {
    let cube = panorama();
    let (s, c) = yaw.sin_cos();
    let (a, b) = pitch.sin_cos();
    let right = V(c, 0., -s);
    let down = V(s * a, -b, c * a);
    let start = V(-s * b, -a, -c * b) * FOCAL + right * (0.5 - width as f32 * 0.5);
    output.resize(width * H * 4, 0);
    let (frame, _) = output.as_chunks_mut::<4>();
    // Перспективное деление на концах коротких отрезков. На границе граней
    // вычисляем отдельный луч для каждого пикселя, чтобы не растягивать шов.
    for (y, row) in frame.chunks_exact_mut(width).enumerate() {
        let mut ray = start + down * (y as f32 + 0.5 - H as f32 * 0.49);
        let mut first = lookup(ray);
        for strip in row.chunks_mut(8) {
            let end = ray + right * 8.;
            let last = lookup(end);
            if first.0 == last.0 {
                let face = &cube[first.0];
                let (mut u, mut v) = (first.1, first.2);
                let du = (last.1 - u) >> 3;
                let dv = (last.2 - v) >> 3;
                for pixel in strip {
                    *pixel = face[(v >> 16) as usize * SIDE + (u >> 16) as usize];
                    u += du;
                    v += dv;
                }
            } else {
                for (i, pixel) in strip.iter_mut().enumerate() {
                    let (id, x, y) = lookup(ray + right * i as f32);
                    *pixel = cube[id][(y >> 16) as usize * SIDE + (x >> 16) as usize];
                }
            }
            first = last;
            ray = end
        }
    }
}
#[derive(Default)]
struct View {
    key: (u32, u32, usize),
    pixels: Vec<u8>,
}
thread_local! {static CAMERA:RefCell<View>=RefCell::new(View::default());}

pub fn background_wide(yaw: f32, pitch: f32, width: usize) -> Vec<u8> {
    if width == 0 {
        return Vec::new();
    }
    let key = (yaw.to_bits(), pitch.to_bits(), width);
    CAMERA.with_borrow_mut(|view| {
        if view.key != key {
            camera(yaw, pitch, width, &mut view.pixels);
            view.key = key;
        }
        view.pixels.clone()
    })
}
pub fn background(yaw: f32, pitch: f32) -> Vec<u8> {
    background_wide(yaw, pitch, W)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_width_keeps_camera_center_and_turning_changes_view() {
        let a = background(0.14, 0.34);
        assert_eq!(a.len(), W * H * 4);
        assert!(a.chunks_exact(4).all(|p| p[3] == 255));
        assert_eq!(a, background(0.14, 0.34));
        let b = background_wide(0.14, 0.34, W + 160);
        for row in [32, H / 2, H - 6] {
            let x = (row * W + W / 2) * 4;
            let y = (row * (W + 160) + (W + 160) / 2) * 4;
            assert_eq!(a[x..x + 4], b[y..y + 4]);
        }
        assert_ne!(a, background(0.14 + PI, 0.34));
    }
}
