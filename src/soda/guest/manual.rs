//! Оптика ручной подачи. Координаты нормалей и света совпадают
//! с системой координат головы даже при повороте камеры.
use super::*;

/// Струя работает как линза. Для каждого узла сетки ищем точку за водой
/// со смещением по нормали, а на скользящих углах усиливаем отражение
/// зала приближением Шлика с коэффициентом для воды или стекла.
fn optic(sc: &Scene, behind: &[u8], p: V, n: V, tint: V, radius: f32, glass: bool) -> Vertex {
    let v = sc.vertex(p, V::default());
    let cos = n.dot(sc.forward).abs().min(1.);
    let nx = n.dot(sc.right);
    let ny = n.dot(sc.up);
    if sc.vertices.is_some() {
        // Пиксель за каплей и отражение светильников ищем уже в шейдере.
        // Нормали непрерывны даже между соседними кольцами струи.
        return sc
            .vertex(p, tint)
            .material(if glass { 10 } else { 11 }, V(nx, ny, radius * sc.scale));
    }
    let k = radius * sc.scale * (0.6 + cos * 0.8);
    let sx = (v.p.0 - nx * k).clamp(0., sc.width as f32 - 1.) as usize;
    let sy = (v.p.1 + ny * k).clamp(0., H as f32 - 1.) as usize;
    let i = 4 * (sx + sy * sc.width);
    let bg = V(behind[i + 2] as f32, behind[i + 1] as f32, behind[i] as f32);
    let f0 = if glass { 0.04 } else { 0.0204 };
    let facing = 1. - cos;
    let fresnel = f0 + (1. - f0) * facing.powi(5);
    // В тени видны тёмные полосы стойки, на свету приглушённый
    // янтарный свет потолка и холодные блики окон по краям.
    let warm = (0.44 * nx - 0.8 * ny + 0.39 * cos).abs();
    let cool = (0.72 * nx + 0.37 * ny - 0.42 * cos).abs();
    let lamp = 1. / (1. + warm * warm * 190.);
    let window = 1. / (1. + cool * cool * 115.);
    let glint = (0.71 * nx - 0.55 * ny - 0.48 * cos).abs();
    let strip = 1. / (1. + glint * glint * 490.);
    let reflection = V(99., 138., 155.) + V(128., 106., 79.) * ny.max(0.);
    let light = V(255., 224., 174.) * lamp + V(145., 212., 252.) * window + WHITE * strip;
    let trans = if glass {
        bg * 0.96 + V(3., 8., 12.)
    } else {
        lerp(bg, tint, 0.37 + 0.19 * cos) * (0.82 + 0.14 * ny + 0.1 * cos)
    };
    let c = lerp(
        trans,
        if glass {
            reflection
        } else {
            lerp(reflection, tint, 0.31)
        },
        fresnel,
    ) + light * if glass { 0.45 } else { 0.73 };
    Vertex { c, ..v }
}

/// Маленькие капли и пузырьки имеют светлую кромку, тёмную сердцевину
/// и собственный блик. Контур закрывается полусферой без плоских торцов.
fn bead(sc: &mut Scene, p: V, r: f32, col: V, stretch: f32) {
    let pt = sc.vertex(p, V::default()).p;
    let size = (r * sc.scale).max(0.65);
    let sy = size * stretch;
    if sc.vertices.is_some() {
        sc.billboard(pt, V(size, sy, r * 0.68), col, 0.96, 12);
        return;
    }
    let y0 = (pt.1 - sy).floor() as usize;
    let y1 = ((pt.1 + sy).ceil() as usize).min(H - 1);
    let x0 = (pt.0 - size).floor() as usize;
    let x1 = ((pt.0 + size).ceil() as usize).min(sc.width - 1);
    for j in y0..=y1 {
        let v = (j as f32 - pt.1) / sy;
        for i in x0..=x1 {
            let u = (i as f32 - pt.0) / size;
            let rr = u * u + v * v;
            if rr > 1. {
                continue;
            }
            let k = j * sc.width + i;
            let zz = pt.2 + r * (1. - rr).sqrt();
            if sc.depth[k] > zz {
                continue;
            }
            let px = &mut sc.pixels[4 * k..4 * k + 4];
            let bg = V(px[2] as f32, px[1] as f32, px[0] as f32);
            let shine = 1. / (1. + 22. * ((u + 0.24).powi(2) + (v + 0.37).powi(2)));
            let c = lerp(bg, col, 0.45) * (0.62 + 0.19 * v) + WHITE * (shine + 0.61 * rr * rr);
            px.copy_from_slice(&pixel(c));
            sc.depth[k] = zz;
        }
    }
}

/// Камера над гостем. Локальный базис камеры преобразует курсор в точку
/// на плоскости губ. От этой точки строим положенную на бок посуду и
/// параболу струи, сохраняя порядок глубины относительно лица и языка.
pub(super) fn manual_cup(sc: &mut Scene, g: &Glass, base: V) {
    let (u, v) = g.pour_at;
    let (x, y, z) = (sc.right, sc.up, sc.forward);
    let at = sc.target + (x * (u - 0.12) - y * v) * (H as f32 * 0.5 / sc.scale);
    let jet = g.jet;
    let start = at - x * 0.30 + y * (-0.24 + 0.15 * jet) + z * 0.47;
    let fraction = (g.volume / g.serve_ml.max(1.)).clamp(0., 1.);
    // Для каждого угла срезаем конус горизонтальной плоскостью.
    // Доля жидкости в нём остаётся прежней при отпускании ЛКМ.
    let fill = (g.volume / super::super::sim::MAX_ML).clamp(0., 1.);
    let capacity = |angle: f32, height: f32| {
        let (s, c) = angle.sin_cos();
        let mut wet = 0.;
        let mut full = 0.;
        for i in 0..28 {
            let v = (i as f32 + 0.5) / 28.;
            let r = 0.148 + 0.062 * v;
            let d =
                ((height - 0.21 * s + (1. - v) * 0.49 * c) / (s * r).max(0.00001)).clamp(-1., 1.);
            wet += r * r * ((-d).acos() + d * (1. - d * d).sqrt());
            full += r * r;
        }
        wet / (full * std::f32::consts::PI)
    };
    let (mut lo, mut hi) = (0., 1.49);
    for _ in 0..13 {
        let a = (lo + hi) * 0.5;
        if capacity(a, 0.) > fill {
            lo = a
        } else {
            hi = a
        }
    }
    let angle = lo * (0.39 + 0.61 * jet);
    let (s, c) = angle.sin_cos();
    let axis = x * s + y * c;
    let down = x * c - y * s;
    let normal = |u: f32| down * (TAU * u).cos() + z * (TAU * u).sin();
    let rim = start - down * 0.21;
    let point = |u: f32, v: f32| rim + axis * ((v - 1.) * 0.49) + normal(u) * (0.148 + 0.062 * v);
    let mut h = start.dot(y);
    if jet < 0.999 {
        let (mut low, mut high) = (-0.74, 0.);
        for _ in 0..12 {
            let m = (low + high) * 0.5;
            if capacity(angle, m) < fill {
                low = m
            } else {
                high = m
            }
        }
        h += high;
    }
    let arc = |v: f32| {
        let center = rim + axis * ((v - 1.) * 0.49);
        ((center.dot(y) - h) / ((0.148 + 0.062 * v) * s))
            .clamp(-1., 1.)
            .acos()
    };
    if fraction > 0.001 {
        sc.patch(44, 23, 1., |sc, u, v| {
            let angle = (2. * u - 1.) * arc(v) / TAU;
            let p = point(angle, v);
            let n = normal(angle);
            let tint = base * (0.78 + 0.27 * v) + V(65., 51., 32.) * fade(p.dot(y), h - 0.027, h);
            sc.vertex(p, sc.light(tint, n, 0.64))
                .material(9, V(n.dot(x), n.dot(y), v))
        });
        sc.patch(14, 24, 1., |sc, u, v| {
            let a = arc(v) / TAU;
            let p = lerp(point(-a, v), point(a, v), u);
            sc.vertex(p, lerp(base, WHITE, 0.18 + 0.25 * (u * TAU).cos().powi(8)))
        });
    }
    // Снимок буфера цвета нужен только до первого прозрачного слоя.
    // Он не меняется между вершинами, поэтому нет обратной связи.
    let mut behind = sc.pixels.clone();
    sc.patch(68, 9, 0.61, |sc, u, v| {
        let n = normal(u);
        let edge = 1. - n.dot(z).abs();
        optic(
            sc,
            &behind,
            point(u, v) + n * 0.004,
            n,
            WHITE,
            0.014 + 0.032 * edge,
            true,
        )
    });
    let rings = if g.double {
        &[0., 0.825, 1.][..]
    } else {
        &[0., 1.][..]
    };
    for &v in rings {
        sc.patch(68, 9, 0.86, |sc, u, r| {
            let (s, c) = (TAU * r).sin_cos();
            let n = normal(u) * s + axis * c;
            optic(
                sc,
                &behind,
                point(u, v) + normal(u) * 0.004 + n * 0.005,
                n,
                WHITE,
                0.012,
                true,
            )
        });
    }
    for i in 0..107 {
        let u = 0.016 + (i as f32 * 0.618).fract() * 0.464;
        let size = (i as f32 * 0.419).fract();
        let v = ((i as f32 * 0.379).fract() - g.time * 0.003 * size).rem_euclid(1.);
        let r = 0.001 + 0.004 * size.powi(4);
        bead(
            sc,
            point(u, v) + normal(u) * 0.011,
            r,
            V(186., 209., 211.),
            1. + size * 0.5,
        );
    }
    // Кольцо прицеливания меняет цвет, когда струя попадает между губами.
    let mark = if g.hits_mouth() {
        ink(0x86efd2)
    } else {
        ink(0xffad5f)
    };
    if g.volume > 0. && jet < 0.92 {
        sc.patch(40, 1, 0.85, |sc, u, v| {
            let (s, c) = (TAU * u).sin_cos();
            sc.vertex(at + z * 0.27 + (x * c + y * s) * (0.019 + v * 0.004), mark)
        });
    }
    if jet <= 0. {
        return;
    }
    // При попадании продолжаем дугу от плоскости губ до поверхности
    // языка. Он описан тем же эллипсоидом, что и у Pose::person. Базис
    // головы разворачиваем обратно из камеры — поворот F5 меняет ракурс,
    // но последнее сечение струи всегда касается объёмной сетки.
    let (sy, cy) = g.look.sin_cos();
    let across = x * cy - z * sy;
    let toward = x * sy + z * cy;
    let hit = g.hits_mouth();
    let ix = ((u - 0.12) * 2.45).clamp(-0.74, 0.74);
    let iy = (0.32 - 1.16 * v).clamp(0.07, 0.57);
    let mouth = sc.target;
    let tongue = |a: f32, b: f32| {
        let depth = (1. - a * a - b * b).max(0.).sqrt();
        let groove = (-49. * a * a / (1. - b * b).max(0.01)).exp();
        mouth
            + across * (0.183 * a)
            + y * (-0.123 + 0.087 * b - 0.008 * groove)
            + toward * (-0.162 + 0.161 * depth)
    };
    let impact = if hit { tongue(ix, iy) } else { at + z * 0.142 };
    let aim = impact - at;
    let drop = aim - z * aim.dot(z);
    // Положение сечения определяется временем вылета. У края
    // поток ускоряется и истончается, к концу распадается на капли.
    let path = |f: f32| {
        let t = if g.pouring {
            f * jet
        } else {
            1. - jet + f * jet
        };
        let phase = t * 26. - g.time * 31.;
        let wobble = phase.sin() * 0.015 + (phase * 2.7).cos() * 0.007;
        let p = lerp(start, at, t)
            + drop * t.powi(4)
            + y * ((0.43 + wobble) * t * (1. - t))
            + z * (0.47 * t + (impact - start).dot(z) * t.powi(6));
        let neck = 1. + 0.096 * phase.sin() + 0.065 * (phase * 2.47).sin();
        let r = (0.026 - 0.013 * t) * neck * jet.sqrt();
        (p, r)
    };
    behind.copy_from_slice(&sc.pixels);
    const N: usize = 54;
    let rings: Vec<_> = (0..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            let (p, r) = path(t);
            let direction = (path((t + 0.001).min(1.)).0 - path((t - 0.001).max(0.)).0).unit();
            let side = z.cross(direction).unit();
            (p, r, side, direction.cross(side), direction)
        })
        .collect();
    sc.patch(23, N, 1., |sc, u, v| {
        let (p, r, a, b, d) = rings[(v * N as f32).round() as usize];
        let angle = TAU * u;
        let (s, c) = angle.sin_cos();
        let phase = angle * 3. + v * 29. - g.time * 31.;
        let ripple = 0.075 * phase.sin() + 0.06 * (phase * 2. - v * 5.).cos();
        let n = a * c + b * s;
        let hit = p + n * (r * (1. + ripple));
        let normal = (n + d * (ripple * 1.35) + (a * s - b * c) * (0.16 * phase.cos())).unit();
        optic(sc, &behind, hit, normal, base, r, false)
    });
    let front = path(1.);
    bead(sc, front.0, front.1, base, 1.);
    if g.pouring {
        let p = start - z * 0.002;
        bead(sc, p, 0.014 * jet, base, 0.92);
    }
    for i in 0..68 {
        let t = (1.87 * g.time + i as f32 * 0.372).fract();
        let (p, r, a, b, _) = rings[(t * N as f32) as usize];
        let phase = i as f32 * 4.662;
        let size = (0.0011 + 0.0026 * phase.cos().powi(8)) * jet;
        let fling = if i % 4 == 0 {
            1. + 1.28 * (t * TAU * 0.5).sin()
        } else {
            0.95
        };
        let pos = p + (a * (phase.cos() * fling) + b * (1.02 + 0.05 * phase.sin())) * r;
        bead(sc, pos, size, lerp(base, WHITE, 0.48), 1.11);
    }
    if g.pouring && jet > 0.88 {
        let landing = impact + z * 0.010;
        if hit {
            // Мокрый след лежит прямо на поверхности. Бегущий блик
            // расходится кольцом от точки соприкосновения с потоком.
            sc.patch(32, 6, 0.56, |sc, u, v| {
                let phi = TAU * u;
                let (s, c) = phi.sin_cos();
                let wave = 0.5 + 0.5 * (v * 11. - 19. * g.time + s).sin();
                let r = v * (1. + 0.13 * (5. * phi + g.time * 7.).sin());
                let a = ix + c * 0.245 * r;
                let b = iy + s * 0.285 * r;
                let p = tongue(a, b) + toward * (0.003 + 0.003 * wave);
                let gleam = wave.powi(4) * fade(v, 0.2, 0.7);
                sc.vertex(p, lerp(base, WHITE, 0.1 + 0.52 * gleam))
            });
        }
        for i in 0..27 {
            let t = (g.time * 2.7 + i as f32 * 0.618).fract();
            let (s, c) = (i as f32 * 1.94).sin_cos();
            let p = landing
                + (x * c + y * s) * (0.083 * t)
                + z * (0.29 * t * (1. - t))
                + y * (0.22 * t * (1. - t) - 0.086 * t * t);
            bead(sc, p, 0.0016 + 0.0038 * (1. - t), base, 1. + 0.8 * t);
        }
        if !g.hits_mouth() {
            sc.patch(15, 26, 0.86, |sc, u, v| {
                let p = landing - y * (0.61 * v) + x * (0.011 * (v * 9. + g.time * 2.).sin());
                let (s, c) = (u * TAU).sin_cos();
                let n = x * c + z * s;
                let r = 0.014 * (1. - 0.74 * v) * (1. + 0.15 * (v * 44. - g.time * 22.).sin());
                optic(sc, &behind, p + n * r, n, base, r, false)
            });
        }
    }
}
