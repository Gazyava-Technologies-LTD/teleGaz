// Геометрия проецируется в системе координат игры. Растеризация,
// проверка видимости, материалы и оптика камеры выполняются на GPU.
@group(0) @binding(0) var<uniform> screen: vec4f;
@group(0) @binding(1) var<uniform> params: vec4f;
@group(0) @binding(2) var previous: texture_2d<f32>;
@group(0) @binding(3) var linear_clamp: sampler;
@group(0) @binding(4) var depth_map: texture_depth_2d;

struct Fragment {
    @builtin(position) pos: vec4f,
    @location(0) color: vec4f,
    @location(1) data: vec4f,
}

@vertex fn project(@location(0) p: vec3f, @location(1) color: vec4f, @location(2) data: vec4f) -> Fragment {
    let xy = (p.xy / screen.xy * 2.0 - 1.0) * vec2f(1.0,-1.0);
    return Fragment(vec4f(xy, 0.5 + p.z / 16.0, 1.0), vec4f(color.rgb / 255.0, color.a), data);
}

fn behind(xy: vec2f) -> vec3f {
    return textureSampleLevel(previous, linear_clamp, xy / screen.xy, 0.0).rgb;
}

@fragment fn material(p: Fragment) -> @location(0) vec4f {
    var hit = p;
    hit.pos = vec4f(p.pos.xy * (screen.y/f32(textureDimensions(previous).y)),p.pos.zw);
    if screen.w > 0.5 { return shade_person(hit); }
    return shade_cup(hit);
}

@vertex fn full_screen(@builtin(vertex_index) n: u32) -> @builtin(position) vec4f {
    let xy = vec2f(f32((n << 1u) & 2u), f32(n & 2u));
    return vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
}

fn read_z(p: vec2i) -> f32 {
    let scale = i32(textureDimensions(depth_map).y) / i32(screen.y);
    let clamped = clamp(p, vec2i(0), vec2i(screen.xy)-vec2i(1));
    return 16.0 * textureLoad(depth_map, clamped * scale + vec2i(scale/2), 0);
}

// В окрестности ровной щеки вклады соседей с разных сторон сокращаются.
// В уголке губ или под краем зуба свет закрыт с обеих сторон.
fn cavity(p: vec2i, delta: vec2i, z: f32) -> f32 {
    let a = clamp(read_z(p + delta) - z, -0.085, 0.085);
    let b = clamp(read_z(p - delta) - z, -0.085, 0.085);
    return max(0.0, a + b - 0.001);
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.299,0.587,0.114));
}

@fragment fn lens(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = pos.xy;
    let dx = vec2f(1.0,0.0);
    let dy = vec2f(0.0,1.0);
    let m = behind(p);
    let n = behind(p-dy);
    let s = behind(p+dy);
    let e = behind(p+dx);
    let w = behind(p-dx);
    let hi = max(max(luma(n),luma(s)),max(luma(e),luma(w)));
    let lo = min(min(luma(n),luma(s)),min(luma(e),luma(w)));
    // Смешиваем выборки вдоль контрастной кромки, сохраняя текстуру
    // материала и отдельные тонкие блики на ровных участках.
    var c = m;
    if f32(textureDimensions(previous).y) == screen.y && hi-lo > max(0.047, hi*0.12) {
        let grad = vec2f(luma(e)-luma(w),luma(s)-luma(n));
        let axis = vec2f(-grad.y,grad.x) * inverseSqrt(dot(grad,grad)+0.0001);
        let edge = (behind(p-axis*0.82) + behind(p+axis*0.82))*0.5;
        let softened = (n+s+e+w)*0.25;
        c = mix(m, mix(edge,softened,0.23),0.64);
    }
    let ip = vec2i(p);
    let z = read_z(ip);
    if screen.w > 0.5 && z > 0.01 {
        let tight = cavity(ip,vec2i(4,0),z) + cavity(ip,vec2i(0,4),z);
        let ambient = cavity(ip,vec2i(12,0),z) + cavity(ip,vec2i(0,12),z)
                    + cavity(ip,vec2i(9,9),z) + cavity(ip,vec2i(-9,9),z);
        let shade = min(0.38, tight*1.52 + ambient*0.74);
        c *= vec3f(1.0)-vec3f(0.78,0.94,1.0)*shade;
    }
    // В F5 фокус на передней части лица. Волосы и воротник вдали от
    // фокальной плоскости мягче. Фон зала уже размыт при запекании.
    if screen.w > 1.5 && z > 0.0 && z < 7.59 {
        let blur = smoothstep(0.41,1.35,8.0-z);
        let radius = 0.4 + 1.6*blur;
        let u = vec2f(0.951,0.309)*radius;
        let v = vec2f(-u.y,u.x);
        let disk = (behind(p+u)+behind(p-u)+behind(p+v)+behind(p-v)
                    +behind(p+0.45*(u+v))+behind(p-0.45*(u+v))
                    +behind(p+0.45*(u-v))+behind(p-0.45*(u-v)))*0.125;
        c = mix(c,disk,0.86*blur);
    }
    // Лёгкий ореол от ярких источников в объективе.
    let fringe = vec2f(3.2,1.6);
    let cross_axis = vec2f(-fringe.y,fringe.x);
    let glow = max(vec3f(0.0),behind(p+fringe)-0.69)
             + max(vec3f(0.0),behind(p-fringe)-0.69)
             + max(vec3f(0.0),behind(p+cross_axis)-0.69)
             + max(vec3f(0.0),behind(p-cross_axis)-0.69);
    c += glow * vec3f(0.047,0.037,0.03);
    let uv = (p-screen.xy*0.5) / screen.xy;
    let falloff = 1.012 - 0.235*dot(uv,uv);
    c = c * falloff;
    // Мягкая S-кривая в пространстве исходных тонов игры. Дизеринг
    // закреплён за пикселями и не мерцает при неподвижной камере.
    c += 0.14*c*(1.0-c)*(2.0*c-1.0);
    let dither = fract(52.982 * fract(dot(p,vec2f(0.06711056,0.00583715)))) - 0.5;
    return vec4f(c + dither/255.0,1.0);
}
