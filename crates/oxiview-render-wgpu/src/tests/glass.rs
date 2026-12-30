//! Regressions for low-resolution sampling, full-resolution masks and ordered glass.
use super::*;
use oxiview_scene::{BackdropGroup, BlurQuality};

fn group(panes: &[(Rect, CornerRadii)], sigma: f64, quality: BlurQuality) -> NodeKind {
    NodeKind::Draw(Primitive::BackdropGroup(BackdropGroup {
        panes: panes.into(),
        sigma,
        quality,
    }))
}

#[test]
fn multiscale_preserves_uniform_translucency_at_thresholds_and_edges() -> TestResult {
    let ctx = RenderContext::new()?;
    let mut scene = Scene::new();
    let rect = Rect::new(0., 0., 65., 64.);
    let color = Color::from_rgba8(80, 124, 209, 132);
    let root = scene.insert(None, 0, fill(rect, color))?;
    let panes = [(rect, CornerRadii::uniform(4.))];
    let id = scene.insert(Some(root), 0, group(&panes, 4., BlurQuality::Adaptive))?;
    for quality in [BlurQuality::Adaptive, BlurQuality::DualKawase] {
        for sigma in [3., 4., 5.999, 6., 8., 16., 32., 96., 256.] {
            scene.replace(id, group(&panes, sigma, quality))?;
            let output = ctx.render(&scene, root, SIZE)?;
            for p in output.pixels().as_chunks::<4>().0 {
                assert!(
                    p.iter()
                        .zip([80, 124, 209, 132])
                        .all(|(a, b)| a.abs_diff(b) <= 2),
                    "{quality:?}/{sigma}: {p:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn grouped_overlap_filters_once_and_respects_clipped_gaps() -> TestResult {
    let ctx = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(Rect::new(0., 0., 65., 64.), red()))?;
    scene.insert(Some(root), 0, fill(Rect::new(32., 0., 65., 64.), blue()))?;
    let clip = scene.insert(
        Some(root),
        1,
        NodeKind::Clip(Clip::Rect(Rect::new(1., 6., 63., 60.))),
    )?;
    let pane = (Rect::new(10., 2., 51., 26.), CornerRadii::uniform(4.));
    let other = (Rect::new(9., 38., 54., 62.), CornerRadii::uniform(3.));
    let id = scene.insert(Some(clip), 0, group(&[pane], 8., BlurQuality::Adaptive))?;
    for quality in [
        BlurQuality::Exact,
        BlurQuality::Adaptive,
        BlurQuality::DualKawase,
    ] {
        scene.replace(id, group(&[pane], 8., quality))?;
        let one = ctx.render(&scene, root, SIZE)?;
        scene.replace(id, group(&[pane, pane, other], 8., quality))?;
        let shared = ctx.render(&scene, root, SIZE)?;
        assert_eq!(pixel(&shared, 31, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&shared, 31, 5), [255, 0, 0, 255]);
        assert!(pixel(&shared, 31, 48)[2] > 90);
        assert!(pixel(&shared, 26, 14)[2].abs_diff(pixel(&one, 26, 14)[2]) <= 2);
        let next = scene.insert(Some(clip), 1, group(&[pane], 8., quality))?;
        let stacked = ctx.render(&scene, root, SIZE)?;
        assert!(
            pixel(&stacked, 26, 14)[2] > pixel(&shared, 26, 14)[2] + 3,
            "{quality:?}"
        );
        scene.remove(next)?;
    }
    Ok(())
}

#[test]
fn fractional_zero_width_panes_do_not_write_glass() -> TestResult {
    let ctx = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(Rect::new(0., 0., 32., 64.), red()))?;
    scene.insert(Some(root), 0, fill(Rect::new(32., 0., 65., 64.), blue()))?;
    let zero = (Rect::new(32.5, 1., 32.5, 56.), CornerRadii::default());
    scene.insert(Some(root), 1, group(&[zero], 8., BlurQuality::Adaptive))?;
    assert!(!scene.encode(root)?.has_blurs());
    let img = ctx.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&img, 32, 15), [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn wide_gaussian_does_not_lock_to_one_phase_of_a_striped_backdrop() -> TestResult {
    let ctx = RenderContext::new()?;
    let size = PixelSize {
        width: 1024,
        height: 64,
    };
    let rect = Rect::new(0., 0., 1024., 64.);
    for offset in [-1, 1] {
        let mut scene = Scene::new();
        let root = scene.insert(None, 0, fill(rect, Color::from_rgba8(0, 0, 0, 255)))?;
        for (i, x) in (offset..1024).step_by(4).enumerate() {
            scene.insert(
                Some(root),
                i,
                fill(
                    Rect::new(f64::from(x), 0., f64::from(x + 2), 64.),
                    Color::from_rgba8(255, 255, 255, 255),
                ),
            )?;
        }
        scene.insert(
            Some(root),
            scene.children(Some(root))?.len(),
            group(
                &[(rect, CornerRadii::default())],
                96.,
                BlurQuality::Adaptive,
            ),
        )?;
        let out = ctx.render(&scene, root, size)?;
        assert!(pixel(&out, 511, 32)[0].abs_diff(188) <= 2);
    }
    Ok(())
}

#[test]
fn accelerated_pane_composites_tint_and_border_in_order() -> TestResult {
    let ctx = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(Rect::new(0., 0., 65., 64.), red()))?;
    let rect = Rect::new(10., 10., 54., 54.);
    let radii = CornerRadii::uniform(8.);
    let filter = scene.insert(
        Some(root),
        0,
        group(&[(rect, radii)], 12., BlurQuality::Adaptive),
    )?;
    let tint = Brush::Solid(Color::from_rgba8(0, 0, 255, 128));
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::Fill(rect, radii, tint)),
    )?;
    scene.insert(
        Some(root),
        2,
        NodeKind::Draw(Primitive::Stroke(rect, radii, 4., Brush::Solid(blue()))),
    )?;
    scene.insert(Some(root), 3, fill(Rect::new(22., 22., 25., 25.), red()))?;
    for quality in [BlurQuality::Adaptive, BlurQuality::DualKawase] {
        scene.replace(filter, group(&[(rect, radii)], 12., quality))?;
        let out = ctx.render(&scene, root, SIZE)?;
        assert_eq!(pixel(&out, 23, 23), [255, 0, 0, 255]);
        assert_eq!(pixel(&out, 9, 32), [0, 0, 255, 255]);
        assert_eq!(pixel(&out, 10, 10), [255, 0, 0, 255]);
        assert!(pixel(&out, 32, 32)[2].abs_diff(188) <= 2);
    }
    Ok(())
}

#[test]
fn tiled_reference_matches_direct_convolution_at_partial_workgroups() -> TestResult {
    let ctx = RenderContext::new()?;
    let size = PixelSize {
        width: 283,
        height: 153,
    };
    let rect = Rect::new(0., 0., 283., 153.);
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(rect, red()))?;
    scene.insert(Some(root), 0, fill(Rect::new(143., 0., 283., 153.), blue()))?;
    let filter = scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect,
            radii: CornerRadii::default(),
            sigma: 8.,
        }),
    )?;
    for sigma in [8., 13.1, 32.] {
        scene.replace(
            filter,
            NodeKind::Draw(Primitive::BackdropBlur {
                rect,
                radii: CornerRadii::default(),
                sigma,
            }),
        )?;
        let img = ctx.render(&scene, root, size)?;
        let [kernel, _] = oxiview_scene::GaussianKernel::for_transform(sigma, Affine::IDENTITY);
        for y in [0, 1, 127, 128, 152] {
            for x in 0..283usize {
                let w = kernel.weights();
                let r = kernel.radius();
                let blue: f32 = (0..=2 * r)
                    .filter(|i| x + i >= 143 + r)
                    .map(|i| w[i.abs_diff(r)])
                    .sum();
                let expected = Color::from_linear([1. - blue, 0., blue, 1.])
                    .to_srgb()
                    .map(|v| (v * 255.).round() as u8);
                let actual = pixel(&img, x, y);
                assert!(
                    actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
                    "{x} {y}: {actual:?} expected {expected:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn simple_backdrops_preserve_draw_order_and_fall_back_for_partial_clips() -> TestResult {
    let gpu = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    let clip = scene.insert(
        Some(root),
        0,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(0., 0., 65., 64.),
            CornerRadii::uniform(2.),
        )),
    )?;
    let panel = Rect::new(8., 8., 30., 30.);
    let rounded = CornerRadii::uniform(4.);
    let tint = Color::from_rgba8(0, 0, 255, 128);
    scene.insert(Some(clip), 0, fill(panel, red()))?;
    scene.insert(
        Some(clip),
        1,
        NodeKind::Draw(Primitive::Fill(panel, rounded, Brush::Solid(tint))),
    )?;
    scene.insert(
        Some(clip),
        2,
        NodeKind::Draw(Primitive::Stroke(panel, rounded, 2., Brush::Solid(blue()))),
    )?;
    let glass = [(Rect::new(36., 8., 60., 60.), rounded)];
    let filter = scene.insert(Some(root), 1, group(&glass, 8., BlurQuality::Adaptive))?;
    let eligible = |scene: &Scene| -> Result<_, Box<dyn std::error::Error>> {
        Ok(crate::vector::solid_prefix(&scene.encode(root)?, SIZE))
    };
    assert_eq!(eligible(&scene)?, Some(3));
    let image = gpu.render(&scene, root, SIZE)?;
    let center = pixel(&image, 16, 16);
    assert!(center[0].abs_diff(187) <= 2 && center[2].abs_diff(188) <= 2);
    assert_eq!(center[3], 255);
    assert_eq!(pixel(&image, 8, 16), [0, 0, 255, 255]);
    assert_eq!(pixel(&image, 4, 16), [0; 4]);
    scene.replace(filter, group(&glass, 8., BlurQuality::Exact))?;
    assert_eq!(eligible(&scene)?, None);
    scene.replace(filter, group(&glass, 8., BlurQuality::DualKawase))?;
    assert_eq!(eligible(&scene)?, Some(3));
    scene.replace(
        clip,
        NodeKind::Clip(Clip::Rect(Rect::new(12., 0., 65., 64.))),
    )?;
    assert_eq!(eligible(&scene)?, None);
    assert_eq!(pixel(&gpu.render(&scene, root, SIZE)?, 8, 16), [0; 4]);
    Ok(())
}
