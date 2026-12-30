// Поля идут в том же порядке, что и три строки массива в Room::paint.
struct Camera {
    angles: vec4f, // sin и cos для горизонтального и вертикального углов
    lens: vec4f,   // центр кадра, фокус в пикселях, масштаб грани
    bar: vec4f,    // основание стакана, край стойки, толщина, видимость
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var room_map: texture_2d_array<f32>;
@group(0) @binding(2) var oak: texture_2d<f32>;
@group(0) @binding(3) var linear_repeat: sampler;

@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let positions = array(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
    return vec4f(positions[index], 0., 1.);
}

fn face(xy: vec2f, depth: f32, layer: i32) -> vec3f {
    let uv = vec2f(0.5) + xy * (camera.lens.w / abs(depth));
    return textureSampleLevel(room_map, linear_repeat, uv, layer, 0.).rgb;
}

// Система осей совпадает с restaurant::to_face. Поля соседних граней
// перекрываются. Вблизи границ усредняем их, чтобы убрать видимый шов.
fn environment(ray: vec3f) -> vec3f {
    let a = abs(ray);
    let dominance = a / max(max(a.x, a.y), a.z);
    let weight = smoothstep(vec3f(0.98), vec3f(1.), dominance);
    var color = vec3f(0.);
    if weight.z > 0. {
        let uv = vec2f(ray.x * sign(ray.z), -ray.y);
        color += weight.z * face(uv, ray.z, select(0, 1, ray.z < 0.));
    }
    if weight.x > 0. {
        let uv = vec2f(ray.z * sign(ray.x), -ray.y);
        color += weight.x * face(uv, ray.x, select(2, 3, ray.x < 0.));
    }
    if weight.y > 0. {
        let uv = vec2f(ray.x, ray.z * sign(ray.y));
        color += weight.y * face(uv, ray.y, select(4, 5, ray.y < 0.));
    }
    return color / (weight.x + weight.y + weight.z);
}

fn bell(x: f32) -> f32 {
    let t = 1. / (1. + x * x);
    return t * t;
}

// Поворачиваем точки пересечения луча с поверхностью в координаты дерева.
fn world(x: f32, z: f32) -> vec2f {
    let sn = camera.angles.x;
    let cs = camera.angles.y;
    return vec2f(x * cs + z * sn, z * cs - x * sn);
}

fn oak_sample(xy: vec2f) -> f32 {
    return textureSampleLevel(oak, linear_repeat, xy / 512., 0.).r;
}

fn front(x: f32, d: f32, t: f32, light: vec3f) -> vec3f {
    let thickness = camera.bar.z;
    let z = 314. + (d - thickness) * 2.65;
    let wood = oak_sample(world(x, z));
    if t >= thickness - 3. {
        return vec3f(15., 10., 11.) / 255.;
    }
    if t >= 6. {
        let groove = fract((x + camera.angles.x * 228.) / 15.) * 15.;
        let intensity = 0.42 + 0.58 * smoothstep(1.05, 2.15, groove);
        return vec3f(41., 22., 17.) * (intensity / 255.) + light * (wood * 0.08);
    }
    let brass = vec3f(204., 139., 74.) + vec3f(38., 48., 32.) * bell(t - 0.4);
    return mix(brass, vec3f(58., 34., 17.), smoothstep(2.4, 3.6, t)) / 255.;
}

fn counter(x: f32, z: f32, ray: vec3f, light: vec3f) -> vec3f {
    let uv = world(x, z) * vec2f(0.72, 0.69) + vec2f(0., 108.);
    let wood = oak_sample(uv);
    // Угол отражения лака меняется по рисунку волокон. На скользящих
    // углах отражение ресторана усиливается согласно формуле Шлика.
    let du = wood - oak_sample(uv + vec2f(1., 0.));
    let dv = wood - oak_sample(uv + vec2f(0., 1.));
    let n = normalize(vec3f(du * 0.22, 1., dv * 0.41));
    let incident = normalize(ray);
    let reflection = environment(reflect(incident, n));
    let f = 1. - clamp(dot(-incident, n), 0., 1.);
    let fresnel = 0.038 + 0.962 * f * f * f * f * f;
    let base = light * wood + vec3f(8., 6., 5.) / 255.;
    var color = mix(base, reflection, fresnel * 0.69);
    // Медный кант и чёрная вставка идут по периметру столешницы.
    let radius = length(vec2f(x, z));
    let highlight = 0.76 + 0.57 * light.r + 0.19 * reflection.r;
    color = mix(color, vec3f(122., 76., 39.) * (highlight / 255.), smoothstep(409., 411., radius));
    color = mix(color, vec3f(40., 22., 14.) / 255., smoothstep(413., 415., radius));
    return mix(color, vec3f(151., 96., 48.) * (highlight / 255.), smoothstep(424., 426., radius));
}

@fragment
fn project_room(@builtin(position) sample_pos: vec4f) -> @location(0) vec4f {
    // Знак отличает бар от гостя. Модуль задаёт масштаб суперсэмплинга.
    let pixel = sample_pos.xy / abs(camera.bar.w);
    let sn = camera.angles.x;
    let cs = camera.angles.y;
    let sp = camera.angles.z;
    let cp = camera.angles.w;
    let focus = camera.lens.z;
    let xy = pixel.xy - camera.lens.xy;
    let ray = vec3f(-sn * cp, -sp, -cs * cp) * focus
            + vec3f(cs, 0., -sn) * xy.x + vec3f(sn * sp, -cp, cs * sp) * xy.y;
    if camera.bar.w > 0. {
        let u = xy.x / 540.;
        let amber = bell((u + 0.33 + sn * 0.38) * 6.);
        let blue = bell((u - 0.36 + sn * 0.22) * 6.);
        let light = vec3f(0.52, 0.305, 0.188) + vec3f(0.31, 0.19, 0.067) * amber
                  + vec3f(0.057, 0.19, 0.285) * blue;
        let horizon = camera.lens.y - focus * sp / cp;
        // Вертикальная облицовка заканчивается ровно там, где плоскость
        // среза пересекает обод. При наклоне камеры её ширина меняется.
        let edge = camera.bar.y - min(40., xy.x * xy.x * 0.0001);
        let t = pixel.y - edge;
        if t >= -0.5 {
            let edge_inv = 1. / (edge - horizon);
            let u_edge = xy.x * (camera.bar.x - horizon) * edge_inv;
            let v_edge = (edge - camera.bar.x) * focus * edge_inv / cp;
            let beyond = length(vec2f(u_edge, v_edge)) - 430.;
            let shadow = 0.64 * (1. - smoothstep(-1., 23., max(beyond, t - camera.bar.z)));
            let floor_color = environment(ray) * (1. - shadow);
            let mask = 1. - smoothstep(-0.65, 0.65, max(beyond, t - camera.bar.z));
            let trim = front(xy.x, pixel.y - camera.bar.y, t, light);
            var color = mix(floor_color, trim, mask);
            if t < 0.5 && beyond < 0. {
                color = mix(counter(u_edge, v_edge, ray, light), color, smoothstep(-0.5, 0.5, t));
            }
            return vec4f(color, 1.);
        }
        let inv = 1. / max(pixel.y - horizon, 1.);
        let x = xy.x * (camera.bar.x - horizon) * inv;
        let z = (pixel.y - camera.bar.x) * focus * inv / cp;
        let radius = length(vec2f(x, z));
        if radius <= 431. {
            var color = counter(x, z, ray, light);
            if radius > 429. {
                color = mix(color, environment(ray), smoothstep(429., 431., radius));
            }
            return vec4f(color, 1.);
        }
    }
    return vec4f(environment(ray), 1.);
}
