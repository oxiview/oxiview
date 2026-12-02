use crate::{BezierPath, Error, PathCommand, Point};
use PathCommand::{Close, CubicTo, LineTo, MoveTo, QuadTo};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn assert_commands(data: &str, expected: &[PathCommand]) {
    let path = BezierPath::from_svg_path(data).expect("valid SVG path");
    assert_eq!(path.commands(), expected, "{data}");
}

#[test]
fn svg_empty_data_yields_empty_path() {
    assert_commands("", &[]);
    assert_commands(" \n\r\t", &[]);
}

#[test]
fn svg_moveto_extra_pairs_are_implicit_lines_in_the_same_coordinate_mode() {
    assert_commands(
        "m2 3 4 5 -1,2 M1,2 3,4 m1,1 2,0",
        &[
            MoveTo(p(2., 3.)),
            LineTo(p(6., 8.)),
            LineTo(p(5., 10.)),
            MoveTo(p(1., 2.)),
            LineTo(p(3., 4.)),
            MoveTo(p(4., 5.)),
            LineTo(p(6., 5.)),
        ],
    );
}

#[test]
fn svg_compact_numbers_preserve_signs_decimals_and_exponents() {
    assert_commands(
        "M10-5L.5.5l1e+1-2E-1  H1.\tV+1.25",
        &[
            MoveTo(p(10., -5.)),
            LineTo(p(0.5, 0.5)),
            LineTo(p(10.5, 0.3)),
            LineTo(p(1., 0.3)),
            LineTo(p(1., 1.25)),
        ],
    );
}

#[test]
fn svg_axis_lines_repeat_and_close_restores_each_subpath_origin() {
    assert_commands(
        "M3 4 H7 9 h-1 V2 v3 -1 Z l2 3 z m1 0",
        &[
            MoveTo(p(3., 4.)),
            LineTo(p(7., 4.)),
            LineTo(p(9., 4.)),
            LineTo(p(8., 4.)),
            LineTo(p(8., 2.)),
            LineTo(p(8., 5.)),
            LineTo(p(8., 4.)),
            Close,
            MoveTo(p(3., 4.)),
            LineTo(p(5., 7.)),
            Close,
            MoveTo(p(4., 4.)),
        ],
    );
}

#[test]
fn svg_cubic_curves_resolve_controls_and_reflect_the_previous_second_control() {
    assert_commands(
        "M1 2 C2 3 4 5 6 7 s2 3 4 5 S12 13 14 15 c1 2 3 4 5 6",
        &[
            MoveTo(p(1., 2.)),
            CubicTo(p(2., 3.), p(4., 5.), p(6., 7.)),
            CubicTo(p(8., 9.), p(8., 10.), p(10., 12.)),
            CubicTo(p(12., 14.), p(12., 13.), p(14., 15.)),
            CubicTo(p(15., 17.), p(17., 19.), p(19., 21.)),
        ],
    );
}

#[test]
fn svg_quadratic_curves_reflect_across_absolute_relative_and_implicit_segments() {
    assert_commands(
        "M1 2 Q3 4 5 6 t4 3 2 1 T13 11 q-2 1 1 -2",
        &[
            MoveTo(p(1., 2.)),
            QuadTo(p(3., 4.), p(5., 6.)),
            QuadTo(p(7., 8.), p(9., 9.)),
            QuadTo(p(11., 10.), p(11., 10.)),
            QuadTo(p(11., 10.), p(13., 11.)),
            QuadTo(p(11., 12.), p(14., 9.)),
        ],
    );
}

#[test]
fn svg_smooth_curves_reset_after_other_curve_families_arcs_lines_and_close() {
    let data = "M1 1 Q1 2 3 3 S4 5 6 6 T7 7 A1 1 0 0 0 7 7 T8 8 L4 3 S2 2 3 3 Z T1 2";
    assert_commands(
        data,
        &[
            MoveTo(p(1., 1.)),
            QuadTo(p(1., 2.), p(3., 3.)),
            CubicTo(p(3., 3.), p(4., 5.), p(6., 6.)),
            QuadTo(p(6., 6.), p(7., 7.)),
            QuadTo(p(7., 7.), p(8., 8.)),
            LineTo(p(4., 3.)),
            CubicTo(p(4., 3.), p(2., 2.), p(3., 3.)),
            Close,
            MoveTo(p(1., 1.)),
            QuadTo(p(1., 1.), p(1., 2.)),
        ],
    );
}

#[test]
fn svg_compact_arc_flags_and_repeated_parameters_match_expanded_commands() {
    let compact = BezierPath::from_svg_path("M0 0a6 6 0 1012 0 6 6 0 10-12 0z").unwrap();
    let absolute = BezierPath::from_svg_path("M0 0A6 6 0 1 0 12 0A6 6 0 1 0 0 0Z").unwrap();
    let relative = BezierPath::from_svg_path("M0 0a6 6 0 1 0 12 0a6 6 0 1 0-12 0z").unwrap();
    assert_eq!(compact, absolute);
    assert_eq!(compact, relative);
    assert!(matches!(
        compact.commands(),
        [MoveTo(_), CubicTo(..), .., Close]
    ));
}

#[test]
fn svg_smooth_cubic_after_an_arc_ignores_synthetic_controls() {
    let path = BezierPath::from_svg_path("M0 0 A6 6 0 1 0 12 0 S13 1 14 2").unwrap();
    assert_eq!(
        path.commands().last(),
        Some(&CubicTo(p(12., 0.), p(13., 1.), p(14., 2.)))
    );
}

#[test]
fn svg_invalid_grammar_or_nonfinite_geometry_rejects_the_whole_path() {
    for data in [
        "1 2",
        "L1 2",
        "Z",
        ",M0 0",
        "M,0 0",
        "M0 0,",
        "M0 0 , Z",
        "M0,,0",
        "M0 0Z,1 2",
        "M0 0Z 1 2",
        "M",
        "M0",
        "M0 0L",
        "M0 0 C0 1 2 3 4",
        "M0 0 S1 2 3",
        "M0 0q1 2 3",
        "M0 0t1",
        "M0 0X1 2",
        "M0 0x",
        "M. 0",
        "M0e 2",
        "M0e- 2",
        "M+ 0",
        "M0 NaN",
        "M0 ±1",
        "M0 inf",
        "M1e309 0",
        "M0 0A4 4 0 2 0 4 4",
        "M0 0A4 4 0 0 +1 4 4",
        "M0 0A4 4 0 01",
        "M0 0\u{a0}L1 2",
        "M1e308 0 l1e308 0",
        "M0 0 C1 1 -1e308 0 1e308 0 S1 1 2 2",
    ] {
        assert_eq!(
            BezierPath::from_svg_path(data),
            Err(Error::InvalidPath),
            "{data}"
        );
    }
}
