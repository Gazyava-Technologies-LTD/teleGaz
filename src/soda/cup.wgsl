// Шейдинг бара. В p.data.x номер материала, остальные компоненты
// интерполируются по поверхности. Цвет и позиция камеры уже известны.
// behind() читает текстуру текущего ракурса ресторана до отрисовки бокала.

fn cup_peak(x: f32) -> f32 {
    let a = 1.0 / (1.0 + x * x);
    return a * a;
}

// Шум в локальных координатах грани. У льда и среза цитруса рисунок
// остаётся на поверхности даже во время вращения камеры и перемешивания.
fn cup_hash(uv: vec2f) -> f32 {
    let m = fract(vec3f(uv.x, uv.y, uv.x) * vec3f(0.1031, 0.1030, 0.0973));
    let q = m + dot(m, m.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn cup_noise(uv: vec2f) -> f32 {
    let i = floor(uv);
    let r = fract(uv);
    let t = r * r * (3.0 - 2.0 * r);
    let lo = mix(cup_hash(i), cup_hash(i + vec2f(1.0, 0.0)), t.x);
    let hi = mix(cup_hash(i + vec2f(0.0, 1.0)), cup_hash(i + vec2f(1.0, 1.0)), t.x);
    return mix(lo, hi, t.y);
}

// Конечный размер отражённого пятна размягчает границы источников света.
fn cup_soft(xy: vec2f, blur: f32) -> vec3f {
    let a = blur * vec2f(0.88, 0.37);
    let b = blur * vec2f(-0.37, 0.88);
    return (behind(xy + a) + behind(xy - a) + behind(xy + b) + behind(xy - b)) * 0.18
        + behind(xy) * 0.28;
}

// Цилиндрическая линза. Одинаковое преобразование луча даёт два цвета
// в зависимости от стороны оболочки. Задняя преломляет изображение зала,
// передняя поверх уже нарисованных ингредиентов добавляет блики.
fn cup_glass(p: Fragment, front: bool) -> vec4f {
    let xy = p.pos.xy;
    let u = clamp(p.data.y, -1.0, 1.0);
    let h = p.data.z;
    let roll = p.data.w;
    let outer = p.color.b;
    let axis = 2.0 * p.color.rg - 1.0;
    let up = vec2f(axis.y, -axis.x);
    let facing = sqrt(max(1.0 - u * u, 0.0));
    // Отражение по Шлику для воздуха и стекла с показателем около 1.5.
    let fresnel = 0.04 + 0.96 * pow(1.0 - facing, 5.0);
    let line = u + 0.006 * sin(9.0 * h + 5.0 * u) + 0.008 * roll;
    let broad = cup_peak((line + 0.68) * 11.0) + 0.71 * cup_peak((line - 0.76) * 17.0);
    let stripe = cup_peak((line + 0.836) * 74.0)
        + 0.77 * cup_peak((line - 0.866) * 68.0)
        + 0.36 * cup_peak((line + 0.49) * 102.0)
        + 0.21 * cup_peak((line - 0.42) * 87.0);
    let shade = 0.53 * cup_peak((line + 0.928) * 48.0)
        + 0.29 * cup_peak((line - 0.815) * 49.0);
    let band = 0.79 + 0.21 * cos(h * 6.4 - u * 1.9);
    let rim = cup_peak((roll - 0.68) * 5.2) + 0.52 * cup_peak((roll - 0.98) * 14.0)
        + 0.57 * cup_peak((roll + 0.77) * 12.0) + 0.56 * cup_peak((roll + 0.19) * 18.0);
    let tint = mix(vec3f(0.69, 0.88, 1.0), vec3f(1.0, 0.855, 0.67), 0.5 + 0.5 * u);
    let reflected = cup_soft(xy - axis * (u * (350.0 + 65.0 * facing)) + up * (46.0 - h * 80.0), 5.6);
    let shine = (0.25 * broad + 0.57 * stripe) * band;
    if !front {
        // Утолщённые кромки сильнее искажают свет. Небольшое разложение
        // по каналам заметно только у краёв и на ярких лампах.
        let bend = -u * (10.0 + 188.0 * u * u * u * u + 53.0 * abs(roll));
        let sample_at = xy + axis * bend - up * (5.0 + 22.0 * roll);
        let fringe = 0.009 * bend * axis;
        let dispersed = vec3f(behind(sample_at + fringe).r, behind(sample_at).g, behind(sample_at - fringe).b);
        let transmitted = mix(cup_soft(sample_at, 2.1 + 6.5 * abs(roll)), dispersed, 0.34);
        var glass = transmitted * vec3f(0.86, 0.93, 0.97) * (1.0 - 0.48 * shade);
        glass = mix(glass, reflected, 0.53 * fresnel + 0.12 * abs(roll));
        glass += tint * (0.16 * shine + 0.15 * fresnel + 0.036);
        glass = mix(glass, mix(tint, vec3f(1.0), 0.73), min(1.0, rim * (0.72 + 0.6 * shine)));
        return vec4f(glass, 0.95 - outer * 0.08);
    }
    let coat = (1.0 - 0.36 * outer);
    let light = (shine + 0.61 * fresnel) * coat;
    let dark = shade * coat + 0.33 * cup_peak((roll + 0.49) * 13.0) + 0.19 * cup_peak((roll - 0.42) * 9.0);
    let bounce = coat * (0.063 + 0.47 * fresnel + 0.19 * abs(roll));
    let alpha = max(0.001, light + bounce + dark + rim * 0.82);
    let sum = tint * light + (reflected * 0.84 + tint * 0.16) * bounce
        + vec3f(0.035, 0.041, 0.05) * dark + mix(tint, vec3f(1.0), 0.7) * (0.83 * rim);
    return vec4f(sum / alpha, min(alpha, 0.97));
}

fn cup_shadow(p: Fragment) -> vec4f {
    let uv = p.data.yz * 1.48;
    let r2 = dot(uv, uv);
    let v = uv + vec2f(0.03, -0.035);
    let shade = 0.87 * cup_peak(dot(v, v) * 0.96) + 0.27 * cup_peak((r2 - 0.57) * 12.0);
    let caustic = cup_peak((r2 - 0.735) * 8.8) * (0.54 + 0.38 * uv.x);
    let hue = mix(vec3f(0.96, 0.74, 0.46), p.color.rgb, 0.63 * p.data.w);
    return vec4f(hue * caustic * 0.92, p.color.a * shade * (1.0 - smoothstep(0.94, 1.95, r2)));
}

fn cup_puddle(p: Fragment) -> vec4f {
    let v = p.data.yz;
    let r2 = dot(v, v);
    let edge = r2 + 0.105 * sin(dot(v, vec2f(7.0, 2.0))) + 0.075 * sin(dot(v, vec2f(-4.0, 7.0)))
        + 0.038 * cos(dot(v, vec2f(13.0, 6.0)));
    let rim = cup_peak((edge - 0.98) * 31.0);
    let ray = cup_peak((v.x + v.y * 0.19 - 0.5) * 11.0) + 0.52 * cup_peak((v.x + 0.56) * 29.0);
    let reflection = behind(p.pos.xy - vec2f(14.0 * v.x, 380.0 + 72.0 * v.y));
    let tint = p.color.rgb * (0.58 + 0.33 * r2);
    let shine = 0.035 + 0.41 * ray + rim * (0.18 + 0.29 * abs(v.y));
    let coverage = smoothstep(p.data.w, p.data.w + 1.0, p.pos.y) * (1.0 - smoothstep(0.968, 1.04, edge));
    return vec4f(tint + reflection * 0.32 + vec3f(shine), 0.86 * coverage);
}

// Сферический колпачок. Тёмная кромка вверху, отражение софтбокса
// в нижней части и компактная горячая точка на стороне лампы.
fn cup_bead(p: Fragment, wet: bool) -> vec4f {
    let uv = p.data.yz;
    let r2 = dot(uv, uv);
    if r2 > 1.0 { return vec4f(0.0); }
    let inv_size = 1.0 / max(p.data.w, 1.0);
    let fade = 1.0 - smoothstep(1.0 - 0.75 * inv_size, 1.0, r2);
    let light = uv + vec2f(0.32, 0.44);
    let spec = cup_peak(dot(light, light) * (14.0 - 9.0 * inv_size));
    let lower = max(0.0, 0.15 + 0.61 * uv.y + 0.18 * uv.x);
    let edge = r2 * r2;
    let shine = 0.025 + lower * (0.96 * edge + 0.3) + spec;
    let shadow = (0.10 + 0.52 * edge) * (1.0 - lower);
    if wet {
        let opacity = max(0.01, shadow + shine);
        let color = (vec3f(0.79, 0.91, 1.0) * shine + vec3f(0.10 * spec)) / opacity;
        return vec4f(color, min(0.96, opacity) * fade);
    }
    let col = mix(p.color.rgb, vec3f(1.0), 0.1 + 0.9 * spec);
    return vec4f(col * (1.0 - 0.77 * shadow) + vec3f(shine * 0.4), p.color.a * fade * min(1.0, 0.09 + 0.71 * edge + shine));
}

// Окрашивание луча происходит по всей толщине напитка. Сквозь тонкий
// слой у краёв видно больше зала, к центру нарастает насыщенность.
fn cup_soda(p: Fragment) -> vec4f {
    let u = clamp(p.data.y, -1.0, 1.0);
    let v = p.data.z;
    let t = screen.z;
    let path = sqrt(max(0.0, 1.0 - u * u));
    let hue = p.color.rgb;
    let shine = 0.25 * cup_peak((u + 0.47) * 3.3) + 0.28 * cup_peak((u - 0.58) * 4.5);
    let wave = sin(17.0 * u + 9.0 * v + t * 1.77) * cos(7.0 * u - 11.0 * v - t);
    let stripe = 0.5 + 0.32 * cos(16.0 * u + t * 1.6) + 0.18 * wave;
    let caustic = cup_peak((v - 0.092 - 0.038 * wave) * 11.0) * stripe;
    let meniscus = cup_peak((1.0 - v) * 95.0);
    let reverse = cup_soft(p.pos.xy + vec2f(-210.0 * u + wave * 2.0, 16.0 + v * 20.0), 6.2);
    let light = 0.55 + 0.39 * v + shine + 0.50 * caustic + 0.13 * abs(u);
    let trans = exp(-path * (vec3f(1.65) - hue * 1.32));
    let haze = (1.0 - p.data.w) * (0.04 * wave + 0.03 * sin(36.0 * v + 3.0 * u + t));
    let ink = hue * (light + haze) + vec3f(0.066 * shine + 0.14 * caustic + meniscus * 0.33);
    let col = ink * (0.99 - 0.08 * path) + reverse * trans * 0.23;
    return vec4f(col, min(0.94, 0.68 + 0.19 * (1.0 - v) + 0.18 * abs(u)));
}

fn cup_surface(p: Fragment) -> vec4f {
    let n = p.data.yz;
    let x = p.pos.x - screen.x * 0.5;
    let y = p.pos.y;
    let t = screen.z;
    let wave = sin(0.071 * x + 0.09 * y + t * 2.1) * cos(0.035 * x - 0.144 * y - t * 1.35);
    let deflect = vec2f(n.x, -n.y) * 215.0 + wave * vec2f(3.0, 4.0);
    let reflected = behind(vec2f(p.pos.x + x * 0.49, 0.45 * screen.y - y * 0.27) + deflect);
    let gleam = cup_peak((x * 0.013 + n.x * 3.8 - 0.34 + 0.075 * wave) * 3.1);
    let fresnel = 0.021 + 0.82 * pow(1.0 - clamp(abs(n.y), 0.0, 1.0), 5.0);
    let rim = cup_peak((p.data.w - 0.99) * 34.0);
    let body = p.color.rgb * (1.08 + wave * 0.035) + vec3f(0.113);
    let col = mix(body, reflected, min(0.63, 0.08 + fresnel)) + vec3f(0.23 * gleam + 0.42 * rim);
    return vec4f(col, p.color.a * (0.69 + 0.17 * rim));
}

fn cup_ice(p: Fragment) -> vec4f {
    let uv = p.data.yz;
    let plane = p.color.rgb * 2.0 - 1.0;
    if plane.z <= 0.0 { discard; }
    let fine = cup_noise(uv * 29.0);
    let coarse = cup_noise(uv * 4.0 + 7.3);
    let cloud = cup_noise(uv * 7.0 - 13.4) * 0.38 + coarse * 0.44 + fine * 0.18;
    let n = normalize(plane + vec3f(cloud - 0.5, fine - 0.5, 0.0) * 0.12);
    let facing = max(n.z, 0.0);
    let diffuse = max(dot(n, vec3f(-0.58, 0.76, 0.29)), 0.0);
    let fresnel = 0.025 + 0.975 * pow(1.0 - facing, 4.0);
    let submerged = (1.0 - smoothstep(-0.06, 0.075, p.data.w)) * smoothstep(0.0, 0.15, params.w);
    let tint = mix(vec3f(0.69, 0.85, 0.91), mix(vec3f(0.65, 0.84, 0.95), params.rgb, 0.45), submerged);
    let shift = vec2f(n.x, -n.y);
    let transmitted = cup_soft(p.pos.xy - shift * 66.0 + uv * 11.0, 2.6);
    let reflected = cup_soft(p.pos.xy + shift * 196.0 * facing, 2.2);
    let motif = dot(uv, vec2f(0.52, -0.84)) + 0.105 * (cloud - 0.55);
    let crack = cup_peak((motif + 0.29) * 48.0) + 0.74 * cup_peak((motif - 0.075 * sin(uv.y * 8.0) + 0.19) * 51.0);
    let frost = smoothstep(0.43, 0.78, cloud) * (1.0 - 0.45 * dot(uv, uv));
    let core = mix(transmitted, tint, 0.60 + 0.22 * frost) * (0.72 + 0.42 * diffuse + 0.13 * coarse);
    let flash = pow(max(dot(n, vec3f(-0.42, 0.49, 0.76)), 0.0), 32.0);
    let bar = cup_peak((n.x + 0.42) * 15.0) + 0.81 * cup_peak((n.x - 0.62) * 21.0);
    let bevel = smoothstep(0.75, 0.94, max(abs(uv.x), abs(uv.y)));
    let shine = 0.29 * crack + 0.16 * frost + 0.39 * flash + 0.32 * bar + bevel * (0.16 + 0.19 * diffuse);
    let glass = mix(core, reflected, 0.13 + 0.54 * fresnel);
    // Плавно сворачиваем самые светлые блики, сохраняя оттенок льда.
    let bright = glass + vec3f(shine + 0.48 * fresnel);
    let excess = max(vec3f(0.0), bright - 0.77);
    return vec4f(bright - excess + 0.23 * (1.0 - exp(-excess * 4.35)), 0.96);
}

fn cup_citrus(p: Fragment, peel: bool) -> vec4f {
    let uv = p.data.yz;
    let h = p.data.w;
    let lime = p.color.g > p.color.r;
    let skin = select(vec3f(0.95, 0.74, 0.41), vec3f(0.45, 0.68, 0.34), lime);
    if peel {
        let coord = uv * 40.0 + vec2f(2.6, 3.2) * h;
        let dimples = cup_noise(coord);
        let pores = cup_noise(coord * 0.6 - 0.5);
        let wax = 0.36 * smoothstep(0.70, 0.96, dimples) * (0.55 + 0.45 * h);
        return vec4f(p.color.rgb * skin * (0.68 + 0.41 * dimples + 0.14 * pores) + vec3f(wax), 1.0);
    }
    let r = length(uv);
    let angle = atan2(uv.y, uv.x + 0.00001);
    let fine = cup_noise(uv * 37.0);
    let mist = cup_noise(uv * 8.0 + 12.31);
    let hull = r + (mist - 0.5) * 0.033 + (fine - 0.5) * 0.009;
    let heart = smoothstep(0.053, 0.133, hull);
    let cells = angle * 1.59155 + 0.084 * sin(3.0 * angle) + 0.043 * sin(7.0 * angle)
              + 0.056 * (mist - 0.5) + 0.036 * hull;
    let seam = min(fract(cells), 1.0 - fract(cells)) * r;
    let segment = smoothstep(0.006, 0.032, seam);
    let fibers = cup_noise(vec2f(angle * 24.0 + r * 2.1, r * 8.0) + mist * 0.32);
    let deep = mix(p.color.rgb, vec3f(0.91, 0.74, 0.19), 0.18);
    let gold = mix(deep, vec3f(0.98, 0.96, 0.71), 0.068 + 0.38 * fibers);
    let flesh = gold * (0.73 + 0.32 * fibers + 0.12 * fine);
    let membrane = vec3f(0.98, 0.951, 0.77) * (0.85 + 0.16 * fine);
    let spec = 0.53 * smoothstep(0.65, 0.93, fibers) + 0.34 * smoothstep(0.76, 0.98, fine);
    let pulp = segment * heart * (1.0 - smoothstep(0.786, 0.84, hull));
    let slice = mix(membrane, flesh, pulp);
    let peel_shade = p.color.rgb * skin * (0.68 + fine * 0.42);
    let face = mix(slice, peel_shade, smoothstep(0.903, 0.966, hull));
    let light = h * (1.0 - 0.10 * uv.x + 0.046 * mist);
    return vec4f(face * light + vec3f(spec * pulp), 1.0);
}

fn cup_stream(p: Fragment) -> vec4f {
    let t = p.data.z;
    let phase = screen.z * 21.0 - 22.0 * t;
    let u = p.data.y + 0.071 * sin(1.7 * phase) + 0.04 * sin(23.0 * t - phase);
    let a = abs(u);
    let reflected = behind(p.pos.xy + vec2f(-72.0 * u, 21.0 * p.data.w));
    let spec = 0.76 * cup_peak((u - 0.47) * 8.0) + 0.84 * cup_peak((u + 0.85) * 14.0)
        + 0.27 * cup_peak((u + 0.29 + 0.12 * sin(phase)) * 17.0);
    let shine = spec * (0.83 + 0.17 * cos(phase)) + 0.22 * a * a * a;
    let body = p.color.rgb * (0.82 + 0.16 * u + 0.057 * sin(phase + 6.0 * u));
    return vec4f(body + reflected * 0.31 + vec3f(shine), min(0.98, 0.78 * p.color.a + 0.23 + 0.11 * spec));
}

fn shade_cup(p: Fragment) -> vec4f {
    let kind = u32(p.data.x + 0.5);
    switch kind {
        case 1u, 2u: { return cup_glass(p, kind == 2u); }
        case 3u: { return cup_shadow(p); }
        case 4u: { return cup_puddle(p); }
        case 5u, 6u: { return cup_bead(p, kind == 6u); }
        case 7u: { return cup_soda(p); }
        case 8u: { return cup_surface(p); }
        case 9u: { return cup_ice(p); }
        case 10u, 12u: { return cup_citrus(p, kind == 12u); }
        case 11u: { return cup_stream(p); }
        default: { return p.color; }
    }
}
