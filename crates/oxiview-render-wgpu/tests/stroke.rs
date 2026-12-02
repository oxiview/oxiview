//! Checks dashed and trimmed path strokes through offscreen GPU readback.

use oxiview_base::{Color, Point};
use oxiview_render_wgpu::{PixelSize, RenderContext, RgbaImage};
use oxiview_scene::{
    BezierPath, Brush, NodeKind,
    PathCommand::{Close, CubicTo, LineTo, MoveTo},
    Primitive, Scene, StrokeDash, StrokeStyle,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn render(path: &BezierPath, style: StrokeStyle) -> TestResult<RgbaImage> {
    let mut scene = Scene::new();
    let stroke = Primitive::StrokePath(
        path.clone(),
        style,
        Brush::Solid(Color::from_rgba8(255, 0, 0, 255)),
    );
    let root = scene.insert(None, 0, NodeKind::Draw(stroke))?;
    let size = PixelSize {
        width: 64,
        height: 64,
    };
    Ok(RenderContext::new()?.render(&scene, root, size)?)
}

fn assert_pixels(image: &RgbaImage, positions: &[(usize, usize)], expected: [u8; 4]) {
    for &(x, y) in positions {
        let index = (y * image.width() as usize + x) * 4;
        assert_eq!(&image.pixels()[index..index + 4], expected, "({x}, {y})");
    }
}

#[test]
fn dashed_elbow_offset_swaps_ink_and_gaps_across_the_join() -> TestResult {
    let path = BezierPath::new(vec![
        MoveTo(Point::new(8.0, 16.0)),
        LineTo(Point::new(44.0, 16.0)),
        LineTo(Point::new(44.0, 56.0)),
    ])?;
    let style = StrokeStyle::round(4.0);
    let ink = [(12, 16), (28, 16), (44, 16), (44, 32)];
    let gaps = [(20, 16), (36, 16), (44, 24), (44, 40)];
    let image = render(&path, style.dashed(8.0, 8.0))?;
    assert_pixels(&image, &ink, [255, 0, 0, 255]);
    assert_pixels(&image, &gaps, [0; 4]);

    let shifted = render(
        &path,
        style.with_dash(StrokeDash::binary(8.0, 8.0).with_offset(8.0)),
    )?;
    assert_pixels(&shifted, &ink, [0; 4]);
    assert_pixels(&shifted, &gaps, [255, 0, 0, 255]);
    Ok(())
}

#[test]
fn trimmed_line_starts_quad_dash_phase_at_the_new_endpoint() -> TestResult {
    let line = BezierPath::new(vec![
        MoveTo(Point::new(0.0, 32.0)),
        LineTo(Point::new(64.0, 32.0)),
    ])?;
    let style = StrokeStyle::new(4.0)
        .with_trim(0.25, 0.75)
        .with_dash(StrokeDash::quad([8.0, 4.0, 4.0, 8.0]).with_offset(-4.0));
    let image = render(&line, style)?;
    // Starting at x=16, the negative offset leaves four points of the final gap.
    assert_pixels(&image, &[(22, 32), (34, 32), (46, 32)], [255, 0, 0, 255]);
    assert_pixels(
        &image,
        &[(14, 32), (18, 32), (30, 32), (40, 32), (50, 32)],
        [0; 4],
    );
    Ok(())
}

#[test]
fn dash_pattern_below_segment_precision_returns_an_encoding_error() -> TestResult {
    let line = BezierPath::new(vec![
        MoveTo(Point::new(8.0, 16.0)),
        LineTo(Point::new(28.0, 16.0)),
    ])?;
    let error = render(&line, StrokeStyle::new(4.0).dashed(f64::MIN_POSITIVE, 0.0))
        .expect_err("the dash iterator cannot advance on this segment");
    assert!(matches!(
        error.downcast_ref::<oxiview_render_wgpu::Error>(),
        Some(oxiview_render_wgpu::Error::SceneEncoding(_))
    ));
    Ok(())
}

#[test]
fn closed_circle_quarter_trim_has_two_round_caps_and_equal_bounds_draw_nothing() -> TestResult {
    let p = Point::new;
    // Each cubic spans the same quarter turn, clockwise from the top.
    let handle = 20.0 * 4.0 / 3.0 * (2.0_f64.sqrt() - 1.0);
    let lo = 32.0 - handle;
    let hi = 32.0 + handle;
    let circle = BezierPath::new(vec![
        MoveTo(p(32.0, 12.0)),
        CubicTo(p(hi, 12.0), p(52.0, lo), p(52.0, 32.0)),
        CubicTo(p(52.0, hi), p(hi, 52.0), p(32.0, 52.0)),
        CubicTo(p(lo, 52.0), p(12.0, hi), p(12.0, 32.0)),
        CubicTo(p(12.0, lo), p(lo, 12.0), p(32.0, 12.0)),
        Close,
    ])?;
    let style = StrokeStyle::round(8.0);
    let image = render(&circle, style.with_trim(0.0, 0.25))?;
    // The arc midpoint and the tangent extensions beyond its two endpoints.
    assert_pixels(&image, &[(46, 18), (29, 12), (51, 34)], [255, 0, 0, 255]);
    // Square-cap corners, the closing chord, and the three omitted quadrants.
    assert_pixels(
        &image,
        &[(28, 8), (55, 35), (42, 22), (18, 18), (18, 46), (46, 46)],
        [0; 4],
    );

    let empty = render(&circle, StrokeStyle::round(f64::MAX).with_trim(0.2, 0.2))?;
    assert!(empty.pixels().iter().all(|&channel| channel == 0));
    Ok(())
}
