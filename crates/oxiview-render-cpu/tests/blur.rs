//! Covers linear-light filters, rounded mask coverage, and isolated group ordering.

use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_render_cpu::{CpuRenderer, PixelSize, Renderer, RgbaImage};
use oxiview_scene::{Brush, Clip, ColorStop, NodeId, NodeKind, Primitive, Scene};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const SIZE: PixelSize = PixelSize {
    width: 64,
    height: 64,
};

fn pixel(image: &RgbaImage, x: usize, y: usize) -> &[u8] {
    &image.pixels()[(y * image.width() as usize + x) * 4..][..4]
}

fn fill(rect: Rect, radii: CornerRadii, color: Color) -> NodeKind {
    NodeKind::Draw(Primitive::Fill(rect, radii, Brush::Solid(color)))
}

fn stripes(scene: &mut Scene, parent: NodeId) -> Result<(), oxiview_scene::Error> {
    for x in 0..SIZE.width {
        let value = if x % 2 == 0 { 255 } else { 0 };
        scene.insert(
            Some(parent),
            x as usize,
            fill(
                Rect::new(x.into(), 0.0, (x + 1).into(), SIZE.height.into()),
                CornerRadii::default(),
                Color::from_rgba8(value, value, value, 255),
            ),
        )?;
    }
    Ok(())
}

#[test]
fn backdrop_rounded_tinted_panel_smooths_stripes_only_inside_intersecting_clips() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    stripes(&mut scene, root)?;
    let reference = CpuRenderer.render(&scene, root, SIZE)?;
    let clipped = scene.insert(
        Some(root),
        64,
        NodeKind::Clip(Clip::Rect(Rect::new(0.0, 0.0, 48.0, 64.0))),
    )?;
    let panel = Rect::new(8.0, 8.0, 56.0, 56.0);
    let radii = CornerRadii::uniform(12.0);
    scene.insert(
        Some(clipped),
        0,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: panel,
            radii,
            sigma: 8.0,
        }),
    )?;
    scene.insert(
        Some(clipped),
        1,
        fill(panel, radii, Color::from_rgba8(255, 255, 255, 128)),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    // A 50%-white tint over 50% linear gray yields about 225 straight sRGB.
    for (x, y) in [(8, 31), (9, 31), (31, 31), (32, 31), (47, 31)] {
        let sample = pixel(&image, x, y);
        assert!(
            (218..=231).contains(&sample[0]),
            "panel ({x},{y}) = {sample:?}"
        );
        assert_eq!(sample[3], 255);
    }
    for y in 0..64 {
        for x in 0..64 {
            let dx = (x as f64 + 0.5 - 32.0).abs() - 12.0;
            let dy = (y as f64 + 0.5 - 32.0).abs() - 12.0;
            if x >= 48 || dx.max(0.0).hypot(dy.max(0.0)) > 13.0 {
                assert_eq!(
                    pixel(&image, x, y),
                    pixel(&reference, x, y),
                    "outside ({x},{y})"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn backdrop_translucent_source_replaces_alpha_and_samples_prior_siblings() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Opacity(0.5))?;
    scene.insert(
        Some(root),
        0,
        fill(
            Rect::new(0.0, 0.0, 32.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(255, 0, 0, 128),
        ),
    )?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(0.0, 0.0, 64.0, 64.0),
            radii: CornerRadii::default(),
            sigma: 4.0,
        }),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    // Near the step, filtering spreads coverage without picking up transparent black.
    assert_eq!(pixel(&image, 0, 20), [255, 0, 0, 64]);
    assert_eq!(pixel(&image, 31, 20), [255, 0, 0, 35]);
    assert_eq!(pixel(&image, 32, 20), [255, 0, 0, 29]);
    assert_eq!(pixel(&image, 63, 20), [0, 0, 0, 0]);
    Ok(())
}

#[test]
fn layer_scaled_subtree_spreads_color_and_respects_ancestor_clip_after_filtering() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Transform(Affine::new([2.0, 0.0, 0.0, 1.0, 0.0, 0.0])),
    )?;
    let clip = scene.insert(
        Some(root),
        0,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(8.0, 8.0, 24.0, 56.0),
            CornerRadii::uniform(5.0),
        )),
    )?;
    let layer = scene.insert(Some(clip), 0, NodeKind::LayerBlur(4.0))?;
    scene.insert(
        Some(layer),
        0,
        fill(
            Rect::new(0.0, 0.0, 16.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(255, 0, 0, 255),
        ),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    for (x, y) in [(15, 32), (16, 8), (48, 32)] {
        assert_eq!(pixel(&image, x, y), [0, 0, 0, 0]);
    }
    for (x, alpha) in [(16, 249u8), (31, 134), (32, 121), (39, 44)] {
        let sample = pixel(&image, x, 32);
        assert_eq!(&sample[..3], [255, 0, 0]);
        assert!(sample[3].abs_diff(alpha) <= 1, "x={x} alpha {}", sample[3]);
    }
    Ok(())
}

#[test]
fn layer_zero_sigma_elides_group_and_preserves_every_pixel() -> TestResult {
    let mut scene = Scene::new();
    let source = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    stripes(&mut scene, source)?;
    let layer = scene.insert(None, 1, NodeKind::LayerBlur(0.0))?;
    scene.insert(
        Some(layer),
        0,
        NodeKind::Reference(source, Affine::IDENTITY),
    )?;
    assert_eq!(scene.encode(source)?, scene.encode(layer)?);
    assert_eq!(
        CpuRenderer.render(&scene, source, SIZE)?,
        CpuRenderer.render(&scene, layer, SIZE)?
    );
    Ok(())
}

#[test]
fn backdrop_uniform_translucency_preserves_antialiased_corner_coverage() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(
        Some(root),
        0,
        fill(
            Rect::new(0.0, 0.0, 64.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(42, 128, 200, 85),
        ),
    )?;
    let reference = CpuRenderer.render(&scene, root, SIZE)?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(8.25, 8.25, 40.0, 40.0),
            radii: CornerRadii::uniform(7.5),
            sigma: 4.0,
        }),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    for (i, (actual, expected)) in image
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(reference.pixels().as_chunks::<4>().0)
        .enumerate()
    {
        assert_eq!(actual, expected, "({}, {})", i % 64, i / 64);
    }
    Ok(())
}

#[test]
fn backdrop_nested_groups_filter_local_pixels_and_mix_fractional_clip_coverage() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    stripes(&mut scene, root)?;
    let outer = scene.insert(Some(root), 64, NodeKind::Opacity(0.5))?;
    let inner = scene.insert(Some(outer), 0, NodeKind::Opacity(0.5))?;
    scene.insert(
        Some(inner),
        0,
        fill(
            Rect::new(0.0, 0.0, 32.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(255, 0, 0, 255),
        ),
    )?;
    let clip = scene.insert(
        Some(inner),
        1,
        NodeKind::Clip(Clip::Rect(Rect::new(32.5, 0.0, 64.0, 64.0))),
    )?;
    scene.insert(
        Some(clip),
        0,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(0.0, 0.0, 64.0, 64.0),
            radii: CornerRadii::default(),
            sigma: 4.0,
        }),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    // Outside the halo, sharp ancestor stripes remain visible through the empty group.
    assert_eq!(pixel(&image, 63, 32), [0, 0, 0, 255]);
    assert_eq!(pixel(&image, 62, 32), [255, 255, 255, 255]);
    assert_eq!(pixel(&image, 31, 32), [137, 0, 0, 255]);
    // At the first pixel past the source edge Gaussian coverage is 45%.
    // The half-pixel clip and two group opacities yield ~5.6% red over white.
    assert_eq!(pixel(&image, 32, 32), [255, 249, 249, 255]);
    Ok(())
}

#[test]
fn masked_backdrop_blur_fades_smoothly_across_linear_alpha_gradient() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    stripes(&mut scene, root)?;
    let mask = Brush::LinearGradient(
        Point::new(0.0, 0.0),
        Point::new(64.0, 0.0),
        vec![
            ColorStop {
                position: 0.0,
                color: Color::from_rgba8(255, 255, 255, 255),
            },
            ColorStop {
                position: 1.0,
                color: Color::from_rgba8(255, 255, 255, 0),
            },
        ],
    );
    scene.insert(
        Some(root),
        64,
        NodeKind::Draw(Primitive::MaskedBackdropBlur {
            rect: Rect::new(0.0, 0.0, 64.0, 64.0),
            radii: CornerRadii::default(),
            sigma: 6.0,
            mask,
        }),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    let contrast = |x: usize| pixel(&image, x, 32)[0].abs_diff(pixel(&image, x + 1, 32)[0]);
    let left = contrast(2);
    let mid = contrast(30);
    let right = contrast(60);
    assert!(left < 15, "left should be strongly blurred, got {left}");
    assert!(
        mid > left + 30 && mid < right - 30,
        "middle contrast {mid} should lie strictly between left {left} and right {right}"
    );
    assert!(right > 200, "right should remain sharp, got {right}");
    Ok(())
}

#[test]
fn alpha_mask_fades_foreground_content_smoothly_to_transparent() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(
        Some(root),
        0,
        fill(
            Rect::new(0.0, 0.0, 64.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(0, 0, 255, 255),
        ),
    )?;
    let rect = Rect::new(16.0, 16.0, 48.0, 48.0);
    let mask = Brush::LinearGradient(
        Point::new(16.0, 0.0),
        Point::new(48.0, 0.0),
        vec![
            ColorStop {
                position: 0.0,
                color: Color::from_rgba8(255, 255, 255, 255),
            },
            ColorStop {
                position: 1.0,
                color: Color::from_rgba8(255, 255, 255, 0),
            },
        ],
    );
    let group = scene.insert(
        Some(root),
        1,
        NodeKind::AlphaMask {
            rect,
            radii: CornerRadii::default(),
            brush: mask,
        },
    )?;
    scene.insert(
        Some(group),
        0,
        fill(
            Rect::new(0.0, 0.0, 64.0, 64.0),
            CornerRadii::default(),
            Color::from_rgba8(255, 0, 0, 255),
        ),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    // Outside the mask rect, the blue background is untouched.
    assert_eq!(pixel(&image, 8, 32), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 56, 32), [0, 0, 255, 255]);
    // Inside the mask rect, red fades smoothly from opaque on the left to transparent on the right.
    let p_left = pixel(&image, 16, 32);
    let p_mid = pixel(&image, 32, 32);
    let p_right = pixel(&image, 47, 32);
    assert!(p_left[0] > 240 && p_left[2] < 60, "left {p_left:?}");
    assert!(
        (170..=195).contains(&p_mid[0]) && (170..=195).contains(&p_mid[2]),
        "mid {p_mid:?}"
    );
    assert!(p_right[0] < 60 && p_right[2] > 240, "right {p_right:?}");
    Ok(())
}
