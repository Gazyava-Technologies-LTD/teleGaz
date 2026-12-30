//! Подача в баре. Камера свободно обходит единую трёхмерную сцену.
//! Голова и шея — подмножество сетки MakeHuman hm08 (CC0, THIRD_PARTY.md).
//! Вершины челюсти, век и уголков рта имеют независимые смещения.
//! Стакан и струю привязываем к движущимся губам в мировых координатах.
#[path = "guest/hair.rs"]
mod hair;
#[path = "guest/manual.rs"]
mod manual;
use manual::manual_cup;
#[path = "guest/surface.rs"]
mod surface;
use super::{
    render::{H, W},
    sim::Glass,
    stock::item,
};
use std::{
    f32::consts::TAU,
    ops::{Add, Mul, Sub},
    sync::OnceLock,
};

#[derive(Default, Clone, Copy, Debug)]
struct V(f32, f32, f32);
impl Add for V {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        V(self.0 + r.0, self.1 + r.1, self.2 + r.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        V(self.0 - r.0, self.1 - r.1, self.2 - r.2)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, f: f32) -> Self {
        V(self.0 * f, self.1 * f, self.2 * f)
    }
}
impl V {
    fn dot(self, b: Self) -> f32 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: Self) -> Self {
        V(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn unit(self) -> Self {
        self * (1. / self.dot(self).max(1e-14).sqrt())
    }
    fn lean(self, angle: f32) -> V {
        let (s, c) = angle.sin_cos();
        V(self.0, self.1 * c + self.2 * s, self.2 * c - self.1 * s)
    }
}
const UP: V = V(0., 1., 0.);
const X: V = V(1., 0., 0.);
const WHITE: V = V(255., 252., 246.);
fn fade(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn lerp(a: V, b: V, t: f32) -> V {
    a + (b - a) * t
}
fn ink(rgb: u32) -> V {
    V(
        (rgb >> 16) as f32,
        ((rgb >> 8) & 255) as f32,
        (rgb & 255) as f32,
    )
}
fn byte(x: f32) -> u8 {
    x as u8
}
fn pixel(c: V) -> [u8; 4] {
    [byte(c.2), byte(c.1), byte(c.0), 255]
}

// Формат guest.mesh — число вершин и треугольников, затем в каждой
// строке XYZ в 1/10000 дм и три вектора смещения в 1/1000 дм. В конце
// лежат индексы треугольников от нуля. Разбираем один раз на все кадры.
#[derive(Clone, Copy)]
struct Node {
    origin: V,
    jaw: V,
    eyelid: V,
    smile: V,
    bend: f32,
}
struct Mesh {
    nodes: Vec<Node>,
    faces: Vec<[usize; 3]>,
}
fn head() -> &'static Mesh {
    static MODEL: OnceLock<Mesh> = OnceLock::new();
    MODEL.get_or_init(|| {
        let mut words = include_str!("../../assets/guest.mesh").split_ascii_whitespace();
        let mut read = || words.next().unwrap().parse::<i32>().unwrap();
        let (n, f) = (read(), read());
        let nodes = (0..n)
            .map(|_| {
                let mut vec = || V(read() as f32, read() as f32, read() as f32);
                let origin = vec() * 0.0001;
                let bend = fade(origin.1 + 0.38 * origin.2, -1.34, -0.53);
                Node {
                    origin,
                    jaw: vec() * 0.001,
                    eyelid: vec() * 0.001,
                    smile: vec() * 0.001,
                    bend,
                }
            })
            .collect();
        let faces = (0..f)
            .map(|_| [read() as usize, read() as usize, read() as usize])
            .collect();
        Mesh { nodes, faces }
    })
}
#[derive(Default, Clone, Copy)]
struct Vertex {
    p: V,
    c: V,
}
impl Vertex {
    fn at(self, b: Self, t: f32) -> Self {
        Self {
            p: lerp(self.p, b.p, t),
            c: lerp(self.c, b.c, t),
        }
    }
}
#[derive(Clone)]
struct Scene {
    pixels: Vec<u8>,
    depth: Vec<f32>,
    right: V,
    forward: V,
    up: V,
    target: V,
    close: bool,
    scale: f32,
    center: f32,
    width: usize,
}
impl Scene {
    fn new(yaw: f32, zoom: f32, width: usize) -> Self {
        let (s, c) = yaw.sin_cos();
        Self {
            pixels: super::restaurant::background_wide(yaw, 0.12, width),
            depth: vec![-10.; width * H],
            right: V(c, 0., s),
            forward: V(-s, 0., c),
            up: UP - V(-s, 0., c) * 0.065,
            target: V::default(),
            close: false,
            scale: zoom,
            center: width as f32 * 0.5 - s * 76.,
            width,
        }
    }
    fn vertex(&self, p: V, c: V) -> Vertex {
        let p = p - self.target;
        let z = p.dot(self.forward);
        let k = self.scale / (1. - 0.035 * z);
        Vertex {
            p: V(
                self.center + k * p.dot(self.right),
                (if self.close { H as f32 * 0.5 } else { 360. }) - k * p.dot(self.up),
                z,
            ),
            c,
        }
    }
    fn light(&self, base: V, n: V, gloss: f32) -> V {
        let key = V(-0.49, 0.74, 0.46);
        let side = n.dot(key);
        let edge = 1. - n.dot(self.forward).abs().min(1.);
        let glint = n.dot((key + self.forward).unit()).max(0.).powi(35);
        let rim = n.dot(V(0.86, 0.42, -0.28)).max(0.).powi(3);
        base * (0.62 + 0.46 * side.max(0.) + 0.12 * side)
            + V(84., 174., 213.) * (0.46 * rim + 0.17 * edge.powi(3))
            + WHITE * (gloss * glint)
    }
    // Сортировка по Y позволяет идти по строкам без проверки всех
    // пикселей прямоугольника. В глубину пишется только непрозрачный слой.
    fn tri(&mut self, mut a: Vertex, mut b: Vertex, mut c: Vertex, alpha: f32) {
        if a.p.1 > b.p.1 {
            std::mem::swap(&mut a, &mut b);
        }
        if b.p.1 > c.p.1 {
            std::mem::swap(&mut b, &mut c);
        }
        if a.p.1 > b.p.1 {
            std::mem::swap(&mut a, &mut b);
        }
        let lo = a.p.1.ceil() as usize;
        let hi = (c.p.1.ceil() as usize).min(H);
        if hi <= lo {
            return;
        }
        let slope = 1. / (c.p.1 - a.p.1);
        for y in lo..hi {
            let yf = y as f32;
            let mut l = a.at(c, (yf - a.p.1) * slope);
            let (top, bot) = if yf < b.p.1 { (a, b) } else { (b, c) };
            let mut r = top.at(bot, (yf - top.p.1) / (bot.p.1 - top.p.1));
            if r.p.0 < l.p.0 {
                std::mem::swap(&mut l, &mut r);
            }
            let x0 = l.p.0.ceil() as usize;
            let x1 = (r.p.0.ceil() as usize).min(self.width);
            if x1 <= x0 {
                continue;
            }
            let dx = 1. / (r.p.0 - l.p.0);
            let dz = (r.p.2 - l.p.2) * dx;
            let dc = (r.c - l.c) * dx;
            let shift = x0 as f32 - l.p.0;
            let mut mask = l.p.2 + shift * dz;
            let mut color = l.c + dc * shift;
            for x in x0..x1 {
                let i = y * self.width + x;
                if mask >= self.depth[i] {
                    let p = &mut self.pixels[4 * i..4 * i + 4];
                    if alpha >= 1. {
                        self.depth[i] = mask;
                        p.copy_from_slice(&pixel(color));
                    } else {
                        p.copy_from_slice(&pixel(lerp(
                            V(p[2] as f32, p[1] as f32, p[0] as f32),
                            color,
                            alpha,
                        )));
                    }
                }
                mask += dz;
                color = color + dc;
            }
        }
    }
    // Сетка вдоль параметрической поверхности, например стенки стакана.
    fn patch(
        &mut self,
        cols: usize,
        rows: usize,
        alpha: f32,
        f: impl Fn(&Self, f32, f32) -> Vertex,
    ) {
        let mut line = vec![Vertex::default(); cols + 1];
        for j in 0..=rows {
            let mut prev = Vertex::default();
            let mut corner = prev;
            for (i, p) in line.iter_mut().enumerate() {
                let next = f(self, i as f32 / cols as f32, j as f32 / rows as f32);
                if j > 0 && i > 0 {
                    self.tri(corner, *p, next, alpha);
                    self.tri(corner, next, prev, alpha);
                }
                prev = next;
                corner = *p;
                *p = next;
            }
        }
    }
    fn oval(&mut self, pos: V, r: V, base: V, gloss: f32) {
        self.patch(16, 10, 1., |sc, u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let (q, h) = ((v - 0.5) * TAU * 0.5).sin_cos();
            let n = V(s * h, q, c * h);
            sc.vertex(
                pos + V(n.0 * r.0, n.1 * r.1, n.2 * r.2),
                sc.light(base, n, gloss),
            )
        });
    }
    fn tube(
        &mut self,
        steps: usize,
        path: impl Fn(f32) -> (V, f32),
        base: V,
        gloss: f32,
        alpha: f32,
    ) {
        let rings: Vec<_> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                let (p, r) = path(t);
                let tangent = (path((t + 0.001).min(1.)).0 - path((t - 0.001).max(0.)).0).unit();
                let a = tangent
                    .cross(if tangent.0.abs() > 0.93 { UP } else { X })
                    .unit();
                (p, r, a, tangent.cross(a))
            })
            .collect();
        self.patch(10, steps, alpha, |sc, u, v| {
            let (p, r, a, b) = rings[(v * steps as f32).round() as usize];
            let (s, c) = (TAU * u).sin_cos();
            let n = a * c + b * s;
            sc.vertex(p + n * r, sc.light(base, n, gloss))
        });
    }
}

/// Поднимаем подбородок вокруг основания черепа. Вес изгиба убывает
/// вдоль шеи, так что воротник и плечи остаются неподвижными.
#[derive(Clone, Copy, PartialEq)]
struct Pose {
    angle: f32,
    open: f32,
    blink: f32,
    smile: f32,
    gulp: f32,
    guest: usize,
}
impl Pose {
    fn at(g: &Glass) -> Self {
        let t = 1. - g.serving;
        let lift = fade(t, 0., 0.19) * fade(t, 0.98, 0.79);
        let open = fade(t, 0.064, 0.2) * fade(t, 0.87, 0.786);
        Self {
            angle: 0.045 + lift * 0.91,
            open,
            blink: fade(t, 0.06, 0.2) * fade(t, 0.96, 0.81),
            smile: (1. - open) * (0.18 + 0.38 * fade(t, 0.84, 0.97)),
            gulp: fade(t, 0.77, 0.92),
            guest: g.guest,
        }
    }
    fn person(&self, sc: &mut Scene) {
        let model = if sc.close {
            surface::close_mesh()
        } else {
            head()
        };
        let skin = if self.guest == 1 {
            V(236., 166., 130.)
        } else {
            V(178., 111., 81.)
        };
        let lip = if self.guest == 1 {
            V(194., 83., 79.)
        } else {
            V(151., 71., 66.)
        };
        let hair = if self.guest == 1 {
            V(54., 27., 20.)
        } else {
            V(30., 22., 24.)
        };
        let mut positions = Vec::with_capacity(model.nodes.len());
        let mut normals = vec![V::default(); model.nodes.len()];
        for node in &model.nodes {
            let p = node.origin
                + node.jaw * self.open
                + node.eyelid * self.blink
                + node.smile * self.smile;
            let mut v = p.lean(self.angle * node.bend);
            if p.1 < -1.07 {
                let k = fade(p.1, -1.07, -1.45);
                v.0 *= 1. - 0.65 * k;
                v.2 = lerp(v, V(0., 0., -0.21), k * 0.68).2;
                v.1 -= k * 0.72;
            }
            if p.1 < -0.75 && p.2 > 0.18 {
                let d = (p.1 + 0.8 + 0.62 * self.gulp).powi(2) + p.0.powi(2);
                v.2 += 0.064 * (-d * 33.).exp() * (self.gulp * TAU * 0.5).sin();
            }
            positions.push(v);
        }
        for &[a, b, c] in &model.faces {
            let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
            normals[a] = normals[a] + n;
            normals[b] = normals[b] + n;
            normals[c] = normals[c] + n;
        }
        let verts: Vec<_> = model
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let V(x, y, z) = node.origin;
                let x = x.abs();
                let n = normals[i].unit();
                let cheeks =
                    (-((x - 0.44).powi(2) + (y - 0.02).powi(2)) * 18.).exp() * fade(z, 0.4, 0.78);
                let eyelid = (-((x - 0.30).powi(2) * 24. + (y - 0.29).powi(2) * 100.)).exp()
                    * fade(z, 0.5, 0.74);
                let mouth = fade(x, 0.276, 0.174)
                    * fade(y, -0.27, -0.319)
                    * fade(y, -0.536, -0.46)
                    * fade(z + 1.6 * x * x, 0.97, 1.055);
                let inner = fade(x, 0.4, 0.23)
                    * fade(y, -0.13, -0.27)
                    * fade(y, -0.583, -0.503)
                    * fade(z + 1.6 * x * x, 1.09, 1.);
                let nostril = fade(
                    ((x - 0.095) * 17.).powi(2) + ((y + 0.154) * 38.).powi(2),
                    1.85,
                    0.35,
                ) * fade(z, 1., 1.099);
                let neck = fade(y, -0.55, -0.96);
                let base = lerp(skin, V(226., 94., 77.), 0.28 * cheeks);
                let base = lerp(base, lip, mouth) * (1. - 0.16 * eyelid - 0.16 * neck);
                let base = lerp(
                    base,
                    hair,
                    fade(y - 0.57 * z, 0.42, 0.58) * fade(y, 0.08, 0.3),
                );
                // Тёплая подсветка контуров от подвесных светильников,
                // блики на скулах и затенение кожи под челюстью.
                let rim = fade(1. - n.dot(sc.forward).abs(), 0.55, 0.99);
                let shade = fade(y, -0.87, -1.16) * fade(z, 0.06, 0.62);
                let mut c =
                    sc.light(base, n, 0.11 + mouth * 0.26 + cheeks * 0.095) * (1. - shade * 0.21);
                c = c + V(44., 19., 8.) * rim;
                c = lerp(c, V(44., 13., 18.), inner.max(0.82 * nostril));
                sc.vertex(positions[i], c)
            })
            .collect();
        for &[a, b, c] in &model.faces {
            sc.tri(verts[a], verts[b], verts[c], 1.)
        }

        // Глазные яблоки находятся за веками. Брови следуют изгибу лба.
        for side in [-1., 1.] {
            let eye = V(side * 0.307, 0.287, 0.786);
            if self.blink < 0.92 {
                sc.oval(
                    eye.lean(self.angle),
                    V(0.135, 0.135, 0.135),
                    ink(0xe4d6c6),
                    0.18,
                );
                for (offset, r, c) in [
                    (0.117, 0.061, 0x48382a),
                    (0.129, 0.031, 0x130f10),
                    (0.135, 0.011, 0xfffcf8),
                ] {
                    let p = eye
                        + V(
                            if r < 0.02 { -0.014 } else { 0. },
                            0.009 + self.blink * 0.015,
                            offset,
                        );
                    sc.oval(p.lean(self.angle), V(r, r, r * 0.36), ink(c), 0.22);
                }
            }
            sc.tube(
                15,
                |t| {
                    let x = 0.135 + t * 0.426;
                    let y = 0.435 + 0.07 * (t * 3.48).sin();
                    let z = 1.054 - 0.665 * x * x;
                    (
                        V(side * x, y, z).lean(self.angle),
                        0.002 + 0.017 * (1. - t) + 0.014 * (t * (TAU * 0.5)).sin(),
                    )
                },
                hair,
                0.02,
                1.,
            );
            if self.blink > 0.4 {
                sc.tube(
                    12,
                    |t| {
                        let x = 0.175 + t * 0.294;
                        let p = V(
                            side * x,
                            0.274 - 0.032 * (t * (TAU * 0.5)).sin() + 0.013 * t,
                            0.967 - 0.72 * (x - 0.25).powi(2),
                        );
                        (
                            p.lean(self.angle),
                            0.004 + 0.008 * self.blink * (t * (TAU * 0.5)).sin(),
                        )
                    },
                    hair,
                    0.02,
                    1.,
                );
            }
        }
        // В полости рта свой слой глубины. Верхняя зубная дуга неподвижна,
        // нижняя и кончик языка следуют за челюстью при глотке.
        sc.oval(
            V(0., -0.393 - 0.122 * self.open, 0.864 - 0.09 * self.open).lean(self.angle),
            V(0.241, 0.096 + 0.132 * self.open, 0.156),
            V(56., 12., 17.),
            0.,
        );
        if self.open > 0.045 {
            for lower in [false, true] {
                for i in -3..3 {
                    let x = (i as f32 + 0.5) * 0.064;
                    let p = if lower {
                        V(
                            x,
                            -0.446 - 0.249 * self.open,
                            0.998 - 0.221 * self.open - 2.1 * x * x,
                        )
                    } else {
                        V(x, -0.38 + 0.023 * x.abs(), 1.034 - 2.45 * x * x)
                    };
                    sc.patch(18, 8, 1., |sc, u, v| {
                        let (s, c) = (u * TAU).sin_cos();
                        let radius = 0.0345 * (1. - 0.25 * (v * 2. - 1.).powi(6));
                        let tip = fade(v, 0.28, 0.);
                        let enamel = lerp(V(221., 206., 186.), V(203., 204., 199.), tip);
                        let point = p + V(
                            s * radius,
                            (v - 0.5) * 0.11 + 0.006 * s * s + 0.18 * x * x,
                            c * radius * 0.73,
                        );
                        let n = V(s, 0.72 * (2. * v - 1.).powi(3), c)
                            .lean(self.angle)
                            .unit();
                        sc.vertex(
                            point.lean(self.angle),
                            sc.light(enamel, n, 0.145)
                                * (1. - 0.93 * x.abs() - 0.32 * fade(v, 0.16, 0.76))
                                + WHITE * (0.095 * fade(c, 0.96, 1.) * fade(v, 0.65, 0.07)),
                        )
                    });
                }
            }
            if sc.close {
                // Дужки нёба и язык лежат позади зубного ряда.
                for side in [-1., 1.] {
                    sc.tube(
                        21,
                        |t| {
                            let p = V(
                                side * 0.124 * (t * 1.56).sin(),
                                -0.431 - 0.188 * t * t,
                                0.889 - 0.055 * t,
                            );
                            (p.lean(self.angle), 0.009 + 0.007 * t)
                        },
                        V(105., 36., 41.),
                        0.04,
                        1.,
                    );
                }
                sc.tube(
                    12,
                    |t| {
                        (
                            V(0., -0.407 - 0.086 * t, 0.933).lean(self.angle),
                            0.023 * (1. - t.powi(6)),
                        )
                    },
                    ink(0x842f3b),
                    0.042,
                    1.,
                );
            }
            sc.patch(48, 24, 1., |sc, u, v| {
                let (s, c) = (TAU * u).sin_cos();
                let (h, r) = ((v - 0.5) * TAU * 0.5).sin_cos();
                let p = V(
                    0.183 * s * r,
                    -0.435 - 0.207 * self.open + 0.087 * h - 0.008 * (-(s * 7.).powi(2)).exp(),
                    0.783 + 0.161 * c * r,
                );
                sc.vertex(
                    p.lean(self.angle),
                    sc.light(ink(0xb04956), V(s * r, h, c * r).lean(self.angle), 0.18)
                        * (0.50 + 0.52 * c.max(0.) * r - 0.1 * (-(s * 12.).powi(2)).exp()),
                )
            });
        }
        self.hair(sc, hair);
        // Пара небольших золотых серёжек подчёркивает движение головы.
        if self.guest == 1 {
            for side in [-1., 1.] {
                let p = V(side * 0.753, -0.141, 0.046).lean(self.angle);
                sc.oval(p, V(0.029, 0.029, 0.029), ink(0xe4b566), 0.88);
            }
        }
        // Плотный свитер, вязаный воротник и тонкий контрастный кант.
        let fabric = if self.guest == 1 {
            ink(0x136968)
        } else {
            ink(0x935232)
        };
        sc.patch(56, 15, 1., |sc, u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let p = V(
                s * (0.44 + 2.04 * v),
                -1.19 - 0.9 * v.powf(1.72),
                c * (0.66 + 0.79 * v) - 0.25,
            );
            let n = V(s * v, 1. - 0.83 * v, c * (0.32 + v)).unit();
            let fold = (12. * u * TAU + v * 4.).sin().max(0.).powi(3);
            sc.vertex(
                p,
                sc.light(fabric, n, 0.02) * (0.88 + 0.12 * fold - 0.1 * (1. - v)),
            )
        });
        sc.patch(100, 9, 1., |sc, u, v| {
            let (s, c) = (u * TAU).sin_cos();
            let p = V(s * (0.57 + 0.10 * v), -1.128 - 0.32 * v, 0.93 * c - 0.39);
            let col = if v < 0.13 {
                ink(0xefbd70)
            } else {
                fabric * 0.68
            };
            sc.vertex(
                p,
                sc.light(col, V(s, 0.5, c).unit(), 0.07) * (0.9 + 0.1 * (u * TAU * 50.).cos()),
            )
        });
    }
}

pub fn frame(g: &Glass) -> Vec<u8> {
    frame_wide(g, W)
}

pub fn frame_wide(g: &Glass, width: usize) -> Vec<u8> {
    // При неподвижной голове остаются динамическими жидкость и стакан.
    // Кэшируем вместе с буфером глубины, чтобы губы закрывали струю.
    thread_local! { static STILL: std::cell::RefCell<Option<(Pose,f32,Scene)>>=const{std::cell::RefCell::new(None)}; }
    let pose = Pose::at(g);
    let yaw = if g.manual { g.look } else { g.guest_view };
    let mut scene = STILL.with(|state| {
        let mut state = state.borrow_mut();
        if let Some((cached, angle, scene)) = &*state
            && *cached == pose
            && scene.width == width
            && *angle == yaw
            && scene.close == g.manual
        {
            return scene.clone();
        }
        let mut scene = Scene::new(yaw, 137., width);
        if g.manual {
            scene.close = true;
            scene.forward = scene.forward.lean(pose.angle);
            scene.right = scene.right.lean(pose.angle);
            scene.up = scene.forward.cross(scene.right);
            scene.target =
                V(0., -0.387 - 0.132 * pose.open, 1.05 - 0.105 * pose.open).lean(pose.angle);
            scene.scale = H as f32 * 0.848;
            scene.center = width as f32 * 0.5 + H as f32 * 0.06;
        }
        pose.person(&mut scene);
        if g.manual {
            pose.detail(&mut scene);
        }
        if pose.open == 1. && pose.angle >= 0.95 && pose.gulp == 0. {
            *state = Some((pose, yaw, scene.clone()));
        } else {
            *state = None;
        }
        scene
    });
    drink(&mut scene, g, &pose);
    scene.pixels
}

/// Направление струи и положение нижней точки ободка задаются в 3D.
/// По мере опустошения стакан поднимают выше. По поверхности жидкости
/// строим сечение наклонного конуса горизонтальной плоскостью.
fn drink(sc: &mut Scene, g: &Glass, pose: &Pose) {
    let t = 1. - g.serving;
    let show = fade(t, 0., 0.17) * fade(t, 0.95, 0.803);
    if show <= 0. && t < 0.5 {
        return;
    }
    let mut liquid = V::default();
    let mut weight = 0.;
    for dose in &g.contents {
        let w = dose.ml as f32 * if dose.id < 42 { 1. } else { 5. };
        liquid = liquid + ink(item(dose.id).color) * w;
        weight += w;
    }
    let base = liquid * (1. / weight.max(1.));
    if g.manual {
        manual_cup(sc, g, base);
        return;
    }
    if t > 0.24 && t < 0.92 {
        // От губ до глотки струя идёт по трёхмерной кривой. Кожа остаётся
        // непрозрачной. Небольшой цветной отсвет сопровождает глоток.
        let a = V(0., -0.48, 0.98).lean(pose.angle);
        let b = V(0., -0.60, 0.57).lean(pose.angle);
        let c = V(0., -0.78, 0.27);
        let d = V(0., -1.22, 0.21);
        let path = |f: f32| {
            let p = lerp(lerp(a, b, f), lerp(b, c, f), f);
            let q = lerp(lerp(b, c, f), lerp(c, d, f), f);
            lerp(p, q, f)
        };
        let head = fade(t, 0.239, 0.365);
        let tail = fade(t, 0.785, 0.916);
        sc.tube(
            22,
            |u| (path(tail + (head - tail) * u), 0.032 * (head - tail)),
            base,
            0.43,
            1.,
        );
        for i in 0..28 {
            let f = tail + (head - tail) * i as f32 / 27.;
            let blink = fade(f, 0.13, 0.26) * fade(f, 1., 0.88);
            let power = blink * (0.059 + 0.048 * (f * 16. - g.time * 11.).cos());
            if power <= 0.001 {
                continue;
            }
            let point = sc.vertex(path(f), base).p;
            let (xc, yc) = (point.0.round() as i32, point.1.round() as i32);
            let glow = lerp(base, WHITE, 0.29);
            for y in (yc - 11).max(0)..(yc + 12).min(H as i32) {
                for x in (xc - 11).max(0)..(xc + 12).min(sc.width as i32) {
                    let r = ((x - xc).pow(2) + (y - yc).pow(2)) as f32 / 121.;
                    if r >= 1. {
                        continue;
                    }
                    let n = y as usize * sc.width + x as usize;
                    if sc.depth[n] < point.2 {
                        continue;
                    }
                    let idx = n * 4;
                    let rgb = &mut sc.pixels[idx..idx + 3];
                    let w = power * (1. - r).powi(2);
                    for (ch, ink) in rgb.iter_mut().zip([glow.2, glow.1, glow.0]) {
                        *ch = (*ch as f32 + ink * w).min(255.) as u8;
                    }
                }
            }
        }
    }
    if show <= 0. {
        return;
    }
    let ratio = (g.volume / g.serve_ml.max(1.)).clamp(0., 1.);
    // Для текущего объёма ищем угол, при котором вода касается края.
    let fill = (g.volume / 360.).min(1.);
    let radius = |v: f32| 0.293 + v * 0.094;
    let fraction = |a: f32, h: f32| {
        let (s, c) = a.sin_cos();
        let mut area = 0.;
        let mut total = 0.;
        for i in 0..28 {
            let v = (i as f32 + 0.5) / 28.;
            let r = radius(v);
            let d = ((h + (1. - v) * 0.928 * c) / (s * r).max(0.00001)).clamp(-1., 1.);
            area += r * r * ((-d).acos() + d * (1. - d * d).sqrt());
            total += r * r;
        }
        area / (std::f32::consts::PI * total)
    };
    let (mut lo, mut hi) = (0., 1.61);
    for _ in 0..12 {
        let a = (lo + hi) * 0.5;
        if fraction(a, -0.387 * a.sin()) > fill {
            lo = a
        } else {
            hi = a
        }
    }
    let angle = show * (lo + hi) * 0.5;
    let axis = UP.lean(angle);
    let down = V(0., 0., -1.).lean(angle);
    let mouth = V(0., -0.387 - 0.132 * pose.open, 1.05 - 0.105 * pose.open).lean(pose.angle);
    let lip = mouth + V(0., 0.74 + 1.86 * (1. - show), 0.29 + 0.58 * (1. - show));
    let rim = lip - down * 0.387;
    let center = |v: f32| rim + axis * ((v - 1.) * 0.928);
    let normal = |u: f32| {
        let (s, c) = (u * TAU).sin_cos();
        down * c + X * s
    };
    let point = |u: f32, v: f32| center(v) + normal(u) * radius(v);
    if ratio > 0.001 {
        let mut h = lip.1;
        if show < 0.999 {
            let (mut low, mut high) = (-1.3, lip.1 - rim.1);
            for _ in 0..10 {
                let m = (low + high) * 0.5;
                if fraction(angle, m) < fill {
                    low = m
                } else {
                    high = m
                }
            }
            h = rim.1 + (low + high) * 0.5;
        }
        // Прямая хорда замыкает затопленную дугу каждого сечения.
        let arc = |v: f32| {
            ((h - center(v).1) / (down.1.min(-0.00001) * radius(v)))
                .clamp(-1., 1.)
                .acos()
        };
        let surface = |u: f32, v: f32| {
            let a = arc(v) * (u * 2. - 1.);
            let n = down * a.cos() + X * a.sin();
            (center(v) + n * radius(v), n)
        };
        sc.patch(46, 27, 1., |sc, u, v| {
            let (p, n) = surface(u, v);
            let c = lerp(base, WHITE, 0.16 * fade(p.1, h - 0.2, h));
            sc.vertex(p, sc.light(c, n, 0.27))
        });
        sc.patch(8, 28, 1., |sc, u, v| {
            let (l, _) = surface(0., v);
            let (r, _) = surface(1., v);
            sc.vertex(
                lerp(l, r, u),
                lerp(base, WHITE, 0.27 + 0.19 * (u * TAU).cos()),
            )
        });
        sc.patch(46, 1, 1., |sc, u, v| {
            let (p, _) = surface(u, 0.);
            let chord = center(0.) + down * (arc(0.).cos() * radius(0.));
            sc.vertex(lerp(chord, p, v), sc.light(base, axis * (-1.), 0.05))
        });
    }
    // Ободки, прозрачные стенки, каустические блики у донышка.
    for band in [0., 1., if g.double { 0.816 } else { 0.047 }] {
        sc.patch(54, 8, 0.83, |sc, u, v| {
            let n = normal(u);
            let (s, c) = (v * TAU).sin_cos();
            let outward = n * c + axis * s;
            let p = point(u, band) + outward * 0.011 + n * 0.012;
            sc.vertex(p, sc.light(ink(0xa6c8cf), outward, 0.91))
        });
    }
    sc.patch(60, 3, 0.205, |sc, u, v| {
        let n = normal(u);
        let edge = 1. - sc.forward.dot(n).abs();
        let c = lerp(ink(0x779fae), WHITE, edge.powi(3));
        sc.vertex(point(u, v) + n * 0.013, sc.light(c, n, 1.35))
    });
    for u in [0.07, 0.30, 0.53, 0.83] {
        sc.tube(
            5,
            |v| {
                (
                    point(u, v) + normal(u) * 0.018,
                    0.005 + 0.003 * (v * 3.1).sin(),
                )
            },
            WHITE,
            0.45,
            0.65,
        );
    }
    // Передняя кромка движется быстрее на свободном падении, а последние
    // капли ещё летят, когда в стакане уже ничего не осталось.
    let first = fade(t, 0.175, 0.251);
    let tail = fade(t, 0.733, 0.803);
    if first > tail {
        let path = |f: f32| {
            let p = tail + (first - tail) * f;
            let fall = p * p;
            let mut at = lerp(lip, mouth, fall)
                + V(
                    0.008 * (34. * p - g.time * 12.).sin(),
                    0.,
                    -0.144 * p * (1. - p),
                );
            at = at + V(0., -0.09, -0.058) * fade(p, 0.9, 1.);
            let r = (0.055 - 0.023 * p + 0.004 * (p * 51. - g.time * 17.).sin())
                * (first - tail).sqrt();
            (at, r)
        };
        sc.tube(32, path, lerp(base, WHITE, 0.14), 0.83, 1.);
        let line_offset = sc.forward - sc.right * 0.44;
        sc.tube(
            35,
            |f| {
                let (p, r) = path(f);
                (p + line_offset * r * 0.94, 0.005)
            },
            WHITE,
            0.68,
            0.66,
        );
        for i in 0..9 {
            let u = (g.time * 1.86 + i as f32 * 0.362).fract();
            let (p, r) = path(u);
            let h = r * 0.29;
            sc.oval(
                p + sc.right * r * (if i % 2 == 0 { 1.35 } else { -1.15 }),
                V(h, h * 1.46, h),
                lerp(base, WHITE, 0.57),
                0.57,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soda::sim::Dose;
    #[test]
    fn head_is_indexed_and_expressions_move_separately() {
        let model = head();
        assert_eq!(model.nodes.len(), 4606);
        assert!(model.faces.iter().flatten().all(|i| *i < model.nodes.len()));
        assert!(
            model
                .nodes
                .iter()
                .any(|v| v.jaw.1 < -0.25 && v.eyelid.1 == 0.)
        );
        assert!(
            model
                .nodes
                .iter()
                .any(|v| v.eyelid.1.abs() > 0.02 && v.jaw.1 == 0.)
        );
    }
    #[test]
    fn manual_camera_is_distinct_and_waits_for_a_press() {
        let mut g = Glass::default();
        g.add(Dose::new(1, false)).unwrap();
        for _ in 0..16 {
            g.animate(0.1);
        }
        g.serve_manual().unwrap();
        let before = frame(&g);
        g.aim_at(0.12, 0., true);
        g.animate(0.11);
        let after = frame(&g);
        assert!(g.hits_mouth() && g.volume < 100.);
        assert!(
            before
                .chunks_exact(4)
                .zip(after.chunks_exact(4))
                .filter(|(l, r)| l != r)
                .count()
                > 1500
        );
        g.aim_at(0.68, 0.61, true);
        g.animate(0.09);
        assert!(g.missed > 0.);
        g.rotate(100., 0.);
        assert_eq!(frame_wide(&g, 1200).len(), 1200 * H * 4);
    }
    #[test]
    fn serving_changes_pose_orbits_and_drains_one_drink() {
        let mut g = Glass::default();
        g.add(Dose::new(2, false)).unwrap();
        for _ in 0..15 {
            g.animate(0.1);
        }
        g.serve().unwrap();
        let start = Pose::at(&g);
        for _ in 0..23 {
            g.animate(0.1);
        }
        assert!(Pose::at(&g).open > start.open + 0.9);
        assert!(g.volume > 35. && g.volume < 65.);
        let first = frame(&g);
        g.rotate(90., 0.);
        let orbit = frame(&g);
        assert_eq!(first.len(), W * H * 4);
        assert!(first.chunks_exact(4).all(|p| p[3] == 255));
        assert!(
            first
                .chunks_exact(4)
                .zip(orbit.chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count()
                > 15000
        );
        let width = 980;
        assert_eq!(frame_wide(&g, width).len(), width * H * 4);
        for _ in 0..25 {
            g.animate(0.1);
        }
        assert!(g.ready() && g.contents.is_empty());
    }
}
