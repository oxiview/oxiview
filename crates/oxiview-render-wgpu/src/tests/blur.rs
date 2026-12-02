//! Exercises device-space convolution, isolated compositing, and local mask coverage.

use super::*;

#[test]
fn backdrop_tinted_stripes_blend_only_within_rounded_clip_intersection() -> TestResult {
    let context = RenderContext::new()?;
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    for x in 0..SIZE.width {
        let v = if x % 2 == 0 { 0 } else { 255 };
        scene.insert(
            Some(root),
            x as usize,
            fill(
                Rect::new(f64::from(x), 0., f64::from(x + 1), f64::from(SIZE.height)),
                Color::from_rgba8(v, v, v, 255),
            ),
        )?;
    }
    let baseline = context.render(&scene, root, SIZE)?;
    let left = scene.insert(
        Some(root),
        SIZE.width as usize,
        NodeKind::Clip(Clip::Rect(Rect::new(0., 0., 46., 64.))),
    )?;
    let rect = Rect::new(8., 8., 56., 56.);
    let radii = CornerRadii::uniform(12.);
    scene.insert(
        Some(left),
        0,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect,
            radii,
            sigma: 8.,
        }),
    )?;
    scene.insert(
        Some(left),
        1,
        NodeKind::Draw(Primitive::Fill(
            rect,
            radii,
            Brush::Solid(Color::from_rgba8(255, 255, 255, 64)),
        )),
    )?;
    let output = context.render(&scene, root, SIZE)?;
    for (x, y) in [(8, 32), (9, 32), (31, 32), (32, 32), (45, 32)] {
        let c = pixel(&output, x, y);
        // Near the target edge the kernel also samples the clamped black stripe.
        let expected = if x < 10 { 199u8 } else { 207 };
        assert!(expected.abs_diff(c[0]) <= 2, "panel ({x}, {y}) = {c:?}");
        assert_eq!((c[0], c[0], 255), (c[1], c[2], c[3]));
    }
    for y in 0..SIZE.height as usize {
        for x in 0..SIZE.width as usize {
            // Leave the one-pixel antialiasing fringe to the coverage rasterizer.
            let dx = ((x as f64 + 0.5 - 32.).abs() - 12.).max(0.);
            let dy = ((y as f64 + 0.5 - 32.).abs() - 12.).max(0.);
            if x >= 46 || dx.hypot(dy) > 13. {
                assert_eq!(
                    pixel(&output, x, y),
                    pixel(&baseline, x, y),
                    "outside ({x}, {y})"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn layer_scaled_gaussian_spreads_before_parent_clip_and_opacity() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Transform(Affine::new([1., 0., 0., 2., 0., 0.])),
    )?;
    let group = scene.insert(Some(root), 0, NodeKind::Opacity(0.5))?;
    let clip = scene.insert(
        Some(group),
        0,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(8., 8., 56., 24.),
            CornerRadii::uniform(6.),
        )),
    )?;
    let blur = scene.insert(Some(clip), 0, NodeKind::LayerBlur(4.))?;
    scene.insert(Some(blur), 0, fill(Rect::new(0., 0., 65., 16.), red()))?;
    let output = RenderContext::new()?.render(&scene, root, SIZE)?;
    for (x, y) in [(8, 16), (32, 15), (32, 48)] {
        assert_eq!(pixel(&output, x, y), [0; 4]);
    }
    // sigma=8 device pixels. Unclipped source samples above y=16 contribute
    // to the first clipped row, and the surrounding group halves the final alpha.
    for (y, alpha) in [(16, 124u8), (31, 67), (32, 61), (39, 22)] {
        let sample = pixel(&output, 32, y);
        assert_eq!(&sample[..3], &[255, 0, 0]);
        assert!(sample[3].abs_diff(alpha) <= 1, "row {y}: {sample:?}");
    }
    Ok(())
}

#[test]
fn backdrop_on_translucent_step_replaces_coverage_and_respects_later_draws() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(
        Some(root),
        0,
        fill(
            Rect::new(0., 0., 65., 32.),
            Color::from_rgba8(255, 0, 0, 128),
        ),
    )?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(0., 0., 65., 64.),
            radii: CornerRadii::default(),
            sigma: 4.,
        }),
    )?;
    scene.insert(Some(root), 2, fill(Rect::new(39., 16., 40., 48.), blue()))?;
    let output = RenderContext::new()?.render(&scene, root, SIZE)?;
    for (y, alpha) in [(0, 128u8), (31, 70), (32, 58)] {
        let sample = pixel(&output, 32, y);
        assert_eq!(&sample[..3], &[255, 0, 0]);
        assert!(sample[3].abs_diff(alpha) <= 1, "row {y}: {sample:?}");
    }
    assert_eq!(pixel(&output, 32, 63), [0; 4]);
    assert_eq!(pixel(&output, 39, 32), [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn zero_sigma_skips_filters_and_preserves_every_pixel() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::LayerBlur(0.))?;
    let child = scene.insert(Some(root), 0, fill(Rect::new(3., 7., 32., 42.), red()))?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: Rect::new(0., 0., 64., 64.),
            radii: CornerRadii::default(),
            sigma: 0.,
        }),
    )?;
    assert_eq!(scene.encode(root)?, scene.encode(child)?);
    assert!(!vector::needs_vello(&scene.encode(root)?));
    let context = RenderContext::new()?;
    assert_eq!(
        context.render(&scene, root, SIZE)?,
        context.render(&scene, child, SIZE)?
    );
    Ok(())
}

#[test]
fn filters_inside_blend_groups_preserve_each_mode_and_group_opacity() -> TestResult {
    use oxiview_scene::BlendMode;
    let context = RenderContext::new()?;
    for mode in [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::PlusLighter,
    ] {
        let mut scene = Scene::new();
        let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
        let area = Rect::new(0., 0., 65., 64.);
        scene.insert(
            Some(root),
            0,
            fill(area, Color::from_rgba8(210, 50, 80, 255)),
        )?;
        let group = scene.insert(
            Some(root),
            1,
            NodeKind::Composite {
                transform: Affine::IDENTITY,
                opacity: 0.6,
                blend_mode: mode,
            },
        )?;
        scene.insert(
            Some(group),
            0,
            fill(area, Color::from_rgba8(64, 215, 100, 160)),
        )?;
        let reference = context.render(&scene, root, SIZE)?;
        // A filter over a uniform isolated source must preserve that source's
        // blend against the earlier red backdrop.
        scene.insert(
            Some(group),
            1,
            NodeKind::Draw(Primitive::BackdropBlur {
                rect: area,
                radii: CornerRadii::default(),
                sigma: 4.,
            }),
        )?;
        let blurred = context.render(&scene, root, SIZE)?;
        let actual = pixel(&blurred, 32, 32);
        let expected = pixel(&reference, 32, 32);
        for (a, b) in actual.iter().zip(expected) {
            assert!(a.abs_diff(*b) <= 2, "{mode:?}: {actual:?} vs {expected:?}");
        }
    }
    Ok(())
}
