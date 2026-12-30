//! Сбор геометрии бара для wgpu. На этой ветке нет экранного буфера CPU.
//! Вершины передаются в том же порядке, в котором свет проходит через
//! заднее стекло, напиток, переднее стекло и капли на внешней поверхности.
use super::super::gpu;
use super::*;

impl From<Point> for gpu::Vertex {
    #[inline]
    fn from(p: Point) -> Self {
        Self {
            pos: [p.p.0, p.p.1, p.p.2],
            color: [p.c.0, p.c.1, p.c.2, p.a.clamp(0., 1.)],
            data: p.data,
        }
    }
}

impl Frame {
    // Квадрат касается сферы в проекции. Вершина несёт локальные UV,
    // поэтому один шейдер рисует миллиметровые брызги и крупные капли.
    pub(super) fn billboard(
        &mut self,
        center: V,
        radii: (f32, f32),
        c: V,
        alpha: f32,
        material: f32,
        param: f32,
    ) {
        let corner = |u: f32, v: f32| Point {
            p: center + V(u * radii.0, v * radii.1, 0.),
            c,
            a: alpha.min(0.98),
            data: [material, u, v, param],
        };
        self.strip(
            corner(-1., -1.),
            corner(1., -1.),
            corner(-1., 1.),
            corner(1., 1.),
        );
    }

    fn contact_shadow(&mut self, g: &Glass, tint: V) {
        let (s, c) = g.pitch.sin_cos();
        let bottom = if g.double { 1.445 } else { 1.33 };
        let center = V(
            self.width as f32 * 0.5 - 1.27 * self.scale * self.right.1,
            H as f32 * 0.49 + bottom * c * SCALE,
            -6.,
        );
        let radii = (155. * 1.48, (SCALE * s).max(28.) * 1.48);
        self.billboard(
            center,
            radii,
            tint,
            0.94 - 0.37 * g.tilt.abs(),
            3.,
            g.volume / MAX_ML,
        );
    }

    fn wet_floor(&mut self, g: &Glass, tint: V) {
        let side = g.spill_side.signum();
        let size = 12. + g.puddle.sqrt() * 11.3;
        let (s, c) = (g.yaw - g.puddle_yaw).sin_cos();
        let ground = counter_edge(g.pitch) + FASCIA;
        let center = V(
            self.width as f32 * 0.5 + side * (211. - size * 0.18) * c - 12. * s,
            floor_center(g.pitch) + 2. * side * s,
            -5.,
        );
        let ry = (size * 0.145).min((H as f32 - ground) * 0.44);
        let corner = |u: f32, v: f32| Point {
            p: center + V(size * u, ry * v, 0.),
            c: tint,
            a: 0.91,
            data: [4., u * c + v * s, v * c - u * s, ground],
        };
        self.strip(
            corner(-1.24, -1.24),
            corner(1.24, -1.24),
            corner(-1.24, 1.24),
            corner(1.24, 1.24),
        );
        let mut seed = 542;
        for _ in 0..24 {
            let a = rng(&mut seed) * TAU + g.yaw - g.puddle_yaw;
            let r = 1.07 + 0.33 * rng(&mut seed);
            let d = 0.5 + 3.8 * rng(&mut seed);
            let pos = center + V(r * a.cos() * size, r * a.sin() * ry, 0.1);
            if pos.1 > ground + d * 0.55 {
                self.billboard(pos, (d, d * 0.55), tint, 0.94, 5., d);
            }
        }
    }

    // Конус с утолщённым дном и завальцованным ободом. Разделяем его
    // на полукольца относительно камеры. За счёт этого ледяные кубики
    // оказываются перед задней стенкой и за передней без сортировки граней.
    fn glass_shell(&mut self, outer: bool, front: bool) {
        let bottom = if outer { -0.115 } else { 0. };
        let top = if outer { HEIGHT - 0.33 } else { HEIGHT };
        let offset = if outer { 0.087 } else { 0.032 };
        let thick = if outer { 0.029 } else { 0.035 };
        let low = radius(bottom) + offset;
        let high = radius(top) + offset;
        let kind = if front { 2. } else { 1. };
        // Ось преломления поворачивается в экранных координатах вместе
        // со стаканом. Её x/y упакованы в каналы R/G, в B номер оболочки.
        let axis = V(self.up.1, self.right.1, 0.).unit();
        let params = V(
            (axis.0 + 1.) * 127.5,
            (axis.1 + 1.) * 127.5,
            if outer { 255. } else { 0. },
        );
        // Последняя координата описывает профиль обода. Знак разделяет
        // донышко и горловину. Между ними ноль на обеих границах.
        let profile = [
            (low - 0.052, bottom + 0.002, -1.),
            (low + 0.009, bottom + 0.023, -0.68),
            (low + 0.011, bottom + 0.111, 0.),
            (high - 0.006, top - 0.071, 0.),
            (high + 0.006, top - 0.015, 0.46),
            (high, top, 0.67),
            (high - thick, top - 0.004, 0.88),
            (high - thick, top - 0.026, 1.),
        ];
        const SEGMENTS: usize = 144;
        let rows: [[Point; 8]; SEGMENTS + 1] = std::array::from_fn(|i| {
            let a = (i as f32 / SEGMENTS as f32 - 0.5) * TAU * 0.5;
            let angle = self.near + if front { a } else { TAU * 0.5 - a };
            let v = ring(angle, 1., 0.);
            let u = a.sin();
            profile.map(|(r, y, roll)| {
                self.point(v * r + V(0., y, 0.), params, 0.94).material([
                    kind,
                    u,
                    (y - bottom) / (top - bottom),
                    roll,
                ])
            })
        });
        // Сначала замыкаем всю полосу по окружности. Иначе на дальней
        // кромке стенка следующего сектора перекроет часть уже видимой
        // завальцовки, оставляя частые полоски вдоль верхнего обода.
        for j in 1..profile.len() {
            for i in 1..rows.len() {
                let prev = &rows[i - 1];
                let row = &rows[i];
                self.strip(prev[j - 1], row[j - 1], prev[j], row[j]);
            }
        }
    }

    // У кубика шесть плоских участков. Их соединяют радиусные фаски,
    // нормали на соседних гранях совпадают даже у скруглённых углов.
    fn ice_cube(&mut self, b: &Body, g: &Glass) {
        let base = V(b.x, b.y, b.z);
        let squish = if item(b.id).shape == Shape::Shard {
            0.48
        } else {
            1.
        };
        let rotate = |p: V| p.rot(b.angle * 0.9, 0.65 + b.angle * 0.31, b.angle * 1.4);
        let x = V(1., 0., 0.);
        let y = V(0., 1., 0.);
        let z = V(0., 0., 1.);
        // Координаты плоскости, затем составляющие нормали на скруглении.
        let knots = [
            (-0.74, -1.),
            (-0.74, -0.5),
            (-0.74, 0.),
            (0., 0.),
            (0.74, 0.),
            (0.74, 0.5),
            (0.74, 1.),
        ];
        for n in [x, y, z, x * -1., y * -1., z * -1.] {
            let u = if n.1 == 0. { y } else { x };
            let v = n.cross(u);
            let mut last = [Point::default(); 7];
            for (j, (t, nt)) in knots.into_iter().enumerate() {
                let row = knots.map(|(s, ns)| {
                    let local = (n + u * ns + v * nt).unit();
                    let p = n * 0.74 + u * s + v * t + local * 0.26;
                    let pos = base + rotate(V(p.0, p.1 * squish, p.2)) * (b.r * 0.79);
                    let normal = rotate(V(local.0, local.1 / squish, local.2)).unit();
                    let view = V(
                        normal.dot(self.right),
                        normal.dot(self.up),
                        normal.dot(self.eye),
                    );
                    let offset = pos.1 - g.surface(pos.0, pos.2);
                    // Упакованная в RGB нормаль интерполируется растеризатором.
                    self.point(pos, (view + V(1., 1., 1.)) * 127.5, 1.)
                        .material([9., p.dot(u), p.dot(v), offset])
                });
                if j > 0 {
                    for k in 1..row.len() {
                        self.strip(last[k - 1], row[k - 1], last[k], row[k]);
                    }
                }
                last = row;
            }
        }
    }

    // Цедра имеет толщину и загиб на обе стороны среза. Координаты мякоти
    // приклеены к срезу, чтобы рисунок долек не отставал при вращении.
    fn citrus(&mut self, b: &Body) {
        let base = V(b.x, b.y, b.z);
        let tint = color(b.tint);
        let rot = |p: V| {
            p.rot(
                b.angle * 0.7,
                0.77 + 0.19 * b.angle.cos(),
                0.86 * b.angle.sin(),
            )
        };
        let key = self.right * -0.52 + self.up * 0.76 + self.eye * 0.39;
        let sign = rot(V(0., 0., 1.)).dot(self.eye).signum();
        let normal = rot(V(0., 0., sign));
        let light = 0.68 + 0.31 * normal.dot(key).max(0.);
        let center = self
            .point(base + normal * (b.r * 0.108), tint, 1.)
            .material([10., 0., 0., light]);
        let mut old = [Point::default(); 5];
        let mut prev = Point::default();
        for i in 0..=80 {
            let a = i as f32 * TAU / 80.;
            let (s, c) = a.sin_cos();
            let d = 1. + 0.009 * (11. * a + 1.8).cos() + 0.016 * (3. * a).sin();
            let profile = [
                (0.955, -1.),
                (0.994, -0.79),
                (1., 0.),
                (0.994, 0.79),
                (0.955, 1.),
            ];
            let row = profile.map(|(r, h)| {
                let p = V(s * r * d, c * r * d, h * 0.108);
                let n = rot(V(s, c, h * h * h * 0.95)).unit();
                let k = 0.47 + 0.47 * key.dot(n).max(0.) + 0.1 * n.dot(self.up);
                self.point(base + rot(p) * b.r, tint * k, 1.)
                    .material([12., s, c, h])
            });
            let mut edge = if sign > 0. { row[4] } else { row[0] };
            edge.c = tint;
            edge.data = [10., s, c, light];
            if i > 0 {
                for j in 1..row.len() {
                    self.strip(old[j - 1], row[j - 1], old[j], row[j]);
                }
                self.tri(center, prev, edge);
            }
            old = row;
            prev = edge;
        }
    }
}

pub(in super::super) fn gpu_frame(g: &Glass, width: usize, out: &mut gpu::Frame) {
    // Зал перерисовывается при смене ракурса в Gpu::render. Ни одна из
    // динамических деталей стакана повторной загрузки фона не требует.
    out.rebuild = out.invalidate;
    let dye = Dye::from(g);
    out.params = [
        dye.mean.0 / 255.,
        dye.mean.1 / 255.,
        dye.mean.2 / 255.,
        g.volume / MAX_ML,
    ];
    let spilled = if g.puddle_color == 0 {
        dye.mean
    } else {
        color(g.puddle_color)
    };
    let mut scene = Frame::new(g, Vec::new(), Vec::new());
    scene.width = width;
    let mut vertices = std::mem::take(&mut out.draw);
    vertices.clear();
    scene.vertices = Some(vertices);
    if g.puddle > 0. {
        scene.wet_floor(g, spilled);
    }
    scene.contact_shadow(g, dye.mean);
    if g.double {
        scene.glass_shell(true, false);
    }
    scene.glass_shell(false, false);
    for b in &g.bodies {
        match item(b.id).shape {
            Shape::Ice | Shape::Shard | Shape::Crystal => scene.ice_cube(b, g),
            Shape::Citrus => scene.citrus(b),
            _ => scene.object(b),
        }
    }
    if let Some((u, v)) = g.stick {
        scene.stirrer(g, u, v)
    }
    if g.volume > 0.1 {
        scene.liquid(g, &dye);
        if g.shake > 0. {
            scene.spray(g, dye.mean);
        }
    }
    if let Some(id) = g.spout {
        scene.stream(g, id);
    }
    scene.glass_shell(false, true);
    if g.double {
        scene.glass_shell(true, true);
    }
    if g.volume > 2. {
        scene.condensation(g);
    }
    if g.spill > 0.02 {
        scene.overflow(g, spilled);
    }
    if g.flare > 0. {
        scene.sparkle(g);
    }
    out.draw = scene.vertices.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    // Эти проверки работают и на CI без GPU. Параметры каждого материала
    // должны быть конечными даже при предельных углах камеры.
    #[test]
    fn triangle_stream_covers_all_toppings() {
        let mut frame = gpu::Frame::default();
        let mut seen = [false; 13];
        for n in 0..42 {
            let mut g = Glass::default();
            for id in [n, 42 + n, 84 + n] {
                g.add(Dose::new(id, false)).unwrap();
            }
            for _ in 0..22 {
                g.animate(0.1);
            }
            g.double = n % 2 == 0;
            g.rotate(30., if g.double { 250. } else { -250. });
            g.stir();
            g.animate(0.06);
            gpu_frame(&g, 1108, &mut frame);
            assert!(!frame.draw.is_empty());
            assert_eq!(frame.draw.len() % 3, 0);
            for tri in frame.draw.chunks_exact(3) {
                for v in tri {
                    assert_eq!(v.data[0], tri[0].data[0]);
                    assert!(
                        v.pos
                            .into_iter()
                            .chain(v.color)
                            .chain(v.data)
                            .all(f32::is_finite)
                    );
                    assert!((0.0..=1.0).contains(&v.color[3]));
                    seen[v.data[0] as usize] = true;
                }
            }
        }
        for id in [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 12] {
            assert!(seen[id], "missing material {id}");
        }
    }

    #[test]
    fn spill_adds_jet_and_puddle_then_clears_them() {
        let mut frame = gpu::Frame::default();
        let mut g = Glass::default();
        for id in [16, 16, 16, 42, 42, 42, 28] {
            g.add(Dose::new(id, false)).unwrap();
        }
        for _ in 0..300 {
            g.animate(0.02);
            if g.spill > 0.02 && g.puddle > 0. {
                break;
            }
        }
        gpu_frame(&g, W, &mut frame);
        assert!(frame.draw.iter().any(|v| v.data[0] == 4.));
        assert!(frame.draw.iter().any(|v| v.data[0] == 11.));
        g.clear();
        gpu_frame(&g, W, &mut frame);
        assert!(frame.draw.iter().all(|v| v.data[0] <= 3.));
    }
}
