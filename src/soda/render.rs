//! Геометрия стакана и ингредиентов общая для GPU и запасного CPU-пути.
//! На GPU передаём треугольники с параметрами материалов. На CPU остаётся
//! построчная растеризация тех же объектов и оптика из таблицы Lens.
mod hardware;
use super::{
    sim::*,
    stock::{Shape, item},
};
pub(super) use hardware::gpu_frame;
use std::{
    f32::consts::TAU,
    ops::{Add, Mul, Sub},
};

pub const W: usize = 540;
pub const H: usize = 624;
pub(super) const SCALE: f32 = 164.;
#[derive(Clone, Copy, Debug, Default)]
struct V(f32, f32, f32);
impl Add for V {
    type Output = Self;
    fn add(self, v: Self) -> Self {
        Self(self.0 + v.0, self.1 + v.1, self.2 + v.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, v: Self) -> Self {
        Self(self.0 - v.0, self.1 - v.1, self.2 - v.2)
    }
}
impl Mul<f32> for V {
    type Output = Self;
    fn mul(self, f: f32) -> Self {
        Self(self.0 * f, self.1 * f, self.2 * f)
    }
}
impl V {
    fn dot(self, v: Self) -> f32 {
        self.0 * v.0 + self.1 * v.1 + self.2 * v.2
    }
    fn cross(self, v: Self) -> Self {
        V(
            self.1 * v.2 - self.2 * v.1,
            self.2 * v.0 - self.0 * v.2,
            self.0 * v.1 - self.1 * v.0,
        )
    }
    fn unit(self) -> Self {
        self * (1. / self.dot(self).max(0.0000001).sqrt())
    }
    fn mix(self, v: Self, a: f32) -> Self {
        self + (v - self) * a.clamp(0., 1.)
    }
    fn bgra(self) -> [u8; 4] {
        [self.2 as u8, self.1 as u8, self.0 as u8, 255]
    }
    fn rot(self, a: f32, b: f32, c: f32) -> Self {
        let (s, k) = a.sin_cos();
        let x = self.0 * k - self.1 * s;
        let y = self.0 * s + self.1 * k;
        let (s, k) = b.sin_cos();
        let z = y * s + self.2 * k;
        let y = y * k - self.2 * s;
        let (s, k) = c.sin_cos();
        V(x * k + z * s, y, z * k - x * s)
    }
}
const WHITE: V = V(255., 255., 255.);
const CYAN: V = V(116., 240., 247.);
const PINK: V = V(255., 124., 172.);
fn color(v: u32) -> V {
    V((v >> 16) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32)
}
fn bell(x: f32) -> f32 {
    1. / (1. + x * x).powi(2)
}
fn ring(a: f32, r: f32, h: f32) -> V {
    let (s, c) = a.sin_cos();
    V(r * s, h, r * c)
}
#[derive(Clone, Copy, Default)]
struct Point {
    p: V,
    c: V,
    a: f32,
    // Маркер материала и три интерполируемых параметра для cup.wgsl.
    data: [f32; 4],
}
impl Point {
    fn material(mut self, data: [f32; 4]) -> Self {
        self.data = data;
        self
    }
}
struct Frame {
    width: usize,
    pixels: Vec<[u8; 4]>,
    depth: Vec<f32>,
    // Базис ортографической камеры. Координата z направлена к зрителю.
    right: V,
    up: V,
    eye: V,
    write: bool,
    capture: bool,
    scale: f32,
    near: f32,
    // Наличие списка переключает геометрию в режим команды для видеокарты.
    vertices: Option<Vec<super::gpu::Vertex>>,
}
impl Frame {
    fn new(g: &Glass, pixels: Vec<[u8; 4]>, depth: Vec<f32>) -> Self {
        // Сначала наклон сосуда относительно стола, потом поворот камеры.
        // Та же боковая ось используется для плоскости жидкости в симуляции.
        let (s, c) = g.pitch.sin_cos();
        let (st, ct) = g.tilt.sin_cos();
        let x = ring(g.yaw + TAU * 0.25, 1., 0.);
        let y = V(0., 1., 0.);
        let z = ring(g.yaw, 1., 0.);
        let right = x * ct + y * st;
        let vertical = y * ct - x * st;
        let eye = z * c + vertical * s;
        Self {
            width: pixels.len() / H,
            pixels,
            depth,
            right,
            up: vertical * c - z * s,
            eye,
            write: true,
            capture: false,
            scale: SCALE * (1. - 0.175 * st.abs()),
            near: eye.0.atan2(eye.2),
            vertices: None,
        }
    }
    fn project(&self, p: V) -> V {
        let d = p - V(0., 1.33, 0.);
        V(
            self.width as f32 * 0.5 + d.dot(self.right) * self.scale,
            H as f32 * 0.49 - d.dot(self.up) * self.scale,
            d.dot(self.eye),
        )
    }
    fn point(&self, p: V, c: V, a: f32) -> Point {
        Point {
            p: self.project(p),
            c,
            a,
            data: [0.; 4],
        }
    }
    #[inline(always)]
    fn paint(&mut self, i: usize, z: f32, c: V, a: f32) {
        if a <= 0.0001 {
            return;
        }
        if self.write {
            if z < self.depth[i] - 0.0001 {
                return;
            }
            self.depth[i] = z;
        } else if !self.depth.is_empty() && z < self.depth[i] - 0.0001 {
            return;
        }
        let d = &mut self.pixels[i];
        if a >= 0.99999 {
            *d = c.bgra();
            if self.capture {
                d[3] = 0
            }
        } else {
            let trans = d[3];
            *d = unpack(*d).mix(c, a).bgra();
            if self.capture {
                d[3] = ((1. - a) * trans as f32 + 0.5) as u8;
            }
        }
    }
    // Сканируем по строкам. Для тонких бликов, струи и долек это экономит
    // обход пустой части прямоугольника. Верхняя и левая границы включены.
    fn tri(&mut self, mut a: Point, mut b: Point, mut c: Point) {
        if let Some(vertices) = &mut self.vertices {
            vertices.extend([a, b, c].map(super::gpu::Vertex::from));
            return;
        }
        if a.p.1 > b.p.1 {
            std::mem::swap(&mut a, &mut b);
        }
        if b.p.1 > c.p.1 {
            std::mem::swap(&mut b, &mut c);
        }
        if a.p.1 > b.p.1 {
            std::mem::swap(&mut a, &mut b);
        }
        let start = ((a.p.1 + 0.5) as usize).min(H);
        let end = ((c.p.1 + 0.5) as usize).min(H);
        if start >= end {
            return;
        }
        let e = b.p - a.p;
        let f = c.p - a.p;
        let det = e.0 * f.1 - e.1 * f.0;
        if det.abs() < 0.0001 {
            return;
        }
        let k = 1. / det;
        let slope = f.0 / f.1;
        let du = f.1 * k;
        let dv = -e.1 * k;
        let dc = (b.c - a.c) * du + (c.c - a.c) * dv;
        let dz = e.2 * du + f.2 * dv;
        let da = (b.a - a.a) * du + (c.a - a.a) * dv;
        let split = ((b.p.1 + 0.5) as usize).min(H);
        for (lo, hi, p, q) in [(start, split, a.p, b.p), (split, end, b.p, c.p)] {
            if lo >= hi {
                continue;
            }
            let dx = (q.0 - p.0) / (q.1 - p.1);
            for y in lo..hi {
                let py = y as f32 + 0.5;
                let dy = py - a.p.1;
                let left = a.p.0 + dy * slope;
                let right = p.0 + (py - p.1) * dx;
                let x0 = ((left.min(right) + 0.5) as usize).min(self.width);
                let x1 = ((left.max(right) + 0.5) as usize).min(self.width);
                if x0 >= x1 {
                    continue;
                }
                let x = x0 as f32 + 0.5 - a.p.0;
                let u = (x * f.1 - dy * f.0) * k;
                let v = (dy * e.0 - x * e.1) * k;
                let mut z = a.p.2 + e.2 * u + f.2 * v;
                let mut col = a.c + (b.c - a.c) * u + (c.c - a.c) * v;
                let mut alpha = a.a + (b.a - a.a) * u + (c.a - a.a) * v;
                for i in y * self.width + x0..y * self.width + x1 {
                    self.paint(i, z, col, alpha);
                    col = col + dc;
                    z += dz;
                    alpha += da;
                }
            }
        }
    }
    fn strip(&mut self, a: Point, b: Point, c: Point, d: Point) {
        self.tri(a, b, c);
        self.tri(b, d, c)
    }
    // Сферические блики у пузырьков и капель. Центр и радиус — в 3D,
    // поэтому дальние частицы скрываются за льдом и фруктами.
    fn bubble(&mut self, p: V, r: f32, c: V, opacity: f32) {
        let V(cx, cy, z) = self.project(p);
        let size = (r * self.scale).max(0.82);
        if self.vertices.is_some() {
            self.billboard(V(cx, cy, z), (size, size), c, opacity, 5., size);
            return;
        }
        let x0 = (cx - size) as usize;
        let y0 = (cy - size) as usize;
        for y in y0..((cy + size + 1.) as usize).min(H) {
            for x in x0..((cx + size + 1.) as usize).min(self.width) {
                let a = (x as f32 + 0.5 - cx) / size;
                let b = (y as f32 + 0.5 - cy) / size;
                let d = a * a + b * b;
                if d > 1. {
                    continue;
                }
                let spec = bell((a + 0.35) * 4.) * bell((b + 0.41) * 4.);
                let alpha = 0.075 + 0.6 * d * d + spec * 0.8;
                self.paint(
                    y * self.width + x,
                    z,
                    c.mix(WHITE, spec + 0.18),
                    opacity * alpha,
                )
            }
        }
    }
    // Здесь только ободки и утолщённое донышко. Сплошная часть прозрачной
    // стенки вычисляется напрямую на конусе в Studio::prepare.
    // Рефлекторы заданы в системе камеры. При смене угла камера видит
    // другую часть цилиндра, а отражения остаются привязаны к источникам.
    fn wall(&mut self, outer: bool, front: bool) {
        let h = if outer { HEIGHT - 0.33 } else { HEIGHT };
        let base = if outer { -0.115 } else { 0. };
        let offset = if outer { 0.087 } else { 0.032 };
        let thickness = if outer { 0.029 } else { 0.035 };
        let mut last = [Point::default(); 10];
        for i in 0..=104 {
            let a = (i as f32 / 104. - 0.5) * TAU * 0.5;
            let angle = self.near + if front { a } else { TAU * 0.5 - a };
            let edge = (1. - a.cos().abs()).powi(4);
            let broad = bell((a + 0.73) * 8.) + bell((a - 0.88) * 13.);
            let narrow =
                bell((a + 0.955) * 55.) + bell((a - 1.11) * 42.) + 0.6 * bell((a + 0.55) * 66.);
            let spec = 0.56 * edge
                + 0.37 * broad
                + 0.85 * narrow
                + 0.23 * bell((a + 0.32) * 53.)
                + 0.12 * bell((a - 0.54) * 64.);
            let light = V(165., 226., 244.).mix(V(255., 206., 158.), 0.5 + 0.53 * a);
            let lip = light.mix(WHITE, 0.68 + 0.25 * a.cos());
            let low = radius(base) + offset;
            let high = radius(h) + offset;
            let knots = [
                (low - 0.06, base, lip, 0.46 + 0.6 * spec),
                (low, base + 0.028, light, 0.2 + 0.6 * spec),
                (low + 0.008, base + 0.077, WHITE, 0.46 + 0.45 * spec),
                (low + 0.012, base + 0.103, light, 0.05 + 0.30 * spec),
                (
                    radius(h * 0.52) + offset,
                    h * 0.52,
                    light.mix(WHITE, 0.54),
                    0.01 + 0.55 * spec,
                ),
                (high, h - 0.063, WHITE, 0.02 + spec * 0.84),
                (high + 0.006, h - 0.018, light, 0.16 + 0.84 * spec),
                (high, h, lip, 0.75 + 0.5 * spec),
                (high - thickness, h - 0.004, WHITE, 0.23 + 0.58 * spec),
                (high - thickness, h - 0.026, light, 0.44 + 0.42 * spec),
            ];
            let row = knots.map(|(r, y, col, alpha)| {
                self.point(
                    ring(angle, r, y),
                    col,
                    alpha * if outer { 0.78 } else { 1. },
                )
            });
            if i > 0 {
                for j in [1, 2, 3, 6, 7, 8, 9] {
                    self.strip(last[j - 1], row[j - 1], last[j], row[j]);
                }
            }
            last = row;
        }
    }
    fn tube(&mut self, from: V, to: V, r: f32, c: V, alpha: f32) {
        let n = (to - from).unit();
        let u = n
            .cross(if n.1.abs() < 0.95 {
                V(0., 1., 0.)
            } else {
                V(1., 0., 0.)
            })
            .unit();
        let v = n.cross(u);
        let mut prev = [Point::default(); 2];
        for i in 0..=16 {
            let (s, k) = (TAU * i as f32 / 16.).sin_cos();
            let normal = u * s + v * k;
            let light = normal.dot(self.right * (-0.55) + self.eye * 0.835).max(0.);
            let b = c * (0.7 + light * 0.3) + WHITE * (0.62 * light.powi(22));
            let row = [from, to].map(|p| self.point(p + normal * r, b, alpha));
            if i > 0 {
                self.strip(prev[0], prev[1], row[0], row[1])
            }
            prev = row
        }
    }
}

// Цвет хранится отдельно от рецепта. Сироп сильнее окрашивает смесь,
// а сразу после заливки ещё хорошо видны границы отдельных слоёв.
struct Dye {
    mean: V,
    bands: Vec<(f32, V)>,
}
impl Dye {
    fn from(g: &Glass) -> Self {
        let mut sum = V::default();
        let mut mass = 0.;
        let mut ml = 0.;
        let mut bands = vec![];
        for d in &g.contents {
            if d.ml == 0 {
                continue;
            }
            let part = (g.volume - ml).clamp(0., d.ml as f32);
            if part <= 0. {
                break;
            }
            let ink = color(item(d.id).color);
            let weight = if d.id >= 42 { part * 5. } else { part };
            sum = sum + ink * weight;
            mass += weight;
            bands.push(((ml + part * 0.5) / g.volume, ink));
            ml += part
        }
        let mean = if mass > 0. { sum * (1. / mass) } else { CYAN };
        Self { mean, bands }
    }
    fn at(&self, g: &Glass, t: f32) -> V {
        let mut prev: Option<(f32, V)> = None;
        for &(center, col) in &self.bands {
            if t < center {
                let band = if let Some((h, old)) = prev {
                    col.mix(
                        old,
                        (0.5 + (center + h - 2. * t) / (center - h) * 0.82_f32).clamp(0., 1.),
                    )
                } else {
                    col
                };
                return band.mix(self.mean, 0.14 + 0.86 * g.blend);
            }
            prev = Some((center, col))
        }
        prev.map(|(_, v)| v)
            .unwrap_or(self.mean)
            .mix(self.mean, 0.14 + 0.86 * g.blend)
    }
}
impl Frame {
    // Из-за конусности радиус зависит от высоты волны. Ищем одно и то
    // же пересечение на борту и крышке; разная сетка давала щель при наклоне.
    fn rim_height(g: &Glass, u: V) -> f32 {
        let mut y = g.level;
        for _ in 0..4 {
            let r = radius(y);
            y = g.surface(u.0 * r, u.2 * r);
        }
        y
    }
    fn liquid(&mut self, g: &Glass, dye: &Dye) {
        let near = self.near;
        let mut previous = [Point::default(); 19];
        // Вершины мениска совпадают с вершинами поверхности по краям.
        // Смесь частично прозрачна. Лёд и ягоды рисуются раньше жидкости.
        for i in 0..=48 {
            let a = near - TAU * 0.25 + i as f32 * (TAU / 96.);
            let unit = ring(a, 1., 0.);
            let h = Self::rim_height(g, unit);
            let u = (a - near).sin();
            let shine = 0.24 * bell((u + 0.47) * 3.3) + 0.34 * bell((u - 0.58) * 4.5);
            let mut row = [Point::default(); 19];
            for (j, p) in row.iter_mut().enumerate() {
                let t = j as f32 / 18.;
                let y = BOTTOM + t * (h - BOTTOM);
                let mut v = t * (0.78 + 0.22 * t);
                v += 0.038 * (t * 9. + a * 5. + g.time * 1.5).sin() * (1. - g.blend);
                let col = dye.at(g, v);
                if self.vertices.is_some() {
                    *p = self
                        .point(ring(a, radius(y), y), col, 0.94)
                        .material([7., u, t, g.blend]);
                    continue;
                }
                let caustic = bell((t - 0.08) * 11.) * (0.64 + 0.35 * (a * 9. + g.time * 2.).cos());
                let b = 0.48 + 0.47 * t + shine + caustic * 0.39 + 0.13 * u.abs();
                let edge = if j == 18 { 0.20 } else { 0. };
                *p = self.point(
                    ring(a, radius(y), y),
                    col * b + WHITE * (edge + shine * 0.12 + caustic * 0.13),
                    0.59 + 0.26 * (1. - t) + 0.18 * u.abs(),
                );
            }
            if i > 0 {
                for j in 1..row.len() {
                    self.strip(previous[j - 1], row[j - 1], previous[j], row[j])
                }
            }
            previous = row;
        }
        let hue = dye.at(g, 1.);
        let mut last = [Point::default(); 11];
        for i in 0..=96 {
            let a = near - TAU * 0.25 + i as f32 * (TAU / 96.);
            let edge = Self::rim_height(g, ring(a, 1., 0.));
            let mut row = [Point::default(); 11];
            for (j, p) in row.iter_mut().enumerate() {
                let r = j as f32 / 10. * radius(edge);
                let V(x, _, z) = ring(a, r, 0.);
                let y = if j == 10 { edge } else { g.surface(x, z) };
                let normal = V(
                    y - g.surface(x + 0.025, z),
                    0.025,
                    y - g.surface(x, z + 0.025),
                )
                .unit();
                if self.vertices.is_some() {
                    *p = self
                        .point(V(x, y, z), hue, 0.94 * ((y - BOTTOM) * 64.).clamp(0., 1.))
                        .material([
                            8.,
                            normal.dot(self.right),
                            normal.dot(self.eye),
                            j as f32 * 0.1,
                        ]);
                    continue;
                }
                let light = (normal.dot(self.up * 0.97 + self.eye * 0.23) - 0.965) * 19.;
                let gleam = bell((x * 2.7 + z * 0.6 - 0.27 + normal.2 * 4.5) * 2.6);
                let col = hue * 1.08
                    + WHITE
                        * (0.09
                            + 0.12 * light.clamp(0., 1.)
                            + gleam * 0.18
                            + if j == 10 { 0.23 } else { 0. });
                *p = self.point(V(x, y, z), col, 0.60 * ((y - BOTTOM) * 64.).clamp(0., 1.));
            }
            if i > 0 {
                for j in 1..row.len() {
                    self.strip(last[j - 1], row[j - 1], last[j], row[j])
                }
            }
            last = row;
        }
        // Мелкая пена вдоль ободка и растворённый CO2 с разной скоростью
        // подъёма. Фазы детерминированы и не меняют физику твёрдых тел.
        let mut seed = 764;
        self.write = false;
        for i in 0..410 {
            let a = TAU * rng(&mut seed) + g.time * 0.04;
            let t = (rng(&mut seed) + g.time * (0.14 + 0.36 * rng(&mut seed))).fract();
            let s = rng(&mut seed);
            let y = BOTTOM + t * (g.level - BOTTOM);
            if i < 244 {
                if self.vertices.is_some() && (a - near).cos() < 0. {
                    continue;
                }
                let r = radius(y) + 0.003;
                let b = ring(a + 0.026 * (g.time * 3. + t * 7.).sin(), r, y);
                self.bubble(b, 0.003 + s * s * 0.014, WHITE, 0.44 + 0.38 * t);
            } else {
                let r = radius(g.level) * (0.91 + 0.087 * rng(&mut seed));
                let V(x, _, z) = ring(a, r, 0.);
                self.bubble(
                    V(x, g.surface(x, z) + 0.012, z),
                    0.004 + 0.014 * t * t,
                    hue.mix(WHITE, 0.82),
                    0.86,
                )
            }
        }
        self.write = true;
    }
    fn stream(&mut self, g: &Glass, id: usize) {
        let tint = color(item(id).color);
        let point = |u: f32| {
            V(
                -0.2 + 0.04 * (u * 11. + g.time * 9.).sin(),
                g.level + u * (4.4 - g.level),
                0.08 + 0.035 * (u * 8. + g.time * 12.).cos(),
            )
        };
        let radius = if id < 42 { 0.071 } else { 0.039 };
        if self.vertices.is_some() {
            // Сужение шлейфа по ходу движения жидкости к поверхности.
            self.ribbon(|t| point(1. - t), radius * 1.18, tint, g.time);
        } else {
            for i in 0..26 {
                let t = i as f32 / 26.;
                let r = radius * (0.91 + 0.08 * (t * 26. - g.time * 18.).cos() + t * 0.4);
                self.tube(point(t), point(t + 0.041), r, tint, 0.95)
            }
        }
        let mut seed = 54;
        for _ in 0..39 {
            let t = (g.time * 2.5 + rng(&mut seed)).fract();
            let amplitude = rng(&mut seed) * 0.26 + 0.04;
            self.bubble(
                point(0.)
                    + ring(
                        TAU * rng(&mut seed),
                        t * 0.46,
                        t * (1. - t) * 4. * amplitude,
                    ),
                0.01 + amplitude * 0.052,
                tint.mix(WHITE, 0.6),
                0.85,
            )
        }
    }

    // Капельки закреплены на стекле, вращаются вместе с ним. Линза
    // преломляет видимый цвет стенки, под ней тень, над ней блик лампы.
    fn condensation(&mut self, g: &Glass) {
        let mut seed = 65921;
        let outer = if g.double { 0.087 } else { 0.032 };
        let top = if g.double {
            HEIGHT - 0.38
        } else {
            HEIGHT - 0.08
        };
        for i in 0..1270 {
            let a = rng(&mut seed) * TAU;
            let h = 0.11 + (top - 0.11) * rng(&mut seed);
            let scale = rng(&mut seed);
            let wide = rng(&mut seed);
            let side = (a - self.near).cos();
            if side < 0.08 {
                continue;
            }
            let V(x, y, depth) = self.project(ring(a, radius(h) + outer, h));
            let size = 0.54 + scale.powi(6) * if i % 14 == 0 { 3.85 } else { 1.65 };
            let rx = size * (0.46 + 0.54 * side);
            let ry = size * (1. + 0.37 * wide);
            if self.vertices.is_some() {
                self.billboard(V(x, y, depth + 0.008), (rx, ry), WHITE, 0.93, 6., ry);
                continue;
            }
            for j in (y - ry) as usize..((y + ry + 1.) as usize).min(H) {
                let v = (j as f32 + 0.5 - y) / ry;
                for k in (x - rx) as usize..((x + rx + 1.) as usize).min(self.width) {
                    let u = (k as f32 + 0.5 - x) / rx;
                    let d = u * u + v * v;
                    if d > 1. {
                        continue;
                    }
                    let dst = &mut self.pixels[j * self.width + k];
                    let rim = (0.26 + 0.45 * v + 0.08 * u).max(0.) * d;
                    let spec = bell(((u + 0.34).powi(2) + (v + 0.49).powi(2)) * 7.);
                    let shade = 0.14 + 0.53 * d - 0.32 * rim;
                    let pixel = unpack(*dst);
                    let rgb = pixel * (1. - shade)
                        + V(213., 237., 255.) * (0.82 * rim + 0.079)
                        + WHITE * (spec * 0.96);
                    *dst = rgb.bgra();
                }
            }
        }
    }

    fn stirrer(&mut self, g: &Glass, u: f32, v: f32) {
        // Точка хвата лежит внутри ободка. Конец мешалки опущен в
        // напиток: он проходит тот же тест глубины, что лёд и фрукты.
        let axis = ring(g.yaw + TAU * 0.25, 1., 0.);
        let local = axis * u + ring(g.yaw, v, 0.);
        let foot = local * 0.69 + V(0., 0.19, 0.);
        let handle = local * 1.08 + V(0., 3.19, 0.) + axis * 0.13;
        let delta = handle - foot;
        let brass = V(235., 157., 54.);
        self.tube(foot, handle, 0.026, brass, 1.);
        for t in [0.85, 0.87, 0.925, 0.945] {
            self.tube(
                foot + delta * t,
                foot + delta * (t + 0.013),
                0.032,
                V(92., 48., 29.),
                1.,
            );
        }
        let top = handle + V(0., 0.019, 0.);
        self.tube(handle - delta * 0.038, top, 0.049, V(244., 165., 41.), 1.);
        self.bubble(top, 0.062, brass, 1.);
        self.bubble(top + self.eye * 0.056, 0.032, WHITE, 1.);
    }

    fn spray(&mut self, g: &Glass, hue: V) {
        let mut seed = 173924;
        for _ in 0..(g.shake * 85.) as usize {
            let t = (rng(&mut seed) + g.time * 2.35).fract();
            let a = TAU * rng(&mut seed);
            let d = radius(g.level) * (0.48 + 0.49 * rng(&mut seed));
            let V(x, _, z) = ring(a, d, 0.);
            let height = g.surface(x, z) + g.shake * (0.6 + rng(&mut seed) * 1.95) * t * (1. - t);
            let pos = ring(a, d * (1. + 0.19 * t), height);
            self.bubble(
                pos,
                0.005 + 0.025 * rng(&mut seed),
                hue.mix(WHITE, 0.7),
                0.89,
            );
        }
    }

    // Лужа лежит на столе, не поворачивается вместе со стаканом и
    // не меняет цвет от нового сиропа, пока тот не перельётся через край.
    fn puddle(&mut self, g: &Glass, tint: V) {
        let side = g.spill_side.signum();
        let size = 12. + g.puddle.sqrt() * 11.3;
        let (s, c) = (g.yaw - g.puddle_yaw).sin_cos();
        let anchor = side * (211. - size * 0.18);
        let x0 = self.width as f32 * 0.5 + anchor * c - 12. * s;
        let ground = counter_edge(g.pitch) + FASCIA;
        let y0 = floor_center(g.pitch) + 2. * side * s;
        let ry = (size * 0.145).min((H as f32 - ground) * 0.44);
        for y in ((y0 - ry * 1.24).max(ground)) as usize..((y0 + ry * 1.24) as usize).min(H) {
            let v = (y as f32 - y0) / ry;
            for x in (x0 - size * 1.24) as usize..((x0 + size * 1.24) as usize).min(self.width) {
                let u = (x as f32 - x0) / size;
                let (dx, dy) = (u * c + v * s, v * c - u * s);
                let r2 = dx * dx + dy * dy;
                if r2 > 1.36 {
                    continue;
                }
                let edge = r2
                    + 0.105 * (dx * 7. + dy * 2.).sin()
                    + 0.075 * (dy * 7. - dx * 4.).sin()
                    + 0.038 * (dx * 13. + dy * 6.).cos();
                if edge > 1.04 {
                    continue;
                }
                let rim = bell((edge - 0.98) * 31.);
                let ray = bell((dx + dy * 0.19 - 0.5) * 11.) + 0.52 * bell((dx + 0.56) * 29.);
                let col = tint * (0.72 + 0.29 * r2)
                    + WHITE * (0.035 + 0.38 * ray + rim * (0.18 + 0.29 * dy.abs()));
                let idx = y * self.width + x;
                let old = unpack(self.pixels[idx]);
                self.pixels[idx] = old.mix(col, 0.76 * (1.04 - edge).min(0.06) / 0.06).bgra();
            }
        }
        let mut seed = 542;
        for _ in 0..24 {
            let a = rng(&mut seed) * TAU;
            let r = 1.07 + 0.33 * rng(&mut seed);
            let x = x0 + r * (a + g.yaw - g.puddle_yaw).cos() * size;
            let y = y0 + r * (a + g.yaw - g.puddle_yaw).sin() * ry;
            let z = 0.1 + rng(&mut seed) * 0.9;
            for j in ((y - 3.).max(ground)) as usize..((y + 3.) as usize).min(H) {
                for k in (x - 4.) as usize..((x + 4.) as usize).min(self.width) {
                    let d = (k as f32 - x).powi(2) + 3. * (j as f32 - y).powi(2);
                    if d < 14. * z * z {
                        let c = tint * (0.65 + 0.17 * z) + WHITE * (0.6 * bell(d));
                        self.pixels[j * self.width + k] = c.bgra();
                    }
                }
            }
        }
    }

    // Рисуем непрерывный шлейф вдоль пространственной траектории. Для
    // каждого сечения боковой базис перпендикулярен направлению скорости.
    // Соседние полоски используют общую кромку, без стыков между цилиндрами.
    fn ribbon(&mut self, path: impl Fn(f32) -> V, width: f32, ink: V, time: f32) {
        let mut last = [Point::default(); 8];
        for i in 0..=40 {
            let t = i as f32 / 40.;
            let p = path(t);
            let d = path((t + 0.013).min(1.)) - path((t - 0.013).max(0.));
            let cross = (self.right * d.dot(self.up) - self.up * d.dot(self.right)).unit();
            let phase = (time * 21. - t * 22.).sin();
            let size =
                width * (1.12 - 0.54 * t + 0.13 * phase + 0.06 * (time * 30. - t * 44.).cos());
            let mut row = [Point::default(); 8];
            for (j, (u, k, shine, a)) in [
                (-1., 0.46, 0.12, 0.56),
                (-0.88, 0.84, 0.55, 0.88),
                (-0.66, 0.61, 0.02, 0.78),
                (-0.35, 0.79, 0.04, 0.61),
                (0.12, 1.08, 0.05, 0.67),
                (0.52, 1.12, 0.56, 0.92),
                (0.72, 0.76, 0.11, 0.78),
                (1., 0.55, 0.14, 0.37),
            ]
            .into_iter()
            .enumerate()
            {
                let pos = p + cross * (u * size) + self.eye * ((1. - u * u) * size);
                row[j] = self.point(pos, ink * k + WHITE * (shine * (0.78 + 0.22 * phase)), a);
                if self.vertices.is_some() {
                    row[j] = self.point(pos, ink, a).material([11., u, t, phase]);
                }
                if i > 0 && j > 0 {
                    self.strip(last[j - 1], last[j], row[j - 1], row[j]);
                }
            }
            last = row;
        }
    }

    fn overflow(&mut self, g: &Glass, tint: V) {
        let sign = g.spill_side.signum();
        let flow = g.spill;
        let side = ring(g.yaw + TAU * 0.25, sign, 0.);
        let toward = ring(g.yaw, 1., 0.);
        let lip = side * 0.953 + toward * 0.155 + V(0., HEIGHT - 0.009, 0.);
        let rim = lip + side * 0.078 + V(0., 0.019, 0.);
        // Вертикаль в мировых координатах не зависит от наклона стакана.
        let down = (self.up * g.pitch.cos() + self.eye * g.pitch.sin()) * (-1.);
        let distance = (floor_center(g.pitch) - self.project(rim).1) / (self.scale * g.pitch.cos());
        let outward = self.right * sign;
        let source = side * 0.89 + toward * 0.155;
        let level = if g.volume > 1. {
            g.surface(source.0, source.2).max(HEIGHT - 0.32)
        } else {
            HEIGHT
        };
        let curve = |t: f32| {
            if t < 0.10 {
                return (source + V(0., level - 0.025, 0.)).mix(rim - side * 0.13, t * 10.);
            }
            let t = (t - 0.10) * (1. / 0.90);
            let wave = (g.time * 11. - t * 19.).sin() * 0.017;
            rim + down * (distance * t * t)
                + outward * (0.104 * t + wave * t)
                + toward * (0.041 * t * (11. * t + g.time * 7.).sin())
                - side * (0.13 * (-t * 27.).exp())
        };
        let width = (0.017 + 0.057 * flow) * flow.sqrt();
        let dye = tint.mix(WHITE, 0.13);
        self.ribbon(curve, width, dye, g.time);
        if g.tilt.abs() < 0.46 {
            // Часть напитка удерживается поверхностным натяжением на стенке.
            let coating = |t: f32| {
                let h = HEIGHT * (1. - t);
                let r = radius(h)
                    + if g.double && h < HEIGHT - 0.33 {
                        0.090
                    } else {
                        0.035
                    };
                let q = 0.16 + 0.32 * t + 0.04 * (14. * t + g.time * 3.).sin();
                side * (r * q.cos()) + toward * (r * q.sin()) + V(0., h, 0.)
            };
            self.ribbon(coating, width * (0.81 - 1.6 * g.tilt.abs()), dye, g.time);
        }
        let mut seed = 874;
        for i in 0..52 {
            let t = (rng(&mut seed) + g.time * (1.8 + rng(&mut seed))).fract();
            let a = TAU * rng(&mut seed);
            let d = (0.08 + 0.21 * rng(&mut seed)) * flow;
            let point = if i < 31 {
                curve(1.) + (self.right * a.cos() + toward * a.sin()) * (t * d * 1.6)
                    - down * (d * t * (1. - t) * 3.25)
            } else {
                curve(t) + (self.right * a.cos() + toward * a.sin()) * (t * d * 0.68)
            };
            self.bubble(
                point,
                (0.009 + rng(&mut seed) * 0.026) * flow.sqrt(),
                dye.mix(WHITE, 0.54),
                0.96,
            );
        }
    }

    fn sparkle(&mut self, g: &Glass) {
        let t = 1. - g.flare;
        let mut seed = 509;
        for _ in 0..55 {
            let angle = TAU * rng(&mut seed);
            let y = HEIGHT + t * (1.9 + rng(&mut seed) * 2.) - 5. * t * t;
            let p = ring(angle, 0.3 + t * (1. + rng(&mut seed) * 2.1), y);
            let c = [CYAN, PINK, WHITE, V(255., 204., 98.)][(rng(&mut seed) * 4.) as usize];
            self.tube(
                p,
                p + ring(angle + t * 12., 0.059, 0.056),
                0.014,
                c,
                g.flare.sqrt(),
            )
        }
    }
    fn object(&mut self, b: &Body) {
        use Shape::*;
        let base = V(b.x, b.y, b.z);
        let hue = color(b.tint);
        let shape = item(b.id).shape;
        let r = b.r;
        let angle = b.angle;
        match shape {
            Ice | Shard | Cube | Crystal | Rainbow => {
                // Касательные и нормали шести граней образуют ориентацию
                // кубика. Слегка скругляем рёбра через проекцию на фаску.
                let ice = matches!(shape, Ice | Shard | Crystal);
                let transform = |p: V| p.rot(angle * 0.9, 0.65 + angle * 0.31, angle * 1.4);
                for n in [
                    V(1., 0., 0.),
                    V(-1., 0., 0.),
                    V(0., 1., 0.),
                    V(0., -1., 0.),
                    V(0., 0., 1.),
                    V(0., 0., -1.),
                ] {
                    let u = if n.1 == 0. {
                        V(0., 1., 0.)
                    } else {
                        V(1., 0., 0.)
                    };
                    let v = n.cross(u);
                    let normal = transform(n);
                    if normal.dot(self.eye) < -0.08 {
                        continue;
                    }
                    let alpha = if ice { 0.44 } else { 0.98 };
                    let glow = ((normal.dot(self.right * (-0.55) + self.up * 0.8) + 1.) * 0.5)
                        .clamp(0., 1.);
                    let c = if ice {
                        hue.mix(V(16., 55., 91.), 0.91 - glow * 0.78)
                    } else {
                        hue * (0.62 + 0.46 * glow)
                    };
                    let mut last = [Point::default(); 6];
                    for j in 0..6 {
                        let grid = [-1_f32, -0.93, -0.79, 0.79, 0.93, 1.];
                        let mut row = [Point::default(); 6];
                        for k in 0..6 {
                            let edge = grid[k].abs().max(grid[j].abs());
                            let p = n + u * grid[k] + v * grid[j];
                            let p = p * (1. - (edge - 0.79).max(0.) * 0.34);
                            let scale = if shape == Shard { 0.48 } else { 1. };
                            let facet = if ice {
                                c * (0.93 + 0.19 * grid[k] - 0.23 * grid[j])
                                    + WHITE * (0.08 + 0.07 * grid[j])
                            } else {
                                c
                            };
                            let col = facet.mix(
                                WHITE,
                                if edge > 0.9 {
                                    if ice { 0.3 + 0.64 * glow } else { 0.19 }
                                } else {
                                    0.04
                                },
                            );
                            row[k] = self.point(
                                base + transform(V(p.0, p.1 * scale, p.2)) * (r * 0.8),
                                col,
                                alpha + if edge > 0.9 { 0.32 } else { 0. },
                            );
                        }
                        if j > 0 {
                            for k in 1..row.len() {
                                self.strip(last[k - 1], row[k - 1], last[k], row[k])
                            }
                        }
                        last = row;
                    }
                    if ice {
                        let mut seed = (b.tint ^ b.id as u32)
                            .wrapping_add((n.0 * 8. + n.1 * 4. + n.2 + 16.) as u32);
                        for _ in 0..12 {
                            let t = (rng(&mut seed) - 0.5) * 1.45;
                            let z = (rng(&mut seed) - 0.5) * 1.46;
                            self.bubble(
                                base + transform(n + u * t + v * z) * (r * 0.81),
                                r * (0.013 + 0.039 * rng(&mut seed)),
                                WHITE,
                                0.64,
                            );
                        }
                    }
                }
            }
            Citrus | Kiwi | Star | Heart | Leaf => {
                // Ломтики имеют толщину и рисунок на обеих сторонах.
                let leaf = shape == Leaf;
                let rot = |p: V| {
                    p.rot(
                        angle * 0.7,
                        if leaf {
                            1.15
                        } else {
                            0.77 + 0.19 * angle.cos()
                        },
                        0.86 * angle.sin(),
                    )
                };
                let size = |a: f32| match shape {
                    Star => 0.76 + 0.22 * (5. * a).cos(),
                    Heart => 0.77 - 0.14 * (a * 2.).cos() - 0.15 * (a * 3.).cos(),
                    _ => 1.,
                };
                let at = |a: f32, t: f32, z: f32| {
                    let (s, c) = a.sin_cos();
                    let f = size(a) * t;
                    base + rot(V(
                        s * f * if leaf { 0.49 } else { 1. },
                        c * f,
                        z + if leaf { 0.4 * f * f } else { 0. },
                    )) * r
                };
                let h = if leaf { 0.038 } else { 0.105 };
                let mut prev = [Point::default(); 2];
                for i in 0..=60 {
                    let a = i as f32 * TAU / 60.;
                    let col = hue * (0.6 + 0.21 * a.cos() + 0.08 * (i % 3) as f32);
                    let row = [-h, h].map(|z| self.point(at(a, 1., z), col, 1.));
                    if i > 0 {
                        self.strip(prev[0], prev[1], row[0], row[1])
                    }
                    prev = row;
                }
                let shown = if rot(V(0., 0., 1.)).dot(self.eye) > 0. {
                    h
                } else {
                    -h
                };
                for face in [shown] {
                    for i in 0..60 {
                        let a = i as f32 * TAU / 60.;
                        let next = a + TAU / 60.;
                        let inner = hue.mix(WHITE, 0.04 + 0.22 * (i % 6) as f32 / 6.);
                        let pale = hue.mix(WHITE, 0.68);
                        let mut old = [Point::default(); 2];
                        for (it, (t, col)) in [
                            (0., pale),
                            (0.135, pale),
                            (0.16, inner),
                            (0.8, inner),
                            (0.84, pale),
                            (0.92, pale),
                            (0.94, hue),
                            (1., hue),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let color = match shape {
                                Citrus if i % 6 == 0 && t < 0.92 => pale,
                                Kiwi if i % 3 == 1 && (0.15..0.8).contains(&t) => V(63., 79., 27.),
                                Leaf if i % 30 == 0 => hue.mix(WHITE, 0.44),
                                Leaf => hue * (0.69 + 0.19 * (8. * a).sin() + 0.16 * a.cos()),
                                _ => col,
                            };
                            let row = [a, next].map(|q| self.point(at(q, t, face), color, 1.));
                            if it > 0 {
                                self.strip(old[0], old[1], row[0], row[1])
                            }
                            old = row
                        }
                    }
                }

                if shape == Citrus || shape == Kiwi {
                    let mut seed = 1084;
                    for _ in 0..130 {
                        let a = TAU * rng(&mut seed);
                        let t = 0.24 + 0.58 * rng(&mut seed);
                        let spot = at(a, t, shown * 1.018);
                        self.bubble(
                            spot,
                            0.003 + 0.011 * rng(&mut seed),
                            hue.mix(WHITE, 0.78),
                            0.46,
                        );
                    }
                }
            }
            _ => {
                let mut last = [Point::default(); 11];
                for i in 0..=16 {
                    let a = i as f32 * TAU / 16.;
                    let mut row = [Point::default(); 11];
                    for (j, p) in row.iter_mut().enumerate() {
                        let (s, c) = ((j as f32 / 10. - 0.5) * TAU * 0.5).sin_cos();
                        let normal = ring(a, c, s);
                        let mut point = normal;
                        if shape == Berry {
                            point.1 *= 1.14;
                            point.0 *= 0.86 + s * 0.23;
                            point.2 *= 0.86 + s * 0.23
                        }
                        if shape == Bean {
                            point.1 *= 0.65;
                            point.2 *= 0.81
                        }
                        if shape == Puff {
                            point.1 *= 1.17
                        }
                        let spec = normal
                            .dot(self.right * (-0.48) + self.up * 0.55 + self.eye * 0.68)
                            .max(0.);
                        let col =
                            hue * (0.49 + 0.56 * spec + 0.2 * s) + WHITE * (spec.powi(34) * 0.78);
                        *p = self.point(base + point * r, col, 1.);
                    }
                    if i > 0 {
                        for j in 1..row.len() {
                            self.strip(last[j - 1], row[j - 1], last[j], row[j])
                        }
                    }
                    last = row
                }

                if shape == Berry && b.id == 90 {
                    // Семена привязаны к кожице, а не к экрану.
                    for i in 0..75 {
                        let y = i as f32 * (1.76 / 75.) - 0.88;
                        let a = angle + i as f32 * 2.39996;
                        let n = ring(a, (1. - y * y).sqrt(), y);
                        if n.dot(self.eye) < 0.23 {
                            continue;
                        }
                        let p = V(n.0 * (0.86 + 0.23 * y), 1.14 * y, n.2 * (0.86 + 0.23 * y));
                        self.bubble(base + p * (r * 1.024), 0.0075, V(255., 204., 98.), 0.96);
                    }
                }

                if matches!(shape, Berry | Cherry) {
                    for i in 0..5 {
                        let a = angle + i as f32 * TAU * 0.2;
                        let p = base + ring(a, r * 0.48, r * 0.93);
                        self.tube(
                            base + V(0., r * 1.17, 0.),
                            p,
                            r * 0.14,
                            V(84., 198., 43.),
                            1.,
                        )
                    }
                    if shape == Cherry {
                        self.tube(
                            base + V(0., r, 0.),
                            base + ring(angle, r * 0.74, r * 2.),
                            r * 0.065,
                            V(142., 209., 54.),
                            1.,
                        )
                    }
                }
            }
        }
    }
}

// Свет и координаты текстуры не зависят от ингредиентов. Бесшовный
// рисунок дубовых досок с сучками вычисляем один раз на все окна.
pub(super) fn oak() -> &'static [u8] {
    static TILE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    TILE.get_or_init(|| {
        let mut tile = Vec::with_capacity(512 * 512);
        let mut seed = 98311;
        for v in 0..512 {
            let board = v / 64;
            let y = (v % 64) as f32;
            let axis = board as f32 * 2.39;
            let base = 121. + 15. * axis.cos() + 6. * (rng(&mut seed) - 0.5);
            for u in 0..512 {
                let x = u as f32 * (TAU / 512.);
                let knot = bell(((x + axis).sin() * 3.8).abs())
                    * bell((y - 28. - 11. * axis.sin()) * 0.093);
                let grain =
                    y + 3.1 * (x + axis).sin() + 0.95 * (3. * x + y * 0.084).cos() + 6. * knot;
                let wave = 7. * (grain * 1.72).sin()
                    + 3. * (grain * 3.2).sin()
                    + 9. * (grain * 0.25).cos();
                let cut = if y < 1. {
                    -48.
                } else if y < 2. {
                    11.
                } else {
                    0.
                };
                let value = base + wave + cut - 29. * knot + 9. * (rng(&mut seed) - 0.5);
                tile.push(value as u8);
            }
        }
        tile
    })
}

// Луч камеры через каждый пиксель пересекает горизонтальную плоскость
// столешницы. Координаты пересечения поворачиваем в систему ресторана:
// стыки, блики лака и текстура не скользят вслед за зрителем.

pub(super) fn counter_edge(pitch: f32) -> f32 {
    let (s, c) = pitch.sin_cos();
    H as f32 * 0.49 + SCALE * (1.445 * c + 0.73 * s) + 6.
}
pub(super) const FASCIA: f32 = 22.;
fn floor_center(pitch: f32) -> f32 {
    (counter_edge(pitch) + FASCIA + H as f32) * 0.5
}
fn room(yaw: f32, pitch: f32, width: usize) -> Vec<[u8; 4]> {
    let source = if width == W {
        super::restaurant::background(yaw, pitch)
    } else {
        super::restaurant::background_wide(yaw, pitch, width)
    };
    let mut image = source.as_chunks::<4>().0.to_vec();
    let texture = oak();
    let (sn, cs) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let focus = 306.;
    let horizon = H as f32 * 0.49 - focus * sp / cp;
    let floor = H as f32 * 0.49 + 1.445 * cp * SCALE;
    let radius = 430.;
    let light: Vec<V> = (0..width)
        .map(|x| {
            let u = (x as f32 - width as f32 * 0.5) / W as f32;
            let amber = bell((u + 0.33 + sn * 0.38) * 6.);
            let blue = bell((u - 0.36 + sn * 0.22) * 6.);
            V(0.52, 0.305, 0.188) + V(0.31, 0.19, 0.067) * amber + V(0.057, 0.19, 0.285) * blue
        })
        .collect();
    let edge_y = (focus * floor + radius * cp * horizon) / (focus + radius * cp);
    for y in edge_y as usize..H {
        let distance = (y as f32 - horizon).max(1.);
        let scale = (floor - horizon) / distance;
        let depth = (y as f32 - floor) * focus / (distance * cp);
        let reach = (radius * radius - depth * depth).max(0.).sqrt() / scale;
        let pole = width as f32 * 0.5;
        let lo = (pole - reach) as usize;
        let hi = ((pole + reach) as usize).min(width);
        let shift = (depth * sn * 0.72 + 2048.) * 65536.;
        let stride_u = (cs * scale * 0.72 * 65536.) as i32;
        let stride_v = (-sn * scale * 0.69 * 65536.) as i32;
        let mut u = shift as i32 + stride_u * (lo as i32 - pole as i32);
        let mut v =
            ((depth * cs * 0.69 + 2156.) * 65536.) as i32 + stride_v * (lo as i32 - pole as i32);
        for x in lo..hi {
            let grain = texture[(((v >> 16) & 511) * 512 + ((u >> 16) & 511)) as usize] as f32;
            u += stride_u;
            v += stride_v;
            let dx = (x as f32 - pole) * scale;
            let r2 = dx * dx + depth * depth;
            let pixel = if r2 > 425. * 425. {
                V(151., 96., 48.)
            } else if r2 > 414. * 414. {
                V(40., 22., 14.)
            } else if r2 > 410. * 410. {
                V(122., 76., 39.)
            } else {
                light[x] * grain + V(8., 6., 5.)
            };
            image[y * width + x] = pixel.bgra();
        }
    }
    // Передняя стенка отделяет поверхность стойки от пола. Для досок
    // пола используем другую высоту плоскости и те же мировые оси.
    let edge = counter_edge(pitch);
    let half = width as f32 * 0.5;
    for y in (edge - 12.) as usize..H {
        let d = y as f32 - edge;
        let z = 314. + (d - FASCIA) * 2.65;
        for x in 0..width {
            let lateral = x as f32 - half;
            let u = lateral * cs + z * sn;
            let v = z * cs - lateral * sn;
            let board = texture[(((v as i32 & 511) * 512) + (u as i32 & 511)) as usize] as f32;
            let t = d + (lateral * 0.012).powi(2).min(12.);
            let px = if t >= FASCIA || lateral.abs() > radius + 68. {
                let shadow = (0.44 + 0.56 * ((t - FASCIA) / 14.).clamp(0., 1.)).min(1.);
                (V(0.39, 0.28, 0.245) + light[x] * 0.26) * (board * shadow)
            } else if t >= FASCIA - 3. {
                V(15., 10., 11.)
            } else if t >= 6. {
                let groove = (lateral + sn * 228.).rem_euclid(15.);
                let intensity = if groove < 1.6 { 0.42 } else { 1. };
                V(41., 22., 17.) * intensity + light[x] * (board * 0.08)
            } else if t >= 3. {
                V(58., 34., 17.)
            } else if t >= 1. {
                V(204., 139., 74.)
            } else if t >= 0. {
                V(242., 187., 106.)
            } else {
                continue;
            };
            image[y * width + x] = px.bgra();
        }
    }
    image
}

// Одна очередь заданий и один результат. Пока отдельный поток проецирует
// дальнюю сцену, основной готовит оптику и геометрию стакана. Запросы
// посылаются только на новый ракурс. Закрытие окна освобождает оба канала.
struct RoomWorker {
    request: std::sync::mpsc::SyncSender<(f32, f32, usize)>,
    ready: std::sync::mpsc::Receiver<Vec<[u8; 4]>>,
}
impl RoomWorker {
    fn new() -> Option<Self> {
        let (request, input) = std::sync::mpsc::sync_channel(1);
        let (output, ready) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("teleGaz-restaurant".into())
            .spawn(move || {
                while let Ok((yaw, pitch, width)) = input.recv() {
                    if output.send(room(yaw, pitch, width)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { request, ready })
    }
}

#[derive(Clone, Copy)]
struct Lens {
    light: [u8; 4],
    far: [u8; 4],
    bend: f32,
}
impl Lens {
    fn new(index: usize) -> Self {
        let u = (index as f32 - 512.) / 512.;
        let a = u.asin();
        let edge = 1. - (1. - u * u).sqrt();
        let broad = bell((a + 0.79) * 7.) + bell((a - 0.86) * 12.);
        let stripe =
            bell((a + 1.052) * 52.) + bell((a - 1.03) * 48.) + 0.54 * bell((a + 0.58) * 78.);
        let spec =
            0.36 * edge.powi(3) + 0.3 * broad + 0.63 * stripe + 0.17 * bell((a + 0.33) * 65.);
        let tint = V(195., 234., 255.).mix(V(255., 224., 174.), 0.5 + 0.58 * u);
        let shade = 0.47 * bell((a + 1.22) * 24.) + 0.2 * bell((a - 0.97) * 22.);
        let filter = |intensity: f32, dark: f32| {
            let mut p = (tint * intensity).bgra();
            p[3] = (255. * (1. - intensity - dark)) as u8;
            p
        };
        Self {
            light: filter(spec + 0.025, shade),
            far: filter(spec * 0.23 + 0.045, 0.22 * edge + 0.07),
            bend: -u * (13. + 179. * u.powi(4)),
        }
    }
}
#[inline(always)]
fn over(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    // Сумма блика и проходящего света иногда превышает 255. Насыщаем
    // каждый канал отдельно, иначе переполнение переходит в соседний цвет.
    let t = src[3] as u16;
    let mut out = src;
    for k in 0..3 {
        out[k] = out[k].saturating_add(((dst[k] as u16 * t + 127) >> 8) as u8);
    }
    out[3] = 255;
    out
}

// Отдельные уровни кадра живут ровно столько, сколько поток рендера.
// Поворот вокруг оси не меняет силуэт осесимметричного стакана.
struct Studio {
    tilt: f32,
    lenses: [Lens; 1024],
    cafe: Vec<[u8; 4]>,
    waiter: Option<RoomWorker>,
    yaw: f32,
    // В самом широком кадре меньше миллиона пикселей. Для индекса
    // преломлённого луча хватает 32 бит и на x64, и на ARM64.
    source: Vec<u32>,
    settled: Option<(f32, f32, f32, u32)>,
    rear: Vec<[u8; 4]>,
    back: Vec<[u8; 4]>,
    front: Vec<[u8; 4]>,
    depth: Vec<f32>,
    pitch: f32,
    double: bool,
}
impl Studio {
    fn new() -> Self {
        Self {
            tilt: 0.,
            lenses: std::array::from_fn(Lens::new),
            cafe: Vec::new(),
            waiter: RoomWorker::new(),
            yaw: f32::NAN,
            source: vec![0; W * H],
            settled: None,
            rear: vec![[0, 0, 0, 255]; W * H],
            back: vec![[0, 0, 0, 255]; W * H],
            front: Vec::new(),
            depth: vec![-10.; W * H],
            pitch: -1.,
            double: false,
        }
    }

    fn prepare(&mut self, g: &Glass, width: usize) {
        self.pitch = g.pitch;
        self.tilt = g.tilt;
        self.double = g.double;
        let mut f = Frame::new(g, std::mem::take(&mut self.rear), Vec::new());
        f.pixels.fill([0, 0, 0, 255]);
        f.capture = true;
        for (i, p) in self.source.iter_mut().enumerate() {
            *p = i as u32;
        }
        f.write = false;
        let (s, c) = g.pitch.sin_cos();
        let floor = H as f32 * 0.49 + (1.33 + if g.double { 0.115 } else { 0. }) * c * SCALE;
        let height = (SCALE * s).max(28.);
        let center = width as f32 * 0.5;
        let shade_x = center - 1.27 * f.scale * f.right.1;
        for y in (floor - height * 1.28) as usize..((floor + height * 1.28) as usize).min(H) {
            let v = (y as f32 - floor) / height;
            for x in (shade_x - 196.) as usize..((shade_x + 196.) as usize).min(width) {
                let dx = (x as f32 - shade_x) * (1. / 155.);
                let i = y * width + x;
                let r2 = dx * dx + v * v;
                if r2 < 1.6 {
                    let shade = 0.8 * bell(r2 * 0.95) + 0.26 * bell((r2 - 0.57) * 12.);
                    let caustic = bell((r2 - 0.73) * 8.) * (0.5 + 0.5 * dx);
                    let mut filter = (V(61., 47., 29.) * caustic).bgra();
                    filter[3] = (255.
                        * (1. - shade * ((1.6 - r2) * 2.8).min(1.) * (1. - 0.42 * g.tilt.abs())))
                        as u8;
                    f.pixels[i] = filter;
                }
            }
        }
        // Луч в пространстве конуса. Находим обе точки пересечения и
        // проверяем, попали ли они выше дна и ниже кромки. Таблица Fresnel
        // хранит ширину витринных бликов для 1024 направлений взгляда.
        let sine = f.eye.1;
        let cosine = (1. - sine * sine).sqrt();
        let tangent = sine / cosine;
        let axis_x = f.right.1 / cosine;
        let axis_y = f.up.1 / cosine;
        let mut front = std::mem::take(&mut self.front);
        front.resize(width * H, [0, 0, 0, 255]);
        front.fill([0, 0, 0, 255]);
        let k = 1. / f.scale;
        let near = 0.096 * tangent;
        let factor = 1. - near * near;
        let margin = if g.double { 0.087 } else { 0.032 };
        let lower = if g.double { -0.115 } else { 0. };
        let upper = if g.double { HEIGHT - 0.33 } else { HEIGHT };

        for y in 0..H {
            let dy = (y as f32 - H as f32 * 0.49) * k;
            let row = y * width;
            for x in (width - W) / 2..(width + W) / 2 {
                let dx = (x as f32 - center) * k;
                let u = dx * axis_y + dy * axis_x;
                let h = 1.33 + (dx * axis_x - dy * axis_y) / cosine;
                let q = radius(h) + margin;
                let delta = q * q - factor * u * u;
                if delta < 0. {
                    continue;
                }
                let z = delta.sqrt();
                let up = h + (q * near + z) * tangent / factor;
                let down = h + (q * near - z) * tangent / factor;
                let inner = if g.double && (up > upper || down > upper) {
                    let q = q - 0.055;
                    let delta = q * q - factor * u * u;
                    if delta >= 0. {
                        let z = delta.sqrt();
                        let top = h + (q * near + z) * tangent / factor;
                        let bottom = h + (q * near - z) * tangent / factor;
                        (
                            (0.0..HEIGHT).contains(&top),
                            (0.0..HEIGHT).contains(&bottom),
                        )
                    } else {
                        (false, false)
                    }
                } else {
                    (false, false)
                };
                let front_hit = (up < upper && up >= lower) || inner.0;
                let back_hit = (down < upper && down >= lower) || inner.1;
                if !front_hit && !back_hit {
                    continue;
                }
                let i = row + x;
                let j = (((u / q) * 511. + 512.) as usize).min(1023);
                let lens = self.lenses[j];
                if front_hit {
                    front[i] = lens.light;
                }
                if back_hit {
                    let xx = (x as f32 + lens.bend * axis_y) as usize;
                    let yy = (y as f32 + lens.bend * axis_x + 7.) as usize;
                    self.source[i] = (yy.min(H - 1) * width + xx.min(width - 1)) as u32;
                    f.pixels[i] = lens.far;
                }
            }
        }
        if g.double {
            f.wall(true, false);
        }
        f.wall(false, false);
        self.rear = std::mem::replace(&mut f.pixels, front);
        f.capture = true;
        f.wall(false, true);
        if g.double {
            f.wall(true, true);
        }
        self.front = f.pixels;
    }

    fn render(&mut self, g: &Glass, width: usize) -> Vec<u8> {
        let resized = self.depth.len() != width * H;
        if resized {
            self.rear.resize(width * H, [0, 0, 0, 255]);
            self.source.resize(width * H, 0);
            self.back.resize(width * H, [0, 0, 0, 255]);
            self.depth.resize(width * H, -10.);
        }
        let view_changed = resized || self.pitch != g.pitch || self.yaw != g.yaw;
        let glass_changed =
            resized || self.tilt != g.tilt || self.pitch != g.pitch || self.double != g.double;
        let waiting = view_changed
            && self
                .waiter
                .as_ref()
                .is_some_and(|w| w.request.send((g.yaw, g.pitch, width)).is_ok());
        if glass_changed {
            self.prepare(g, width);
        }
        let dye = Dye::from(g);
        let spilled = if g.puddle_color != 0 {
            color(g.puddle_color)
        } else {
            dye.mean
        };
        // После остановки струи контур лужи больше не меняется. Рисуем
        // её один раз на фоне и убираем из кэша перед следующей заливкой.
        let settled = (g.puddle > 0. && g.spill == 0.).then_some((
            g.puddle,
            g.puddle_yaw,
            g.spill_side,
            g.puddle_color,
        ));
        // Динамику рисуем на прозрачном слое параллельно с интерьером.
        // Альфа в этом буфере, как и для стенок, равна пропусканию света.
        self.depth.fill(-10.);
        let mut scene = Frame::new(
            g,
            vec![[0, 0, 0, 255]; width * H],
            std::mem::take(&mut self.depth),
        );
        scene.capture = true;
        for b in &g.bodies {
            scene.object(b)
        }
        if let Some((u, v)) = g.stick {
            scene.stirrer(g, u, v)
        }
        if g.volume > 0.1 {
            scene.liquid(g, &dye)
        }
        if g.shake > 0. && g.volume > 0.1 {
            scene.spray(g, dye.mean);
        }
        if let Some(id) = g.spout {
            scene.stream(g, id)
        }
        scene.capture = false;
        if view_changed {
            self.yaw = g.yaw;
            self.cafe = if waiting {
                self.waiter.as_ref().and_then(|w| w.ready.recv().ok())
            } else {
                None
            }
            .unwrap_or_else(|| room(g.yaw, g.pitch, width));
        }
        if view_changed || glass_changed || self.settled != settled {
            self.back.copy_from_slice(&self.cafe);
            for ((dst, src), &index) in self.back.iter_mut().zip(&self.rear).zip(&self.source) {
                if src[3] != 255 {
                    *dst = over(self.cafe[index as usize], *src);
                }
            }
            if settled.is_some() {
                let mut table = Frame::new(g, std::mem::take(&mut self.back), Vec::new());
                table.puddle(g, spilled);
                self.back = table.pixels;
            }
            self.settled = settled;
        }
        let table = if g.puddle > 0. && settled.is_none() {
            let mut wet = Frame::new(g, self.back.clone(), Vec::new());
            wet.puddle(g, spilled);
            Some(wet.pixels)
        } else {
            None
        };
        // За один проход объединяем преломлённый фон, напиток, стенки.
        let base = table.as_deref().unwrap_or(&self.back);
        for ((out, &bg), &glass) in scene.pixels.iter_mut().zip(base).zip(&self.front) {
            let mix = if out[3] == 255 { bg } else { over(bg, *out) };
            *out = if glass[3] == 255 {
                mix
            } else {
                over(mix, glass)
            };
        }
        scene.write = false;
        if g.volume > 2. {
            scene.condensation(g);
        }
        if g.spill > 0.02 {
            scene.write = true;
            scene.overflow(g, spilled);
            scene.write = false;
        }
        if g.flare > 0. {
            scene.sparkle(g)
        }
        self.depth = scene.depth;
        scene.pixels.into_flattened()
    }
}
fn unpack([b, g, r, _]: [u8; 4]) -> V {
    V(r as f32, g as f32, b as f32)
}
thread_local! {
    static STUDIO: std::cell::RefCell<Studio> = std::cell::RefCell::new(Studio::new());
}
pub fn frame(g: &Glass) -> Vec<u8> {
    frame_wide(g, W)
}
/// Расширяем поле зрения, оставляя масштаб стакана и высоту неизменными.
pub fn frame_wide(g: &Glass, width: usize) -> Vec<u8> {
    STUDIO.with_borrow_mut(|s| s.render(g, width.clamp(W, 1536)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draw_all_ingredients_and_tilt_camera() {
        // Воспроизводим все 126 ингредиентов с разными ракурсами, включая
        // верхний и нижний предел наклона. Никаких настроек игры на диске.
        for n in 0..42 {
            let mut g = Glass::default();
            for id in [n, 42 + n, 84 + n] {
                g.add(Dose::new(id, false)).unwrap()
            }
            for _ in 0..22 {
                g.animate(0.1)
            }
            assert!(!g.bodies.is_empty());
            let frame_a = frame(&g);
            assert_eq!(frame_a.len(), W * H * 4);
            assert!(frame_a.chunks_exact(4).all(|p| p[3] == 255));
            g.rotate(30., if n % 2 == 0 { 250. } else { -250. });
            g.stir();
            g.animate(0.06);
            assert!(frame_a != frame(&g));
        }
    }

    #[test]
    fn mid_pour_and_serving_are_renderable() {
        let mut g = Glass::default();
        for d in [0, 42, 84] {
            g.add(Dose::new(d, false)).unwrap()
        }
        g.animate(0.12);
        assert!(g.spout.is_some());
        let pour = frame(&g);
        for _ in 0..20 {
            g.animate(0.1)
        }
        g.serve().unwrap();
        g.animate(0.09);
        assert!(frame(&g) != pour);
    }

    #[test]
    fn overflow_and_swizzle_survive_switching_views() {
        let mut g = Glass::default();
        for id in [16, 16, 16, 42, 42, 42] {
            g.add(Dose::new(id, false)).unwrap();
        }
        for _ in 0..60 {
            g.animate(0.1);
        }
        assert_eq!(g.volume, MAX_ML);
        // Голубой напиток переливается из полного стакана розовой содовой.
        g.add(Dose::new(28, false)).unwrap();
        for _ in 0..55 {
            g.animate(0.008);
        }
        assert!(g.spill > 0. && g.puddle > 0.);
        let wet = frame(&g);
        let mut dry = g.clone();
        dry.spill = 0.;
        dry.puddle = 0.;
        let bare = frame(&dry);
        let blue = wet
            .chunks_exact(4)
            .zip(bare.chunks_exact(4))
            .skip(W * (H - 135))
            .filter(|(p, q)| p[0] > p[2] && p[0] > q[0].saturating_add(32))
            .count();
        assert!(blue > 250, "the overflow should tint the counter");

        g.stick = Some((0.2, -0.5));
        let stirred = frame(&g);
        assert_ne!(wet, stirred);
        let wide = frame_wide(&g, 1152);
        assert_eq!(wide.len(), 1152 * H * 4);
        assert!(wide.chunks_exact(4).all(|p| p[3] == 255));
        assert_eq!(stirred, frame(&g), "a resize must invalidate both layers");
        g.stick = None;
        g.drag(-1.55, 0., -0.45, 0.);
        g.animate(0.1);
        assert!(g.tilt < 0.);
        assert_ne!(frame(&g), wet);
    }
}
