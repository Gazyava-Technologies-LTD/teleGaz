// Подача напитка. Для лица .data.xyz хранит координаты исходной сетки,
// для прозрачных поверхностей — нормаль в плоскости экрана и толщину.
// .data.w — материал одной грани (соответствует Vertex::material в guest.rs).
fn person_hash(q: vec2f) -> f32 {
    var p = fract(vec3f(q.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    p += vec3f(dot(p, p.yzx + vec3f(33.33)));
    return fract((p.x + p.y) * p.z);
}

fn person_noise(q: vec2f) -> f32 {
    let i = floor(q);
    let r = fract(q);
    let t = r * r * (3.0 - 2.0 * r);
    return mix(
        mix(person_hash(i), person_hash(i + vec2f(1,0)), t.x),
        mix(person_hash(i + vec2f(0,1)), person_hash(i + vec2f(1,1)), t.x),
        t.y) - 0.5;
}

fn person_spot(d: vec2f) -> f32 {
    return exp(-dot(d, d));
}

// Широкий лоб блика на коже, более острый на влажных участках.
// Координаты в системе камеры используются только для направления взгляда.
// Источники света и геометрия остаются в системе координат ресторана.
fn person_skin(p: Fragment, fair: bool) -> vec3f {
    let at = p.data.xyz;
    let x = abs(at.x);
    let y = at.y;
    let z = at.z;
    let front = smoothstep(0.42, 0.84, z);
    let macro_lens = params.w;
    let view = vec3f(-params.x, 0.8163 * macro_lens * params.y,
        (1.0 - 0.4223 * macro_lens) * params.y);
    let n = normalize(p.color.xyz * 2.0 - 1.0);
    let key = normalize(vec3f(-0.49, 0.74, 0.46));
    let half_way = normalize(key + view);
    let light = dot(n,key);
    let cheek = front * person_spot(vec2f((x - 0.44) * 4.2, (y - 0.02) * 4.1));
    let eye = front * person_spot(vec2f((x - 0.30) * 4.9, (y - 0.286) * 10.1));
    let nose = front * person_spot(vec2f(x * 6.0, (y + 0.113) * 8.0));
    let nostril = (1.0 - smoothstep(0.21, 2.43,
        pow(abs((x - 0.095) * 17.0),2.0) + pow(abs((y + 0.154) * 38.0),2.0)))
        * smoothstep(1.0,1.099,z);
    let lip_depth = z + 1.6*x*x;
    let lip = (1.0 - smoothstep(0.158,0.298,x))
        * (1.0 - smoothstep(-0.333,-0.263,y)) * smoothstep(-0.555,-0.449,y)
        * smoothstep(0.97,1.055,lip_depth);
    let inside = (1.0 - smoothstep(0.23,0.40,x))
        * (1.0 - smoothstep(-0.27,-0.13,y)) * smoothstep(-0.583,-0.503,y)
        * (1.0 - smoothstep(1.00,1.09,lip_depth));
    let temple = smoothstep(0.42, 0.58, y - 0.57 * z) * smoothstep(0.08,0.3,y);
    let neck = 1.0 - smoothstep(-0.96,-0.55,y);

    // Три пространственные частоты дают крупный тон, россыпь веснушек
    // и поры. Разреженные участки румянца теплее основного тона.
    let uv = at.xy + vec2f(at.x * (1.04-z) * 0.55, z * 0.064);
    let mottling = person_noise(uv * 19.0);
    let grain = person_noise(uv * 148.0);
    let micro = person_noise(uv * 423.0);
    let freckles = smoothstep(0.32,0.58,grain + mottling * 0.38)
        * smoothstep(0.13,0.43,x) * front;
    let pores = 0.027 * micro + 0.021 * grain + 0.025 * mottling;
    var skin = select(vec3f(0.671,0.400,0.291), vec3f(0.903,0.632,0.500), fair);
    skin = mix(skin, vec3f(0.845,0.33,0.26), cheek * 0.30 + nose * 0.17);
    skin = skin + vec3f(pores) + vec3f(0.024,-0.008,-0.018) * mottling
        - vec3f(0.067,0.093,0.10) * freckles;
    skin *= 1.0 - 0.17 * eye - 0.155 * neck;
    let hair = select(vec3f(0.102,0.077,0.077), vec3f(0.20,0.10,0.078), fair);
    skin = mix(skin, hair, temple);

    // Складки расходятся от уголков, на верхней и нижней губе
    // у них разная ширина и разная доля зеркального отражения.
    let crease_uv = vec2f((at.x * (1.0 - 0.65 * abs(y+0.39))) * 215.0
        + 0.72 * grain + 0.94 * mottling, 23.0*y);
    let crease = person_noise(crease_uv);
    let rose = select(vec3f(0.545,0.235,0.221), vec3f(0.719,0.313,0.308), fair);
    let lips = rose + vec3f(0.052 * crease + 0.033 * micro + 0.032 * mottling);
    skin = mix(skin, lips, lip);

    // Румяный полутон моделирует рассеяние в коже. На границе света
    // красный канал затухает медленнее синего. Холодная кромка от окна.
    let soft = vec3f(0.42,0.26,0.22);
    let wrapped = max(vec3f(0.), vec3f(light) + soft) / (1.0 + soft);
    let rim = pow(max(dot(n,vec3f(0.86,0.42,-0.28)),0.0),3.0);
    let side = pow(1.0 - min(1.0,abs(dot(n, view))),3.0);
    let reflected = vec3f(0.22,0.38,0.51) * rim + vec3f(0.21,0.128,0.116) * side;
    let bounced = vec3f(0.476,0.441,0.452) + vec3f(light * 0.063);
    let shadow = (1.0 - 0.25 * (1.0 - smoothstep(-1.16,-0.87,y)) * smoothstep(0.06,0.62,z));
    var rgb = skin * (bounced + 0.605 * wrapped) * shadow + reflected;
    let wet = lip * (1.0 - smoothstep(-0.436,-0.366,y));
    let dot_h = clamp(dot(n,half_way),0.0,1.0);
    let gloss = 0.080 + 0.08 * nose + 0.06 * cheek + 0.087 * lip;
    let highlight = pow(dot_h,26.) * gloss * (1.0 + 0.52 * micro + 0.29 * grain);
    let flakes = smoothstep(0.03,0.43,0.68 * crease + 0.68 * micro + 0.28 * grain);
    let glint = pow(dot_h, 72.0) * (0.046 + lip * 0.129) + wet * flakes
        * (0.05 + 0.129 * smoothstep(0.2,0.88,n.y));
    rgb += vec3f(1.0,0.939,0.882) * (highlight + glint) * (1.0-temple);
    return mix(rgb, vec3f(0.138,0.034,0.043), max(inside,0.70 * nostril));
}

fn person_tooth(col: vec3f, uv: vec3f) -> vec3f {
    let x = uv.x;
    let v = uv.y;
    let groove = smoothstep(0.61,1.0,abs(x));
    let edge = 1.0 - smoothstep(0.0,0.22,v);
    let glint = person_spot(vec2f((x+0.22)*6.8,(v-0.31)*6.1));
    let stripe = person_noise(vec2f(x*9.0,2.1*v));
    let enamel = col * (1.0 - 0.142 * groove - 0.11 * smoothstep(0.42,1.0,v))
        + vec3f(0.006,0.018,0.031) * edge;
    return enamel * (1.0 + stripe * 0.026) + vec3f(0.062,0.059,0.052) * glint;
}

fn person_tongue(col: vec3f, n: vec3f) -> vec3f {
    let texture_uv = n.xy + vec2f(0.,0.42*n.z);
    let grain = person_noise(texture_uv * 92.);
    let mottling = person_noise(texture_uv * 21.);
    let spots = smoothstep(0.08,0.41,grain + 0.35 * mottling);
    let damp = person_spot(vec2f((n.x+0.28)*2.75,(n.y-0.61)*3.3));
    let ambient = 0.54 + 0.46 * smoothstep(0.12,0.88,n.z);
    return col * (ambient + grain*0.066 + mottling*0.072)
        + vec3f(1.0,0.87,0.81) * damp * (0.008 + spots * 0.177);
}

// Для обеих стенок стекла используем модуль косинуса угла падения.
fn person_optic(p: Fragment, glass: bool) -> vec4f {
    let n = p.data.xy;
    let radius = p.data.z;
    let cosine = sqrt(max(1.0-dot(n,n),0.0));
    let fresnel_0 = select(0.0204,0.04,glass);
    let fresnel = fresnel_0 + (1.-fresnel_0) * pow(1.0-cosine,5.0);
    let offset = vec2f(-n.x,n.y) * radius * (0.60 + 0.80*cosine);
    let bg = behind(p.pos.xy + offset);
    let warm = dot(n,vec2f(0.44,-0.80)) + 0.39*cosine;
    let cool = dot(n,vec2f(0.72,0.37)) - 0.42*cosine;
    let line = dot(n,vec2f(0.71,-0.55)) - 0.48*cosine;
    let lamp = vec3f(1.0,0.84,0.65) / (1.0 + warm*warm*190.0);
    let window = vec3f(0.55,0.82,1.0) / (1.0 + cool*cool*115.0);
    let stripe = vec3f(1.0,0.98,0.92) / (1.0 + line*line*620.0);
    let light = lamp + window + stripe;
    let wall = vec3f(0.34,0.49,0.56) + vec3f(0.48,0.41,0.32)*max(0.,n.y);
    if glass {
        // На обращённых к нам участках стенки ослабляем вклад преломления,
        // чтобы не перекрыть цвет напитка за прозрачным стеклом.
        let rim = 1.0 - smoothstep(6.5,7.4,radius);
        let opacity = clamp(0.23 + rim * 0.65 + length(light)*0.27 + fresnel,0.,1.);
        let c = mix(bg*0.94 + vec3f(0.012,0.031,0.052),wall,fresnel);
        return vec4f(c + 0.64*light, p.color.a*opacity);
    }
    let tint = p.color.rgb;
    let absorption = exp(-vec3f(1.23)*(1.02 - 0.88*tint) * cosine);
    let trans = mix(bg*absorption,tint,0.39 + 0.21*cosine)
        * (0.82 + 0.14*n.y + 0.11*cosine);
    return vec4f(mix(trans,mix(wall,tint,0.28),fresnel) + light*0.68,p.color.a);
}

fn shade_person(p: Fragment) -> vec4f {
    let id = i32(round(p.data.w));
    let q = p.data.xyz;
    var c = p.color.rgb;
    switch id {
        case 1, 2: { c = person_skin(p, id == 2); }
        case 3: { c = person_tooth(c,q); }
        case 4: { c = person_tongue(c,q); }
        case 5: {
            let shade = person_spot(vec2f(q.x*1.52, (q.y-0.14)*1.32));
            c *= 0.96 - 0.79 * shade + 0.044 * person_noise(q.xy * 59.);
        }
        case 6: {
            let ribs = sin(q.x*142. + 0.48*sin(q.y*73.));
            c *= 0.92 + 0.07*ribs + 0.054*person_noise(q.xy*173.);
        }
        case 7: { c *= 1.0 - 0.26*smoothstep(-0.03,0.79,q.y); }
        case 8: {
            let r = length(q.xy);
            let spoke = person_noise(vec2f(atan2(q.y,q.x)*38., r*5.));
            c *= 1.0 + 0.52*spoke - 0.55*smoothstep(0.66,0.94,r);
            c += vec3f(0.18,0.136,0.06)*person_spot(vec2f(q.x*1.55,(q.y+0.39)*2.65));
        }
        case 9: {
            let rim = smoothstep(0.58,0.99,length(q.xy));
            let sun = person_spot(vec2f(3.0*(q.x+0.4),q.y-0.29));
            c = c * (0.83 + 0.19*q.z + 0.22*rim) + vec3f(0.064,0.046,0.021)*sun;
        }
        case 10, 11: { return person_optic(p, id == 10); }
        case 12: {
            let rr = dot(q.xy,q.xy);
            let shine = person_spot((q.xy + vec2f(0.28,0.34))*4.35);
            let bg = behind(p.pos.xy - q.xy*q.z);
            c = mix(bg,c,0.57) * (0.81 + 0.14*q.y)
                + vec3f(0.996,0.963,0.92) * (shine + 0.75*rr*rr);
            return vec4f(c,p.color.a*(1.0-smoothstep(0.71,1.,rr)));
        }
        case 13: {
            let glow = max(0.0,1.0-dot(q.xy,q.xy));
            return vec4f(behind(p.pos.xy) + c, p.color.a * glow * glow);
        }
        case 14: {
            let lock = person_noise(vec2f(q.x + q.z*0.42 + q.y*0.04,q.y*0.058)*342.0);
            c *= 1.0 + 0.34*lock;
        }
        default: {}
    }
    return vec4f(c,p.color.a);
}
