//! Orthographic mineral study shared by the GPU and software depth renderers.

use oxiview::{PixelSize, RgbaImage};
use std::f32::consts::TAU;

pub(crate) type Vec3 = [f32; 3];
pub(crate) const BACKGROUND: [u8; 3] = [20, 31, 53];

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    pub yaw: f32,
    pub pitch: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 0.42,
            pitch: 0.34,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Face {
    pub points: [Vec3; 3],
    pub color: [u8; 3],
}

impl Camera {
    fn project(self, [x, y, z]: Vec3, aspect: f32) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let forward = x * s + z * c;
        let height = y - 0.47;
        [
            (x * c - z * s) * 0.52 / aspect,
            (height * cp - forward * sp) * 0.52,
            0.5 - (forward * cp + height * sp) * 0.065,
        ]
    }
}

/// Generate hexagonal basalt columns and faceted crystal terminations in world space.
pub(crate) fn faces() -> &'static [Face] {
    static MESH: std::sync::LazyLock<Vec<Face>> = std::sync::LazyLock::new(build_mesh);
    &MESH
}
fn build_mesh() -> Vec<Face> {
    let mut faces = Vec::with_capacity(1100);
    let mut triangle = |points: [Vec3; 3], color| faces.push(Face { points, color });
    // Keep the survey grid just below the basalt so depth testing hides it under the columns.
    for line in -7..=7 {
        let axis = line as f32 * 0.55;
        let strip = [
            [axis - 0.010, -0.53, -4.],
            [axis + 0.010, -0.53, -4.],
            [axis + 0.010, -0.53, 4.],
            [axis - 0.010, -0.53, 4.],
        ];
        for side in [[0, 1, 2], [0, 2, 3]] {
            let points = side.map(|i| strip[i]);
            triangle(points, [38, 53, 72]);
            triangle(points.map(|[x, y, z]| [z, y, x]), [38, 53, 72]);
        }
    }
    for q in -3_i32..=3 {
        for r in -3_i32..=3 {
            if (q + r).abs() > 3 {
                continue;
            }
            let x = 0.58 * (q as f32 + r as f32 * 0.5);
            let z = 0.50 * r as f32;
            let top = -0.25 + ((q * q + 3 * r * r) % 5) as f32 * 0.025;
            prism(
                &mut triangle,
                [x, top, z],
                0.326,
                -0.52,
                top + 0.015,
                [76, 102, 135],
            );
        }
    }
    for (x, z, r, h, color) in [
        (-0.35, 0.12, 0.52, 1.55, [99, 210, 211]),
        (0.29, -0.46, 0.42, 1.11, [115, 152, 239]),
        (0.72, 0.31, 0.32, 0.73, [238, 165, 115]),
        (-0.89, -0.36, 0.28, 0.64, [98, 170, 201]),
        (0.16, 0.68, 0.23, 0.49, [144, 223, 210]),
        (-0.72, 0.76, 0.14, 0.26, [196, 183, 234]),
    ] {
        prism(&mut triangle, [x, h * 0.65, z], r, -0.25, h, color);
    }
    faces
}

fn prism(
    emit: &mut impl FnMut([Vec3; 3], [u8; 3]),
    [x, shoulder, z]: Vec3,
    radius: f32,
    base: f32,
    tip: f32,
    rgb: [u8; 3],
) {
    let rim = |i: usize, y| {
        let a = TAU * i as f32 / 6.;
        [x + radius * a.cos(), y, z + radius * a.sin()]
    };
    for i in 0..6 {
        let normal = TAU * (i as f32 + 0.5) / 6.;
        let light = 0.60 + 0.33 * (normal - 2.3).cos();
        let color = |gain: f32| rgb.map(|v| (f32::from(v) * gain).clamp(0., 255.) as u8);
        let [a, b, c, d] = [
            rim(i, base),
            rim(i + 1, base),
            rim(i + 1, shoulder),
            rim(i, shoulder),
        ];
        emit([a, b, c], color(light));
        emit([a, c, d], color(light));
        emit(
            [d, c, [x + radius * 0.12, tip, z]],
            color(0.52 + light * 0.65),
        );
    }
}

pub(crate) fn fallback(camera: Camera, size: PixelSize) -> crate::Result<RgbaImage> {
    let (w, h) = (size.width as usize, size.height as usize);
    if w == 0 || h == 0 {
        return Ok(RgbaImage::new(size, Vec::new())?);
    }
    let [r, g, b] = BACKGROUND;
    let mut rgba = [r, g, b, 255].repeat(w * h);
    let mut depth = vec![1.; w * h];
    for face in faces() {
        let [a, b, c] = face
            .points
            .map(|p| camera.project(p, w as f32 / h as f32))
            .map(|[x, y, z]| [(0.5 + x * 0.5) * w as f32, (0.5 - y * 0.5) * h as f32, z]);
        let edge = |p: Vec3, q: Vec3, x: f32, y: f32| {
            (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])
        };
        let area = edge(a, b, c[0], c[1]);
        if area.abs() < 1e-7 {
            continue;
        }
        let range = |axis: usize, limit| {
            let min = a[axis].min(b[axis]).min(c[axis]).floor() as usize;
            let max = a[axis].max(b[axis]).max(c[axis]).ceil() as usize;
            min.min(limit)..max.min(limit)
        };
        for y in range(1, h) {
            for x in range(0, w) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let u = edge(b, c, px, py) / area;
                let v = edge(c, a, px, py) / area;
                let t = 1. - u - v;
                let z = u * a[2] + v * b[2] + t * c[2];
                let index = y * w + x;
                if u >= 0. && v >= 0. && t >= 0. && z < depth[index] {
                    depth[index] = z;
                    rgba[index * 4..index * 4 + 3].copy_from_slice(&face.color);
                }
            }
        }
    }
    Ok(RgbaImage::new(size, rgba)?)
}
