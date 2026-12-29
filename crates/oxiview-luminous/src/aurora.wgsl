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
        p = p * 2.02;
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

fn to_srgb(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v,vec3<f32>(1.0/2.4))-0.055,12.92*v,v<=vec3<f32>(0.0031308));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let uv=vec2<f32>(in.uv.x,1.0-in.uv.y);
    let t=u.time_secs*0.28;
    let q=vec2<f32>(fbm4(uv*2.4+vec2<f32>(t,-t*0.6)),fbm4(uv*2.4+vec2<f32>(-t*0.5,t*0.8)));
    let f=fbm4(uv*2.8+q*1.45);
    let delta=in.uv-vec2<f32>(u.mx,u.my);
    let ptr=exp(-dot(delta,delta)*9.5);
    let vignette=1.0-smoothstep(0.15,1.15,length((uv-vec2<f32>(0.5,0.45))*vec2<f32>(1.15,1.45)));
    let light=u.is_light>0.5;
    let strength=smoothstep(0.28,0.82,f)*(0.28+0.34*ptr)*vignette*select(0.85,0.32,light);
    let rotation=u.accent_hue_deg-238.0;
    let hue_mix=sin(rotation*0.04)*0.5+0.5;
    let iris=to_srgb(select(oklch_to_linear_srgb(0.631434,0.176447,275.452+rotation),
                            oklch_to_linear_srgb(0.543780,0.197598,273.253+rotation),light));
    let cold=mix(iris,vec3<f32>(0.13,0.82,0.93),smoothstep(0.22,0.78,f+hue_mix*0.18));
    let col=mix(cold,vec3<f32>(0.06,0.72,0.50),smoothstep(0.55,0.95,q.x)*0.45);
    let base=select(vec3<f32>(13.0,15.0,20.0),vec3<f32>(250.0,251.0,253.0),light)/255.0;
    let grain=(hash21(floor(in.clip_pos.xy))-0.5)*0.016;
    let rgb=clamp(base*(1.0-0.95*strength)+col*strength+grain,vec3<f32>(0.0),vec3<f32>(1.0));
    let linear=select(pow((rgb+0.055)/1.055,vec3<f32>(2.4)),rgb/12.92,rgb<=vec3<f32>(0.04045));
    return vec4<f32>(linear,1.0);
}
