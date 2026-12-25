//! Exercises contour distance, Bézier control geometry and the untrimmed fast path.

use super::*;
use PathCommand::{Close, CubicTo, LineTo, MoveTo, QuadTo};
use oxiview_base::Point;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn trimmed_contours_include_closing_edges_and_measure_each_subpath() -> TestResult {
    let p = Point::new;
    let path = BezierPath::new(vec![
        MoveTo(p(0.0, 0.0)),
        LineTo(p(12.0, 0.0)),
        Close,
        MoveTo(p(20.0, 30.0)),
        Close,
        MoveTo(p(0.0, 10.0)),
        LineTo(p(4.0, 10.0)),
        LineTo(p(4.0, 14.0)),
    ])?;
    let style = StrokeStyle::default();
    let full = style.trimmed_commands(&path)?;
    assert!(matches!(full, Cow::Borrowed(commands) if std::ptr::eq(commands, path.commands())));
    let trim = style.with_trim(0.5, 0.75).trimmed_commands(&path)?;
    assert_eq!(
        trim.as_ref(),
        [
            MoveTo(p(12.0, 0.0)),
            LineTo(p(6.0, 0.0)),
            MoveTo(p(4.0, 10.0)),
            LineTo(p(4.0, 12.0)),
        ]
    );
    Ok(())
}

fn check_point(actual: Point, x: f64, y: f64) {
    assert!(
        (actual.x() - x).hypot(actual.y() - y) < 1e-6,
        "{actual:?} vs ({x}, {y})"
    );
}

// Integral of 2 sqrt(1 + t²), used as an independent arc-length oracle for a parabola.
fn parabola_arc(t: f64) -> f64 {
    t * t.hypot(1.0) + t.asinh()
}

#[test]
fn quadratic_trim_inverts_arc_length_and_preserves_the_control_point() -> TestResult {
    let p = Point::new;
    let path = BezierPath::new(vec![MoveTo(p(0.0, 0.0)), QuadTo(p(1.0, 0.0), p(2.0, 1.0))])?;
    let style = StrokeStyle::default().with_trim(
        parabola_arc(0.25) / parabola_arc(1.0),
        parabola_arc(0.75) / parabola_arc(1.0),
    );
    let trim = style.trimmed_commands(&path)?;
    let [MoveTo(start), QuadTo(control, end)] = trim.as_ref() else {
        panic!("expected an open quadratic arc, got {trim:?}");
    };
    check_point(*start, 0.5, 0.0625);
    check_point(*control, 1.0, 0.1875);
    check_point(*end, 1.5, 0.5625);
    Ok(())
}

#[test]
fn cubic_trim_inverts_arc_length_and_preserves_both_controls() -> TestResult {
    let p = Point::new;
    let path = BezierPath::new(vec![
        MoveTo(p(0.0, 0.0)),
        CubicTo(p(1.0, 0.0), p(2.0, 1.0), p(3.0, 3.0)),
    ])?;
    let style = StrokeStyle::default().with_trim(
        parabola_arc(0.5) / parabola_arc(2.0),
        parabola_arc(1.5) / parabola_arc(2.0),
    );
    let trim = style.trimmed_commands(&path)?;
    let [MoveTo(start), CubicTo(a, b, end)] = trim.as_ref() else {
        panic!("expected an open cubic arc, got {trim:?}");
    };
    check_point(*start, 0.75, 0.1875);
    check_point(*a, 1.25, 0.4375);
    check_point(*b, 1.75, 0.9375);
    check_point(*end, 2.25, 1.6875);
    Ok(())
}

#[test]
fn tiny_trim_on_stationary_cubic_keeps_the_requested_distance() -> TestResult {
    let origin = Point::new(0.0, 0.0);
    let path = BezierPath::new(vec![
        MoveTo(origin),
        CubicTo(origin, origin, Point::new(1e120, 0.0)),
    ])?;
    let trim = StrokeStyle::default()
        .with_trim(0.0, 1e-120)
        .trimmed_commands(&path)?;
    let [MoveTo(_), CubicTo(_, _, end)] = trim.as_ref() else {
        panic!("expected a cubic prefix, got {trim:?}");
    };
    check_point(*end, 1.0, 0.0);
    Ok(())
}

#[test]
fn quadratic_with_early_reversal_counts_both_traversals() -> TestResult {
    // x(t) = 10000t² - 200t. It turns at x = -1 before ending at x = 9800.
    let path = BezierPath::new(vec![
        MoveTo(Point::new(0.0, 0.0)),
        QuadTo(Point::new(-100.0, 0.0), Point::new(9800.0, 0.0)),
    ])?;
    let trim = StrokeStyle::default()
        .with_trim(1.0 / 9802.0, 2.0 / 9802.0)
        .trimmed_commands(&path)?;
    let [MoveTo(start), QuadTo(_, end)] = trim.as_ref() else {
        panic!("expected a quadratic section, got {trim:?}");
    };
    check_point(*start, -1.0, 0.0);
    check_point(*end, 0.0, 0.0);
    Ok(())
}

#[test]
fn partial_trim_rejects_unrepresentable_length_and_empty_trim_skips_measurement() -> TestResult {
    let path = BezierPath::new(vec![
        MoveTo(Point::new(-f64::MAX, 0.0)),
        LineTo(Point::new(f64::MAX, 0.0)),
    ])?;
    let style = StrokeStyle::default();
    assert_eq!(
        style.with_trim(0.0, 0.5).trimmed_commands(&path),
        Err(Error::InvalidPathLength)
    );
    assert!(
        style
            .with_trim(0.2, 0.2)
            .trimmed_commands(&path)?
            .is_empty()
    );
    Ok(())
}

#[test]
fn trim_offset_wraps_closed_contour_across_seam_and_normalizes_turns() -> TestResult {
    let p = Point::new;
    // Closed 10x10 square with perimeter 40.
    let square = BezierPath::new(vec![
        MoveTo(p(0.0, 0.0)),
        LineTo(p(10.0, 0.0)),
        LineTo(p(10.0, 10.0)),
        LineTo(p(0.0, 10.0)),
        Close,
    ])?;
    // Full range borrows original commands even with a non-zero finite offset.
    let full = StrokeStyle::default()
        .with_trim_offset(0.35)
        .trimmed_commands(&square)?;
    assert!(matches!(full, Cow::Borrowed(commands) if std::ptr::eq(commands, square.commands())));

    // [0.0, 0.25] shifted by 0.875 crosses the 0/1 seam at (0, 0) as one continuous subpath.
    let expected = [
        MoveTo(p(0.0, 5.0)),
        LineTo(p(0.0, 0.0)),
        LineTo(p(5.0, 0.0)),
    ];
    for offset in [0.875, -0.125, 2.875, -2.125] {
        let trimmed = StrokeStyle::default()
            .with_trim(0.0, 0.25)
            .with_trim_offset(offset)
            .trimmed_commands(&square)?;
        assert_eq!(trimmed.as_ref(), expected, "offset {offset}");
    }

    // Open contour wrapping emits a separate subpath for the wrapped prefix.
    let open = BezierPath::new(vec![MoveTo(p(0.0, 0.0)), LineTo(p(20.0, 0.0))])?;
    let wrapped = StrokeStyle::default()
        .with_trim(0.0, 0.25)
        .with_trim_offset(0.9)
        .trimmed_commands(&open)?;
    let [MoveTo(a0), LineTo(a1), MoveTo(b0), LineTo(b1)] = wrapped.as_ref() else {
        panic!("expected two wrapped open subpaths, got {wrapped:?}");
    };
    check_point(*a0, 18.0, 0.0);
    check_point(*a1, 20.0, 0.0);
    check_point(*b0, 0.0, 0.0);
    check_point(*b1, 3.0, 0.0);
    Ok(())
}

#[test]
fn trim_offset_rejects_nonfinite_values() -> TestResult {
    let path = BezierPath::new(vec![
        MoveTo(Point::new(0.0, 0.0)),
        LineTo(Point::new(10.0, 0.0)),
    ])?;
    for offset in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let style = StrokeStyle::default().with_trim_offset(offset);
        assert_eq!(style.validate(), Err(Error::InvalidStrokeTrim));
        assert_eq!(style.trimmed_commands(&path), Err(Error::InvalidStrokeTrim));
    }
    Ok(())
}
