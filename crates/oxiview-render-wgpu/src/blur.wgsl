// Each invocation filters one output texel. Origin locates that texel in the
// input texture, so a local panel only allocates its bounds and vertical halo.
struct Kernel {
    origin: vec2<i32>,
    axis: vec2<i32>,
    weights: array<f32>,
}
@group(0) @binding(1) var input_color: texture_2d<f32>;
@group(0) @binding(2) var output_color: texture_storage_2d<rgba16float, write>;
@group(0) @binding(0) var<storage, read> kernel: Kernel;

@compute @workgroup_size(16, 4)
fn convolve(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(output_color)) { return; }
    let pixel = vec2<i32>(id.xy) + kernel.origin;
    let last = vec2<i32>(textureDimensions(input_color)) - 1;
    var result = textureLoad(input_color, pixel, 0) * kernel.weights[0];
    // The axis is constant across the dispatch. Clamp only the coordinate
    // that can leave the source, keeping the symmetric tap order unchanged.
    if kernel.axis.x != 0 {
        for (var i = 1u; i < arrayLength(&kernel.weights); i++) {
            let left = textureLoad(input_color, vec2(max(pixel.x - i32(i), 0), pixel.y), 0);
            let right = textureLoad(input_color, vec2(min(pixel.x + i32(i), last.x), pixel.y), 0);
            result += (left + right) * kernel.weights[i];
        }
    } else {
        for (var i = 1u; i < arrayLength(&kernel.weights); i++) {
            let top = textureLoad(input_color, vec2(pixel.x, max(pixel.y - i32(i), 0)), 0);
            let bottom = textureLoad(input_color, vec2(pixel.x, min(pixel.y + i32(i), last.y)), 0);
            result += (top + bottom) * kernel.weights[i];
        }
    }
    textureStore(output_color, id.xy, result);
}

struct Composite {
    origin: vec2<u32>,
    mode: u32,
    has_mask: u32,
    opacity: f32,
    source_origin: vec2<u32>,
    tint: vec3<f32>,
}
@group(0) @binding(0) var<storage, read> composition: Composite;
@group(0) @binding(3) var backdrop: texture_2d<f32>;
@group(0) @binding(4) var mask: texture_2d<f32>;

// All channels stay premultiplied and linear, including partially covered clips.
fn over(s: vec4<f32>, d: vec4<f32>, mode: u32) -> vec4<f32> {
    if mode == 0u { return s + (1.0 - s.a) * d; }
    if mode == 6u { return min(s + d, vec4<f32>(1.0)); }
    let a = s.rgb / max(s.a, 1e-12);
    let b = d.rgb / max(d.a, 1e-12);
    var blend = a * b;
    switch mode {
        case 2u: { blend = a + b - a * b; }
        case 3u: { blend = select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, b <= vec3<f32>(0.5)); }
        case 4u: { blend = min(a, b); }
        case 5u: { blend = max(a, b); }
        default: {}
    }
    return vec4<f32>((1.0 - d.a) * s.rgb + (1.0 - s.a) * d.rgb + s.a * d.a * blend,
                     s.a + d.a - s.a * d.a);
}
@compute @workgroup_size(16, 4)
fn composite(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(output_color)) { return; }
    let old = textureLoad(backdrop, id.xy + composition.origin, 0);
    let filtered = textureLoad(input_color, id.xy + composition.source_origin, 0);
    var coverage = 1.0;
    if composition.has_mask != 0u { coverage = textureLoad(mask, id.xy, 0).a; }
    var result = filtered;
    // Backdrop filtering replaces the covered pixels, including their alpha.
    if composition.mode == 8u {
        result = over(vec4<f32>(composition.tint * filtered.a, filtered.a), old, 0u);
    } else if composition.mode != 7u {
        result = over(filtered * composition.opacity, old, composition.mode);
    }
    textureStore(output_color, id.xy, mix(old, result, coverage));
}

// Stage the row and its halo once per group without reordering any sums.
var<workgroup> line: array<vec4f, 256>;
@compute @workgroup_size(128)
fn tiled(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let step = kernel.axis;
    let start = i32(group.x * 128u) * step + i32(group.y) * step.yx;
    let pos = start + i32(lane) * step;
    let p = pos + kernel.origin;
    let last = vec2i(textureDimensions(input_color)) - 1;
    let radius = arrayLength(&kernel.weights) - 1u;
    line[lane] = textureLoad(input_color, clamp(p - i32(radius)*step, vec2i(0), last), 0);
    if lane < 2u*radius {
        line[lane+128u] = textureLoad(input_color,clamp(p + i32(128u-radius)*step, vec2i(0),last),0);
    }
    workgroupBarrier();
    if any(vec2u(pos) >= textureDimensions(output_color)) { return; }
    let j = lane+radius;
    var result = line[j] * kernel.weights[0];
    for (var i = 1u; i <= radius; i++) {
        result += (line[j-i] + line[j+i]) * kernel.weights[i];
    }
    textureStore(output_color,pos,result);
}
