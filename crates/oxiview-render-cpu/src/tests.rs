//! Exercises CPU rasterization against pixel samples and reference scenes.

#[path = "../tests/scenes/mod.rs"]
mod scenes;

use super::*;
use oxiview_base::{Affine, Point};
use oxiview_scene::{
    BezierPath, ColorStop, NodeKind, PathCommand, StrokeCap, StrokeDash, StrokeJoin, StrokeStyle,
};
use oxiview_testing::{CompareOptions, compare};
use scenes::{TestResult, blue, fill, red};

const SIZE: PixelSize = PixelSize {
    width: 64,
    height: 64,
};
fn render(name: &str) -> TestResult<RgbaImage> {
    let (scene, root) = scenes::scene(name)?;
    Ok(CpuRenderer.render(&scene, root, SIZE)?)
}
fn pixel(image: &RgbaImage, x: usize, y: usize) -> &[u8] {
    &image.pixels()[(y * image.width() as usize + x) * 4..][..4]
}

fn render_stroke(commands: &[PathCommand], style: StrokeStyle) -> TestResult<RgbaImage> {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::StrokePath(
            BezierPath::new(commands.to_vec())?,
            style,
            Brush::Solid(red()),
        )),
    )?;
    Ok(CpuRenderer.render(&scene, root, SIZE)?)
}

#[test]
fn stroke_path_caps_joins_and_explicit_close_control_coverage() -> TestResult {
    use PathCommand::{Close, LineTo, MoveTo};
    let mut commands = vec![
        MoveTo(Point::new(16.0, 16.0)),
        LineTo(Point::new(42.0, 16.0)),
        LineTo(Point::new(42.0, 42.0)),
    ];
    let round = StrokeStyle::round(16.0);
    let image = render_stroke(&commands, round)?;
    for (x, y) in [(10, 16), (42, 48), (46, 11)] {
        assert_eq!(pixel(&image, x, y), [255, 0, 0, 255]);
    }
    for (x, y) in [(8, 8), (49, 8), (28, 28)] {
        assert_eq!(pixel(&image, x, y)[3], 0);
    }
    let miter = render_stroke(&commands, StrokeStyle::new(16.0))?;
    assert_eq!(pixel(&miter, 10, 16)[3], 0);
    assert_eq!(pixel(&miter, 42, 48)[3], 0);
    assert_eq!(pixel(&miter, 49, 8)[3], 255);
    let square = render_stroke(
        &commands,
        round
            .with_cap(StrokeCap::Square)
            .with_join(StrokeJoin::Bevel),
    )?;
    assert_eq!(pixel(&square, 8, 8)[3], 255);
    assert_eq!(pixel(&square, 46, 11)[3], 0);
    let short_miter = render_stroke(&commands, StrokeStyle::new(16.0).with_miter_limit(1.0))?;
    assert_eq!(pixel(&short_miter, 46, 11)[3], 0);
    assert!(
        render_stroke(&commands, StrokeStyle::round(0.0))?
            .pixels()
            .iter()
            .all(|&v| v == 0)
    );
    commands.push(Close);
    let closed = render_stroke(&commands, round)?;
    assert_eq!(pixel(&closed, 28, 28)[3], 255);
    Ok(())
}

#[test]
fn stroke_dash_offset_shifts_ink_and_gaps_through_a_round_corner() -> TestResult {
    use PathCommand::{LineTo, MoveTo};
    let commands = [
        MoveTo(Point::new(8.0, 16.0)),
        LineTo(Point::new(44.0, 16.0)),
        LineTo(Point::new(44.0, 56.0)),
    ];
    let style = StrokeStyle::round(4.0);
    let image = render_stroke(&commands, style.dashed(8.0, 8.0))?;
    let shifted = render_stroke(
        &commands,
        style.with_dash(StrokeDash::binary(8.0, 8.0).with_offset(8.0)),
    )?;
    for (x, y, alpha) in [(12, 16, 255), (20, 16, 0), (44, 16, 255), (44, 24, 0)] {
        assert_eq!(pixel(&image, x, y)[3], alpha);
        assert_eq!(pixel(&shifted, x, y)[3], 255 - alpha);
    }
    Ok(())
}

#[test]
fn stroke_dash_that_cannot_advance_on_a_segment_returns_an_encoding_error() {
    use PathCommand::{LineTo, MoveTo};
    let line = [
        MoveTo(Point::new(8.0, 16.0)),
        LineTo(Point::new(28.0, 16.0)),
    ];
    let style = StrokeStyle::new(4.0).dashed(f64::MIN_POSITIVE, 0.0);
    let error =
        render_stroke(&line, style).expect_err("the dash iterator cannot advance on this segment");
    assert!(matches!(
        error.downcast_ref::<Error>(),
        Some(Error::SceneEncoding(_))
    ));
}

#[test]
fn stroke_trim_quarter_circle_keeps_only_first_arc_with_two_round_caps() -> TestResult {
    use PathCommand::{Close, CubicTo, MoveTo};
    let p = Point::new;
    // Cubic quarter circles share the same length by rotational symmetry.
    let arm = 20.0 * (4.0 / 3.0) * (2.0_f64.sqrt() - 1.0);
    let circle = [
        MoveTo(p(32.0, 12.0)),
        CubicTo(p(32.0 + arm, 12.0), p(52.0, 32.0 - arm), p(52.0, 32.0)),
        CubicTo(p(52.0, 32.0 + arm), p(32.0 + arm, 52.0), p(32.0, 52.0)),
        CubicTo(p(32.0 - arm, 52.0), p(12.0, 32.0 + arm), p(12.0, 32.0)),
        CubicTo(p(12.0, 32.0 - arm), p(32.0 - arm, 12.0), p(32.0, 12.0)),
        Close,
    ];
    let style = StrokeStyle::round(8.0);
    let image = render_stroke(&circle, style.with_trim(0.0, 0.25))?;
    for (x, y) in [(46, 18), (29, 12), (51, 34)] {
        assert_eq!(pixel(&image, x, y), [255, 0, 0, 255]);
    }
    for (x, y) in [(28, 8), (55, 35), (12, 32), (32, 52), (42, 22)] {
        assert_eq!(pixel(&image, x, y)[3], 0);
    }
    let empty = render_stroke(&circle, style.with_trim(0.2, 0.2))?;
    assert!(empty.pixels().iter().all(|&v| v == 0));
    Ok(())
}

#[test]
fn trimmed_subpaths_restart_four_interval_dash_at_each_new_start() -> TestResult {
    use PathCommand::{LineTo, MoveTo};
    let p = Point::new;
    let lines = [
        MoveTo(p(8.0, 16.0)),
        LineTo(p(56.0, 16.0)),
        MoveTo(p(8.0, 40.0)),
        LineTo(p(48.0, 40.0)),
    ];
    let style = StrokeStyle::new(4.0)
        .with_dash(StrokeDash::quad([4.0, 4.0, 8.0, 2.0]))
        .with_trim(0.25, 0.75);
    let image = render_stroke(&lines, style)?;
    for (start, y) in [(20, 16), (18, 40)] {
        for (dx, alpha) in [(0, 255), (6, 0), (14, 255), (16, 0), (19, 255)] {
            assert_eq!(pixel(&image, start + dx, y)[3], alpha);
        }
        assert_eq!(pixel(&image, start - 1, y)[3], 0);
    }
    assert_eq!(pixel(&image, 38, 40)[3], 0);
    Ok(())
}

#[test]
fn image_draw_preserves_scale_alpha_clips_and_following_paint() -> TestResult {
    let image = RgbaImage::new(
        PixelSize {
            width: 2,
            height: 1,
        },
        vec![255, 0, 0, 128, 0, 255, 0, 255],
    )?;
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Transform(Affine::new([2.0, 0.0, 0.0, 2.0, 0.0, 0.0])),
    )?;
    let group = scene.insert(Some(root), 0, NodeKind::Opacity(0.5))?;
    let clip = scene.insert(
        Some(group),
        0,
        NodeKind::Clip(Clip::Rect(Rect::new(8.0, 8.0, 12.0, 12.0))),
    )?;
    scene.insert(
        Some(clip),
        0,
        NodeKind::Draw(Primitive::Image(Rect::new(8.0, 8.0, 16.0, 12.0), image)),
    )?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(20.0, 8.0, 24.0, 12.0),
            CornerRadii::default(),
            Brush::Solid(blue()),
        )),
    )?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&rendered, 19, 19), [255, 0, 0, 64]);
    assert_eq!(pixel(&rendered, 29, 19), [0, 0, 0, 0]);
    assert_eq!(pixel(&rendered, 43, 19), [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn straight_alpha_and_group_compositing() -> TestResult {
    let image = render("opacity")?;
    assert_eq!(pixel(&image, 12, 12), [255, 0, 0, 128]);
    assert_eq!(pixel(&image, 30, 30), [0, 0, 255, 128]);
    assert_eq!(pixel(&image, 50, 50), [0, 0, 255, 128]);
    assert_eq!(pixel(&image, 0, 0), [0, 0, 0, 0]);
    Ok(())
}

#[test]
fn dark_colors_keep_precision_through_nested_layers_and_straight_readback() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    let dark = Color::from_rgba8(9, 16, 22, 255);
    let background = Rect::new(0.0, 0.0, 64.0, 64.0);
    scene.insert(Some(root), 0, fill(background, dark))?;
    let opacity = scene.insert(Some(root), 1, NodeKind::Opacity(0.5))?;
    let nested = scene.insert(Some(opacity), 0, NodeKind::Opacity(0.5))?;
    let rect = Rect::new(8.0, 8.0, 20.0, 20.0);
    scene.insert(Some(nested), 0, fill(rect, red()))?;
    scene.insert(Some(nested), 1, fill(rect, blue()))?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&rendered, 0, 0), [9, 16, 22, 255]);
    // The nested layers apply 0.5² opacity to the opaque blue result.
    // sRGB(0.25 × blue_linear + 0.75 × dark_linear) rounds to [7, 13, 138].
    assert_eq!(pixel(&rendered, 12, 12), [7, 13, 138, 255]);

    let translucent = Color::from_rgba8(9, 16, 22, 3);
    let root = scene.insert(None, 0, fill(background, translucent))?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&rendered, 0, 0), [9, 16, 22, 3]);
    Ok(())
}

#[test]
fn raster_filtering_interpolates_premultiplied_linear_texels() -> TestResult {
    let image = RgbaImage::new(
        PixelSize {
            width: 2,
            height: 1,
        },
        vec![255, 0, 0, 128, 0, 0, 255, 255],
    )?;
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Image(Rect::new(8.0, 8.0, 13.0, 12.0), image)),
    )?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    // At the center, each texel has weight 0.5. Straight linear RB is
    // [128/383, 255/383] and alpha is 383/510.
    assert_eq!(pixel(&rendered, 8, 9), [255, 0, 0, 128]);
    assert_eq!(pixel(&rendered, 10, 9), [156, 0, 213, 192]);
    assert_eq!(pixel(&rendered, 12, 9), [0, 0, 255, 255]);

    let dark = RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![9, 16, 22, 3],
    )?;
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Image(Rect::new(8.0, 8.0, 9.0, 9.0), dark)),
    )?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&rendered, 8, 8), [9, 16, 22, 3]);
    Ok(())
}

#[test]
fn translucent_gradient_interpolates_premultiplied_linear_stops() -> TestResult {
    let mut scene = Scene::new();
    let brush = Brush::LinearGradient(
        Point::new(8.5, 8.0),
        Point::new(12.5, 8.0),
        vec![
            ColorStop {
                position: 0.0,
                color: Color::from_rgba8(255, 0, 0, 128),
            },
            ColorStop {
                position: 1.0,
                color: blue(),
            },
        ],
    );
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(8.0, 8.0, 13.0, 12.0),
            CornerRadii::default(),
            brush,
        )),
    )?;
    let rendered = CpuRenderer.render(&scene, root, SIZE)?;
    // The linear-premultiplied midpoint yields the same channels as the
    // bilinear midpoint. Allow a byte for the gradient ramp lookup.
    let pixel = pixel(&rendered, 10, 9);
    assert!(
        pixel
            .iter()
            .zip([156, 0, 213, 192])
            .all(|(actual, expected)| actual.abs_diff(expected) <= 1),
        "midpoint {pixel:?}"
    );
    Ok(())
}

#[test]
fn order_reuse_clip_and_linear_interpolation() -> TestResult {
    assert_eq!(pixel(&render("overlap")?, 30, 30), [0, 0, 255, 255]);
    let reused = render("reused-subtree")?;
    assert_eq!(pixel(&reused, 10, 22), pixel(&reused, 42, 22));
    assert_eq!(pixel(&reused, 10, 22), [255, 0, 0, 255]);
    assert_eq!(pixel(&reused, 30, 22), [0, 0, 0, 0]);
    let clipped = render("clip")?;
    assert_eq!(pixel(&clipped, 10, 10), [0, 0, 0, 0]);
    assert_eq!(pixel(&clipped, 30, 30), [255, 0, 0, 255]);
    let gradient = render("linear-gradient")?;
    let midpoint = pixel(&gradient, 32, 20);
    // Linear-light interpolation is brighter than the ~128 sRGB midpoint.
    assert!((180..=195).contains(&midpoint[0]));
    assert!((180..=195).contains(&midpoint[2]));
    Ok(())
}

#[test]
fn one_changed_pixel_fails_comparison() -> TestResult {
    let rendered = render("rounded-rect")?;
    let expected = oxiview_testing::RgbaImage::new(64, 64, rendered.pixels().to_vec())?;
    let mut changed = rendered.pixels().to_vec();
    changed[0] ^= 1;
    let actual = oxiview_testing::RgbaImage::new(64, 64, changed)?;
    let (equal, _) = compare(&expected, &expected, &CompareOptions::default())?;
    let (different, _) = compare(&actual, &expected, &CompareOptions::default())?;
    assert!(equal.passed);
    assert!(!different.passed);
    assert_eq!(different.diff_pixels, 1);
    Ok(())
}

#[test]
fn rejects_sizes_and_missing_roots() -> TestResult {
    let (mut scene, root) = scenes::scene("rounded-rect")?;
    for (width, height) in [
        (0, 64),
        (64, 0),
        (65536, 1),
        (1, 65536),
        (u32::MAX, u32::MAX),
    ] {
        assert!(matches!(
            CpuRenderer.render(&scene, root, PixelSize { width, height }),
            Err(Error::InvalidSize(_))
        ));
    }
    assert_eq!(
        dimensions(PixelSize {
            width: 65535,
            height: 65535
        })
        .ok(),
        Some((65535, 65535))
    );
    scene.remove(root)?;
    assert!(matches!(
        CpuRenderer.render(&scene, root, SIZE),
        Err(Error::SceneEncoding(_))
    ));
    Ok(())
}

#[test]
fn transformed_intersecting_rounded_clips_restore_before_next_draw() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(Affine::IDENTITY))?;
    let transform = scene.insert(
        Some(root),
        0,
        NodeKind::Transform(Affine::new([1.0, 0.0, 0.0, 1.0, 16.0, 8.0])),
    )?;
    let outer = scene.insert(
        Some(transform),
        0,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(0.0, 0.0, 32.0, 32.0),
            CornerRadii::uniform(8.0),
        )),
    )?;
    let inner = scene.insert(
        Some(outer),
        0,
        NodeKind::Clip(Clip::Rect(Rect::new(0.0, 0.0, 16.0, 32.0))),
    )?;
    scene.insert(
        Some(inner),
        0,
        fill(Rect::new(-8.0, -8.0, 40.0, 40.0), red()),
    )?;
    scene.insert(Some(root), 1, fill(Rect::new(0.0, 0.0, 8.0, 8.0), blue()))?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&image, 24, 24), [255, 0, 0, 255]);
    assert_eq!(pixel(&image, 40, 24), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 16, 8), [0, 0, 0, 0]);
    assert_eq!(pixel(&image, 2, 2), [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn stroke_and_nested_opacity() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Opacity(0.5))?;
    let nested = scene.insert(Some(root), 0, NodeKind::Opacity(0.5))?;
    scene.insert(
        Some(nested),
        0,
        NodeKind::Draw(Primitive::Stroke(
            Rect::new(8.0, 8.0, 56.0, 56.0),
            CornerRadii::uniform(4.0),
            4.0,
            Brush::Solid(red()),
        )),
    )?;
    let image = CpuRenderer.render(&scene, root, SIZE)?;
    assert_eq!(pixel(&image, 8, 32), [255, 0, 0, 64]);
    assert_eq!(pixel(&image, 32, 32), [0, 0, 0, 0]);
    Ok(())
}
