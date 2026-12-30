//! Пробор, пряди и блики вдоль волокон в системе координат головы.
use super::*;

struct Fiber {
    p: V,
    normal: V,
    tangent: V,
    grain: f32,
}
struct Ribbon {
    stride: usize,
    fibers: Vec<Fiber>,
}
impl Pose {
    pub(super) fn hair(&self, sc: &mut Scene, hair: V) {
        let long = self.guest == 1;
        static BOB: OnceLock<Vec<Ribbon>> = OnceLock::new();
        static CROP: OnceLock<Vec<Ribbon>> = OnceLock::new();
        let style = if long { &BOB } else { &CROP };
        let angle = self.angle;
        let key = V(-0.49, 0.74, 0.46);
        let half = (key + sc.forward).unit().lean(-angle);
        // Узкий блик зависит от направления волокон. На повороте камеры
        // он скользит поперёк пряди, не приклеиваясь к её вершинам.
        let shade = |sc: &Scene,
                     &Fiber {
                         p,
                         normal: n,
                         tangent,
                         grain,
                     }: &Fiber| {
            let normal = n.lean(angle);
            let band = 1. / (1. + 48. * (tangent.dot(half) + 0.09).powi(2));
            let sun = normal.dot(key).max(0.);
            let edge = (1. - normal.dot(sc.forward).abs()).max(0.);
            let rim = normal.dot(V(0.86, 0.42, -0.28)).max(0.);
            let base = hair * (0.67 + 0.52 * sun)
                + V(70., 127., 165.) * (0.39 * rim.powi(3) + 0.12 * edge.powi(3));
            sc.vertex(
                p.lean(angle),
                (base + V(48., 34., 24.) * (band * band * sun)) * grain,
            )
        };
        // Стрижка не зависит от освещения и позы. Держим одну
        // сетку на персонажа, при повторном кадре меняем только свет и ракурс.
        let mut line = [Vertex::default(); 181];
        for ribbon in style.get_or_init(|| style_mesh(long)) {
            for (j, row) in ribbon.fibers.chunks_exact(ribbon.stride).enumerate() {
                let mut prev = Vertex::default();
                let mut corner = prev;
                for (i, f) in row.iter().enumerate() {
                    let next = shade(sc, f);
                    let top = line[i];
                    if j > 0 && i > 0 {
                        sc.tri(corner, top, next, 1.);
                        sc.tri(corner, next, prev, 1.);
                    }
                    prev = next;
                    corner = top;
                    line[i] = next;
                }
            }
        }
    }
}

fn style_mesh(long: bool) -> Vec<Ribbon> {
    let part = if long { 0.142 } else { -0.21 };
    let mut result = Vec::new();
    let mut patch = |cols: usize, rows: usize, f: &dyn Fn(f32, f32) -> Fiber| {
        let mut fibers = Vec::with_capacity((cols + 1) * (rows + 1));
        for j in 0..=rows {
            for i in 0..=cols {
                fibers.push(f(i as f32 / cols as f32, j as f32 / rows as f32));
            }
        }
        result.push(Ribbon {
            stride: cols + 1,
            fibers,
        });
    };
    let shade = |p, normal, tangent, grain| Fiber {
        p,
        normal,
        tangent,
        grain,
    };
    // Основа непрерывна от макушки до затылка. У каре волосы ниже
    // уха идут практически вертикально, оставляя открытыми скулы.
    patch(180, 13, &|u, v| {
        let a = u * TAU;
        let (s, c) =
            (a + part + (1. - v) * (0.26 + 0.23 * a.sin()) + 0.065 * (v * 6. + a * 4.).sin())
                .sin_cos();
        let rear = fade(-c, -0.09, 0.32);
        let fringe = fade(c, 0., 0.94);
        let tip = fade(v, 0.78, 1.);
        let grain = (a * 89. + 1.2 * (a * 15.).sin()).sin();
        let wave = (a * 28. + 0.7 * (v * 7. + a * 4.).sin()).cos();
        let length = 1.811 - 0.542 * fringe
            + (if long { 0.12 } else { 0.72 }) * rear
            + 0.037 * wave
            + 0.019 * grain;
        let (r, h) = (v * length).sin_cos();
        let n = V(s * r, h, c * r);
        let ext = if long { rear * tip } else { 0. };
        let puff = 0.008 * wave + 0.005 * grain + 0.018 * (a * 9.).sin() + 0.025 * ext;
        let p = V(
            (0.872 + puff) * r * s + part * 0.32 * (1. - v),
            0.56 + (1.106 + puff) * h - ext * (1.08 + 0.06 * wave),
            0.085 + (1.045 + puff) * r * c,
        );
        let texture = 1.02 + 0.29 * grain + 0.19 * wave + 0.13 * (a * 43.).sin();
        shade(p, n, V(s * h, -r, c * h), texture * (1. - 0.33 * tip))
    });

    // Каждая прядь — выпуклая лента вдоль кривой Безье. Ряды
    // пересекаются у корней, а концы сходят на нет у висков.
    let mut lock = |[a, b, c, d]: [V; 4], width: f32, depth: f32, seed: f32| {
        patch(13, 11, &|u, t| {
            let ab = lerp(a, b, t);
            let bc = lerp(b, c, t);
            let cd = lerp(c, d, t);
            let e = lerp(ab, bc, t);
            let f = lerp(bc, cd, t);
            let center = lerp(e, f, t);
            let tangent = (f - e).unit();
            let radial = center - V(0., 0.57, 0.1);
            let across = tangent.cross(radial).unit();
            let outward = across.cross(tangent);
            let phase = seed + u * 37.;
            let grain = phase.cos();
            let rib = (phase * 0.53 + 0.66 * t).sin();
            let side = 2. * u - 1.;
            let bulge = (1. - side * side).max(0.).sqrt();
            let taper = (0.45 + 0.55 * fade(t, 0., 0.32)) * (1. - fade(t, 0.645, 1.));
            let p = center
                + (across * (width * side)
                    + outward * (depth * bulge + 0.005 * grain + 0.006 * rib))
                    * taper;
            let n = (outward + across * (side * 0.65 + 0.14 * rib)).unit();
            shade(
                p,
                n,
                tangent,
                (1. + 0.41 * grain + 0.18 * rib + 0.08 * seed.cos()) * (0.96 + 0.09 * bulge),
            )
        });
    };
    for s in [-1., 1.] {
        for i in 0..7 {
            let u = i as f32 / 6.;
            let seed = 10.37 * i as f32 + s * 7.;
            let drop = (if long { 0.2 } else { 0.069 }) * (1. - u) + seed.sin() * 0.028;
            let x = part + -0.017 * s;
            lock(
                [
                    V(x, 1.08 + 0.495 * u, 0.888 - 0.58 * u),
                    V(x + 0.115 * s, 1.09 + 0.635 * u - drop, 1.34 - 0.553 * u),
                    V(0.889 * s, 0.914 + 0.463 * u - drop, 1.1 - 0.40 * u),
                    V(
                        s * (0.711 + 0.018 * u),
                        0.386 + 0.325 * u + seed.sin() * 0.09,
                        0.403 - 0.69 * u,
                    ),
                ],
                0.168,
                0.038 + 0.009 * seed.sin(),
                seed,
            );
        }
        if long {
            for j in 0..5 {
                let u = j as f32 / 4.;
                lock(
                    [
                        V(s * 0.58, 1.04, 0.392 - u * 0.53),
                        V(s * 1.14, 0.57, 0.34 - u * 0.64),
                        V(s * 0.78, -0.22, 0.22 - u * 0.63),
                        V(
                            s * (0.785 + 0.087 * (u * 11.).sin()),
                            -0.82 - 0.19 * u,
                            0.12 - u * 0.53,
                        ),
                    ],
                    0.17,
                    0.046,
                    17. * u,
                );
            }
        }
    }
    result
}
