struct AuroraUniforms {
    time_secs: f32,
    mx: f32,
    my: f32,
    accent_hue_deg: f32,
    width: f32,
    height: f32,
    is_light: f32,
    _pad: f32,
};

@group(0) @binding(0)
var<uniform> u: AuroraUniforms;

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    var out: VertexOut;
    let p = pos[idx];
    out.clip_pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn hash21(p: vec2<f32>) -> f32 {
    let cell = bitcast<vec2<u32>>(vec2<i32>(p));
    var h = cell.x * 1664525u + cell.y * 1013904223u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    return f32(h >> 8u) / 16777216.0;
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u2 = f * f * (3.0 - 2.0 * f);
    let a = hash21(i + vec2<f32>(0.0, 0.0));
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u2.x), mix(c, d, u2.x), u2.y);
}

fn fbm4(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var sum = 0.0;
    var amp = 0.5;
    for (var i = 0; i < 4; i = i + 1) {
        sum = sum + amp * value_noise(p);
        p = p * 2.03 + vec2<f32>(13.7, 7.3);
        amp = amp * 0.5;
    }
    return sum;
}

fn oklch_to_linear_srgb(l: f32, c: f32, h_deg: f32) -> vec3<f32> {
    let h = radians(h_deg);
    let a = c * cos(h);
    let b = c * sin(h);
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.2914855480 * b;
    let ll = l_ * l_ * l_;
    let ml = m_ * m_ * m_;
    let sl = s_ * s_ * s_;
    return clamp(vec3<f32>(
         4.0767416621 * ll - 3.3077115913 * ml + 0.2309699292 * sl,
        -1.2684380046 * ll + 2.6097574011 * ml - 0.3413193965 * sl,
        -0.0041960863 * ll - 0.7034186147 * ml + 1.7076147010 * sl
    ), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = vec2<f32>(in.uv.x * 4.0, in.uv.y);
    let t = u.time_secs * 0.18;
    let n = fbm4(p * vec2<f32>(1.6, 0.9) + vec2<f32>(t, -t * 0.6));
    let delta = p - vec2<f32>(u.mx * 4.0, u.my);
    let glow = exp(-dot(delta, delta) * 2.5);
    let rise = smoothstep(0.24, 0.78, in.uv.x);
    let wave = p.y - 0.5 - 0.22 * sin(p.x * 2.5 + t) - 0.42 * (n - 0.46);
    let iris_gain = 0.008 + rise * (0.075 + 0.52 * exp(-abs(wave) * 5.5) + 0.26 * glow);
    let edge = wave + 0.15 + 0.13 * cos(p.x * 3.0 - t);
    let cyan_gain = rise * (0.34 * exp(-abs(edge) * 9.0) + 0.52 * exp(-abs(edge) * 95.0));
    let light = u.is_light > 0.5;
    let rotation = u.accent_hue_deg - 238.0;
    let iris = select(oklch_to_linear_srgb(0.631434, 0.176447, 275.452 + rotation),
                      oklch_to_linear_srgb(0.543780, 0.197598, 273.253 + rotation), light);
    let cyan = oklch_to_linear_srgb(0.78, 0.14, u.accent_hue_deg - 28.0);
    let dark_base = vec3<f32>(0.004025, 0.004777, 0.006995);
    let light_base = vec3<f32>(0.955973, 0.964686, 0.982251);
    let rgb = select(dark_base + iris * iris_gain + cyan * cyan_gain,
                     light_base - (1.0 - iris) * iris_gain * 0.62 - (1.0 - cyan) * cyan_gain * 0.48, light);
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
