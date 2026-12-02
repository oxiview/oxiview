//! Samples shared scene fixtures against linear-light color and composition expectations.

use std::f64::consts::{FRAC_PI_2, TAU};

use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{
    BlendMode, Brush, ColorStop, NodeId, NodeKind, PixelSize, Primitive, RgbaImage, Scene,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const SIZE: PixelSize = PixelSize {
    width: 64,
    height: 64,
};

fn fill(brush: Brush) -> NodeKind {
    NodeKind::Draw(Primitive::Fill(
        Rect::new(0.0, 0.0, 64.0, 64.0),
        CornerRadii::default(),
        brush,
    ))
}

fn render(gpu: &RenderContext, scene: &Scene, root: NodeId) -> TestResult<[RgbaImage; 2]> {
    Ok([
        CpuRenderer.render(scene, root, SIZE)?,
        gpu.render(scene, root, SIZE)?,
    ])
}

fn assert_pixel(images: &[RgbaImage; 2], x: usize, y: usize, expected: [u8; 4]) {
    let at = (y * SIZE.width as usize + x) * 4;
    for (name, image) in ["CPU", "WGPU"].into_iter().zip(images) {
        let actual = &image.pixels()[at..at + 4];
        // Gradient LUTs and intermediate GPU layer storage round to discrete levels.
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "{name} at ({x}, {y}) expected {expected:?}, got {actual:?}"
        );
    }
}

fn assert_ring_stop(images: &[RgbaImage; 2], x: usize, y: usize, expected: [u8; 4]) {
    let at = (y * SIZE.width as usize + x) * 4;
    let [r, g, b, a] = expected;
    let expected_linear = Color::from_rgba8(r, g, b, a).to_linear();
    for (name, image) in ["CPU", "WGPU"].into_iter().zip(images) {
        let rgba = &image.pixels()[at..at + 4];
        assert_eq!(rgba[3], a, "{name} alpha at ({x}, {y})");
        let actual = Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]).to_linear();
        // A ramp lookup displaced by one sample at a stop can turn a small
        // linear residual into several sRGB bytes near black.
        assert!(
            actual
                .iter()
                .zip(expected_linear)
                .all(|(a, b)| (a - b).abs() <= 2.0 / 255.0),
            "{name} stop at ({x}, {y}) expected {expected:?}, got {rgba:?}"
        );
    }
}

fn stops(colors: &[[u8; 4]]) -> Vec<ColorStop> {
    colors
        .iter()
        .enumerate()
        .map(|(i, &[r, g, b, a])| ColorStop {
            position: i as f64 / (colors.len() - 1) as f64,
            color: Color::from_rgba8(r, g, b, a),
        })
        .collect()
}

#[test]
fn radial_glow_and_offset_focal_circles_match_pixel_samples() -> TestResult {
    let gpu = RenderContext::new()?;
    let mut scene = Scene::new();
    let center = Point::new(32.5, 32.5);
    let root = scene.insert(
        None,
        0,
        fill(Brush::RadialGradient {
            start_center: center,
            start_radius: 0.0,
            end_center: center,
            end_radius: 16.0,
            stops: stops(&[[255, 255, 255, 255], [255, 255, 255, 0]]),
        }),
    )?;
    let images = render(&gpu, &scene, root)?;
    assert_pixel(&images, 32, 32, [255; 4]);
    for (x, y) in [(24, 32), (32, 40), (40, 32)] {
        assert_pixel(&images, x, y, [255, 255, 255, 128]);
    }
    assert_pixel(&images, 56, 32, [0; 4]);

    scene.replace(
        root,
        fill(Brush::RadialGradient {
            start_center: Point::new(12.5, 20.5),
            start_radius: 3.0,
            end_center: Point::new(20.5, 20.5),
            end_radius: 15.0,
            stops: stops(&[[255, 0, 0, 255], [0, 0, 255, 255]]),
        }),
    )?;
    let images = render(&gpu, &scene, root)?;
    // At t=0.5 the interpolated circle has center (16.5, 20.5), radius 9.
    for x in [7, 25] {
        assert_pixel(&images, x, 20, [188, 0, 188, 255]);
    }
    assert_pixel(&images, 12, 20, [255, 0, 0, 255]);
    assert_pixel(&images, 39, 20, [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn sweep_ring_rotates_its_seam_and_pads_partial_turns() -> TestResult {
    let gpu = RenderContext::new()?;
    let mut scene = Scene::new();
    let center = Point::new(32.5, 32.5);
    let start_angle = 2.0 * TAU - FRAC_PI_2;
    let red = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    let blue = [0, 0, 255, 255];
    let yellow = [255, 255, 0, 255];
    let ring = Brush::SweepGradient {
        center,
        start_angle,
        end_angle: start_angle + TAU,
        stops: stops(&[red, green, blue, yellow, red]),
    };
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Stroke(
            Rect::new(12.5, 12.5, 52.5, 52.5),
            CornerRadii::uniform(20.0),
            6.0,
            ring,
        )),
    )?;
    let images = render(&gpu, &scene, root)?;
    for (x, y, color) in [
        (32, 12, red),
        (52, 32, green),
        (32, 52, blue),
        (12, 32, yellow),
    ] {
        assert_ring_stop(&images, x, y, color);
    }
    // Diagonal pixels lie halfway between adjacent stops in linear light.
    for (x, y, expected) in [
        (46, 18, [188, 188, 0, 255]),
        (46, 46, [0, 188, 188, 255]),
        (18, 46, [188, 188, 188, 255]),
        (18, 18, [255, 188, 0, 255]),
        (32, 32, [0; 4]),
    ] {
        assert_pixel(&images, x, y, expected);
    }

    scene.replace(
        root,
        fill(Brush::SweepGradient {
            center,
            start_angle: -FRAC_PI_2,
            end_angle: FRAC_PI_2,
            stops: stops(&[red, blue]),
        }),
    )?;
    let images = render(&gpu, &scene, root)?;
    assert_pixel(&images, 52, 32, [188, 0, 188, 255]);
    assert_pixel(&images, 32, 12, red);
    assert_pixel(&images, 18, 43, blue);
    Ok(())
}

fn assert_blend(images: &[RgbaImage; 2], linear: [f32; 4]) {
    assert_pixel(images, 32, 32, srgb_bytes(linear));
    let at = (32 * SIZE.width as usize + 32) * 4;
    let [cpu, gpu] = images.each_ref().map(|image| &image.pixels()[at..at + 4]);
    let delta = cpu
        .iter()
        .zip(gpu)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(delta <= 1, "linear {linear:?}: CPU {cpu:?}, WGPU {gpu:?}");
}

fn srgb_bytes(linear: [f32; 4]) -> [u8; 4] {
    Color::from_linear(linear)
        .to_srgb()
        .map(|c| (c * 255.0).round() as u8)
}

#[test]
fn blended_groups_composite_once_in_linear_light() -> TestResult {
    let gpu = RenderContext::new()?;
    check_group_blends(&gpu, 0.0)?;
    check_group_blends(&gpu, 4.0)
}

fn check_group_blends(gpu: &RenderContext, sigma: f64) -> TestResult {
    use BlendMode::{Darken, Lighten, Multiply, Overlay, PlusLighter, Screen};
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    let backdrop = Color::from_linear([0.25, 0.75, 1.0, 1.0]);
    let source = Color::from_linear([0.75, 0.5, 0.25, 1.0]);
    let background = scene.insert(Some(root), 0, fill(Brush::Solid(backdrop)))?;
    let group = |mode, opacity| NodeKind::Composite {
        transform: Affine::IDENTITY,
        opacity,
        blend_mode: mode,
    };
    let layer = scene.insert(Some(root), 1, group(Multiply, 1.0))?;
    // Uniform content has the same filtered value at the sample point. Both rendering
    // paths must apply blend mode and group opacity after the children composite.
    let subtree = scene.insert(Some(layer), 0, NodeKind::LayerBlur(sigma))?;
    scene.insert(Some(subtree), 0, fill(Brush::Solid(backdrop)))?;
    scene.insert(Some(subtree), 1, fill(Brush::Solid(source)))?;
    for (mode, expected) in [
        (Multiply, [0.1875, 0.375, 0.25, 1.0]),
        (Screen, [0.8125, 0.875, 1.0, 1.0]),
        (Overlay, [0.375, 0.75, 1.0, 1.0]),
        (Darken, [0.25, 0.5, 0.25, 1.0]),
        (Lighten, [0.75, 0.75, 1.0, 1.0]),
        (PlusLighter, [1.0, 1.0, 1.0, 1.0]),
    ] {
        scene.replace(layer, group(mode, 1.0))?;
        assert_blend(&render(gpu, &scene, root)?, expected);
    }

    // Darkening the sum reveals whether RGB saturated inside the blend group
    // or only when the final frame was quantized.
    let shade = Color::from_linear([0.0, 0.0, 0.0, 0.5]);
    let cover = scene.insert(Some(root), 2, fill(Brush::Solid(shade)))?;
    assert_blend(&render(gpu, &scene, root)?, [0.5, 0.5, 0.5, 1.0]);
    scene.remove(cover)?;

    // Applying opacity to the PlusLighter group scales its premultiplied
    // source before addition, including alpha. Source-over would give 0.625.
    scene.replace(layer, group(PlusLighter, 0.5))?;
    let base = Color::from_linear([0.25, 0.75, 1.0, 0.25]);
    scene.replace(background, fill(Brush::Solid(base)))?;
    let expected = [0.4375 / 0.75, 0.4375 / 0.75, 0.375 / 0.75, 0.75];
    assert_blend(&render(gpu, &scene, root)?, expected);
    Ok(())
}
