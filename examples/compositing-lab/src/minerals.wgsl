struct Vertex { @builtin(position) position: vec4f, @location(0) color: vec3f };
@group(0) @binding(0) var<uniform> camera: vec4f;

@vertex fn project(@location(0) p: vec3f, @location(1) rgb: vec3f) -> Vertex {
    let forward = p.x * sin(camera.x) + p.z * cos(camera.x);
    let height = p.y - 0.47;
    let position = vec4f(
        (p.x * cos(camera.x) - p.z * sin(camera.x)) * 0.52 / camera.z,
        (height * cos(camera.y) - forward * sin(camera.y)) * 0.52,
        0.5 - (forward * cos(camera.y) + height * sin(camera.y)) * 0.065, 1.0);
    let linear = select(rgb / 12.92, pow((rgb + 0.055) / 1.055, vec3f(2.4)), rgb > vec3f(0.04045));
    return Vertex(position, select(rgb, linear, camera.w > 0.5));
}
@fragment fn shade(input: Vertex) -> @location(0) vec4f {
    return vec4f(input.color, 1.0);
}
