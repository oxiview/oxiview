use crate::{BezierPath, Error, PathCommand, Point};

fn near(point: Point, x: f64, y: f64) {
    assert!((point.x() - x).abs() < 1e-12, "{point:?} expected x={x}");
    assert!((point.y() - y).abs() < 1e-12, "{point:?} expected y={y}");
}

#[test]
fn arc_flags_select_each_center_and_traversal() {
    let k = 4.0 * (2.0_f64.sqrt() - 1.0) / 3.0;
    for (flags, count, control, first_end) in [
        ("0 1", 1, (1.0, k), (0.0, 1.0)),
        ("0 0", 1, (1.0 - k, 0.0), (0.0, 1.0)),
        ("1 1", 3, (1.0 + k, 0.0), (2.0, 1.0)),
        ("1 0", 3, (1.0, -k), (0.0, -1.0)),
    ] {
        let path = BezierPath::from_svg_path(&format!("M1 0 A1 1 0 {flags} 0 1")).unwrap();
        assert_eq!(path.commands().len(), count + 1);
        let PathCommand::CubicTo(first, _, next) = path.commands()[1] else {
            panic!("arc")
        };
        near(first, control.0, control.1);
        near(next, first_end.0, first_end.1);
        assert!(
            matches!(path.commands().last(), Some(PathCommand::CubicTo(_, _, end)) if *end == Point::new(0.0, 1.0))
        );
    }
}

#[test]
fn arc_rotated_ellipse_preserves_endpoint_tangents() {
    let path = BezierPath::from_svg_path("M10 10 A2 3 450 0 1 7 8").unwrap();
    let [_, PathCommand::CubicTo(first, second, end)] = path.commands() else {
        panic!("quarter ellipse")
    };
    let k = 4.0 * (2.0_f64.sqrt() - 1.0) / 3.0;
    near(*first, 10.0 - 3.0 * k, 10.0);
    near(*second, 7.0, 8.0 + 2.0 * k);
    assert_eq!(*end, Point::new(7.0, 8.0));
}

#[test]
fn arc_compact_relative_semicircles_close_one_circle() {
    let path = BezierPath::from_svg_path("M0 0a6 6 0 1 0 12 0a6 6 0 1 0-12 0z").unwrap();
    let [
        _,
        PathCommand::CubicTo(_, _, a),
        PathCommand::CubicTo(_, _, b),
        PathCommand::CubicTo(_, _, c),
        PathCommand::CubicTo(_, _, d),
        PathCommand::Close,
    ] = path.commands()
    else {
        panic!("circle")
    };
    near(*a, 6.0, 6.0);
    near(*b, 12.0, 0.0);
    near(*c, 6.0, -6.0);
    near(*d, 0.0, 0.0);
}

#[test]
fn arc_short_radii_expand_uniformly_and_keep_exact_endpoint() {
    for radius in ["-2", "1e-320"] {
        let path =
            BezierPath::from_svg_path(&format!("M0 0A{radius} {radius} 0 0 1 12 0")).unwrap();
        let [
            _,
            PathCommand::CubicTo(_, _, mid),
            PathCommand::CubicTo(_, _, end),
        ] = path.commands()
        else {
            panic!("half ellipse")
        };
        near(*mid, 6.0, -6.0);
        assert_eq!(*end, Point::new(12.0, 0.0));
    }
}

#[test]
fn arc_coincident_endpoints_and_zero_radii_follow_svg_degeneracies() {
    let path =
        BezierPath::from_svg_path("M1 2a4 5 0 1 1 0 0a0 5 42 0 1 3 4a2 0 0 0 0 5 6").unwrap();
    assert_eq!(
        path.commands(),
        &[
            PathCommand::MoveTo(Point::new(1.0, 2.0)),
            PathCommand::LineTo(Point::new(4.0, 6.0)),
            PathCommand::LineTo(Point::new(9.0, 12.0)),
        ]
    );
}

#[test]
fn arc_shallow_sweep_retains_small_endpoint_offsets() {
    let path = BezierPath::from_svg_path("M0 0A1e20 1e20 0 0 1 1 0").unwrap();
    let [_, PathCommand::CubicTo(first, second, end)] = path.commands() else {
        panic!("shallow arc")
    };
    near(*first, 1.0 / 3.0, 0.0);
    near(*second, 2.0 / 3.0, 0.0);
    assert_eq!(*end, Point::new(1.0, 0.0));
}

#[test]
fn arc_underflowing_minor_sweep_retains_the_representable_chord() {
    let path = BezierPath::from_svg_path("M0 0 A1e308 1e308 0 0 1 1e-100 0").unwrap();
    let [_, PathCommand::CubicTo(first, second, end)] = path.commands() else {
        panic!("minor arc")
    };
    near(Point::new(first.x() / 1e-100, first.y()), 1.0 / 3.0, 0.0);
    near(Point::new(second.x() / 1e-100, second.y()), 2.0 / 3.0, 0.0);
    assert_eq!(*end, Point::new(1e-100, 0.0));
}

#[test]
fn arc_underflowing_chord_preserves_the_major_sweep_and_direction() {
    let path = BezierPath::from_svg_path("M0 0 A1e100 1e100 0 1 1 1e-240 0").unwrap();
    let [
        _,
        PathCommand::CubicTo(_, _, quarter),
        PathCommand::CubicTo(_, _, half),
        PathCommand::CubicTo(_, _, third),
        PathCommand::CubicTo(_, _, end),
    ] = path.commands()
    else {
        panic!("major arc")
    };
    for (point, x, y) in [(quarter, -1.0, -1.0), (half, 0.0, -2.0), (third, 1.0, -1.0)] {
        near(Point::new(point.x() / 1e100, point.y() / 1e100), x, y);
    }
    assert_eq!(*end, Point::new(1e-240, 0.0));
}

#[test]
fn arc_unrepresentable_corrected_radius_returns_invalid_path() {
    assert!(matches!(
        BezierPath::from_svg_path("M0 0A1e-300 1e308 0 0 1 12 0"),
        Err(Error::InvalidPath)
    ));
}

#[test]
fn arc_overflowing_axis_ratio_keeps_finite_corrected_radii() {
    let path = BezierPath::from_svg_path("M0 0 A.1 1e-311 0 0 1 0 .01").unwrap();
    let [
        _,
        PathCommand::CubicTo(_, _, middle),
        PathCommand::CubicTo(_, _, end),
    ] = path.commands()
    else {
        panic!("elongated half ellipse")
    };
    near(Point::new(middle.x() / 5e307, middle.y()), 1.0, 0.005);
    assert_eq!(*end, Point::new(0.0, 0.01));
}
