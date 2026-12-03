//! Domain and retained-scene behavior for native charts.
#![cfg(feature = "charts")]

use oxiview_base::{Color, PathCommand, Point, Rect, Size};
use oxiview_core::{NodeId, UiTree, View};
use oxiview_platform::{KeyCode, LogicalKey, PointerButton, WindowEvent};
use oxiview_reactive::signal;
use oxiview_scene::{Brush, NodeKind, Primitive};
use oxiview_style::AppearanceMode;
use oxiview_widgets_extra::{SeriesPalette, charts::*};
use std::{
    collections::BTreeSet,
    error::Error,
    time::{Duration, Instant},
};

type Test<T = ()> = Result<T, Box<dyn Error>>;
const SIZE: Size = Size::new(600., 340.);
fn mount(view: View) -> Test<(UiTree, NodeId)> {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let root = t.mount(t.root(), view)?;
    flush(&mut t)?;
    Ok((t, root))
}
fn flush(t: &mut UiTree) -> Test {
    t.flush_updates(SIZE, |_, _, _| {})?;
    Ok(())
}
fn find(t: &UiTree, id: NodeId, check: &impl Fn(NodeId) -> bool) -> Option<NodeId> {
    if check(id) {
        return Some(id);
    }
    t.children(id)
        .ok()?
        .iter()
        .find_map(|&child| find(t, child, check))
}
fn named(t: &UiTree, id: NodeId, name: &str) -> Test<NodeId> {
    find(t, id, &|n| {
        t.semantics(n)
            .ok()
            .flatten()
            .is_some_and(|s| s.label == name)
    })
    .ok_or_else(|| format!("missing {name}").into())
}
fn text(t: &UiTree, id: NodeId, s: &str) -> bool {
    find(t, id, &|n| t.text_source(n).is_ok_and(|v| v == s)).is_some()
}
fn pointer(t: &mut UiTree, p: Point, pressed: Option<bool>) -> Test {
    let event = match pressed {
        Some(pressed) => WindowEvent::PointerButton {
            position: p,
            pressed,
            button: PointerButton::Primary,
            timestamp: Duration::ZERO,
        },
        None => WindowEvent::PointerMoved {
            position: p,
            timestamp: Duration::ZERO,
        },
    };
    t.dispatch(&event, SIZE, |_, _, _| {})?;
    Ok(())
}
fn key(t: &mut UiTree, k: KeyCode) -> Test {
    for pressed in [true, false] {
        t.dispatch(
            &WindowEvent::Key {
                code: k,
                logical: LogicalKey::Named(k),
                modifiers: Default::default(),
                pressed,
                repeat: false,
                timestamp: Duration::ZERO,
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    Ok(())
}
fn at(bounds: Rect, x: f64, y: f64) -> Point {
    Point::new(
        bounds.origin().x() + x * bounds.size().width(),
        bounds.origin().y() + y * bounds.size().height(),
    )
}
fn marks(t: &mut UiTree) -> Test<Vec<Primitive>> {
    flush(t)?;
    let painted = t.paint(SIZE, 1.)?;
    let mut stack = vec![painted.root];
    let mut out = vec![];
    while let Some(n) = stack.pop() {
        if let NodeKind::Draw(p) = painted.scene.content(n)? {
            out.push(p.clone());
        }
        stack.extend(painted.scene.children(Some(n))?);
    }
    Ok(out)
}
#[test]
fn finite_scales_cover_reversed_degenerate_and_extreme_intervals() {
    for d in [
        (1., 1.),
        (f64::MAX, f64::MAX),
        (f64::MIN, f64::MAX),
        (f64::NAN, 10.),
        (0., f64::from_bits(1)),
    ] {
        let scale = LinearScale::new(d, (90., 10.));
        for v in [f64::NAN, f64::INFINITY, f64::MIN, 0., f64::MAX] {
            assert!(scale.project(v).is_finite());
            assert!(scale.invert(v).is_finite());
        }
    }
    let scale = LinearScale::new((-5., 5.), (100., 0.));
    assert_eq!(scale.project(-2.), 70.);
    assert_eq!(scale.invert(25.), 2.5);
    assert_eq!(nice_ticks(10., 0., 6), vec![0., 2., 4., 6., 8., 10.]);
    assert!(nice_ticks(f64::NAN, 10., 5).is_empty());
    assert_eq!(
        [0., 1200., 45., -3.5, 1.2e6].map(format_tick),
        ["0", "1.2k", "45.0", "-3.5", "1.2M"]
    );
    let bands = BandScale::new(4, (80., 0.), 0.2);
    for i in 0..4 {
        assert_eq!(bands.index_at(bands.band_center(i)), Some(i));
    }
    assert_eq!(bands.band_width(), 16.);
    assert_eq!(bands.index_at(-1.), None);
    assert_eq!(BandScale::new(0, (0., 1.), 0.).index_at(0.), None);
}
#[test]
fn decimation_retains_endpoints_and_isolated_extrema_at_stream_scale() {
    let mut stream = (0..100_000)
        .map(|n| DataPoint::new(f64::from(n), 0.))
        .collect::<Vec<_>>();
    stream[33333].y = 1000.;
    stream[67891].y = -900.;
    stream[25].y = f64::NAN;
    let start = Instant::now();
    let reduced = decimate_lttb(&stream, 640);
    assert_eq!(reduced.len(), 640);
    let envelope = decimate_min_max(&stream, 320);
    assert!(envelope.len() <= 642);
    for seq in [reduced, envelope] {
        assert_eq!(seq.first(), stream.first());
        assert_eq!(seq.last(), stream.last());
        assert!(seq.contains(&stream[33333]) && seq.contains(&stream[67891]));
        assert!(seq.windows(2).all(|p| p[0].x < p[1].x));
        assert!(seq.iter().all(|p| p.y.is_finite()));
    }
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(decimate_lttb(&stream[..3], 10), stream[..3]);
    assert!(decimate_min_max(&stream, 0).is_empty());
}
fn trace(name: &str) -> ChartSeries {
    ChartSeries::new(
        name,
        name,
        (0..=10)
            .map(|i| DataPoint::new(f64::from(i), f64::from(i * i)))
            .collect(),
    )
    .area_fill(true)
    .dashed(true)
}
#[test]
fn streaming_crosshair_uses_original_samples_across_two_mounted_charts() -> Test {
    let cross = signal(None)?;
    let data = signal(vec![trace("First")])?;
    let (mut left, root) = mount(
        LineChart::reactive(data)
            .crosshair_x(cross)
            .max_points(3)
            .interpolation(CurveInterpolation::MonotoneCubic)
            .view(),
    )?;
    let (mut right, other) = mount(
        LineChart::new(vec![trace("Second")])
            .crosshair_x(cross)
            .view(),
    )?;
    let plot = named(&left, root, "Line chart")?;
    left.focus(plot)?;
    key(&mut left, KeyCode::ArrowRight)?;
    key(&mut left, KeyCode::ArrowRight)?;
    flush(&mut right)?;
    assert_eq!(cross.get()?, Some(1.));
    assert!(text(&right, other, "X 1   Second 1"));
    let drawing = marks(&mut left)?;
    assert!(drawing.iter().any(|p|matches!(p,Primitive::StrokePath(path,s,_) if s.dash.is_some() && path.commands().len()==3 && matches!(path.commands()[1],PathCommand::CubicTo(..)))));
    data.set(vec![trace("New")])?;
    flush(&mut left)?;
    assert!(text(&left, root, "New"));
    assert!(!text(&left, root, "First"));
    assert!(text(&left, root, "X 1   New 1"));
    Ok(())
}
#[test]
fn zoom_requires_eight_points_and_reset_removes_the_hud() -> Test {
    let zoom = signal(None)?;
    let cross = signal(None)?;
    let (mut t, root) = mount(
        LineChart::new(vec![trace("A")])
            .zoom_domain(zoom)
            .crosshair_x(cross)
            .view(),
    )?;
    let plot = named(&t, root, "Line chart")?;
    let bounds = t.bounds(plot)?;
    let a = at(bounds, 0.25, 0.5);
    let b = at(bounds, 0.75, 0.5);
    pointer(&mut t, a, Some(true))?;
    pointer(&mut t, Point::new(a.x() + 7., a.y()), Some(false))?;
    assert_eq!(zoom.get()?, None);
    pointer(&mut t, b, Some(true))?;
    pointer(&mut t, a, None)?;
    assert_eq!(t.capture_holder(), Some(plot));
    pointer(&mut t, a, Some(false))?;
    let (lo, hi) = zoom.get()?.ok_or("brush did not commit")?;
    assert!(lo > 2. && lo < 3. && hi > 7. && hi < 8.);
    flush(&mut t)?;
    let reset = named(&t, root, "Reset Zoom")?;
    let p = at(t.bounds(reset)?, 0.5, 0.5);
    pointer(&mut t, p, Some(true))?;
    pointer(&mut t, p, Some(false))?;
    flush(&mut t)?;
    assert_eq!(zoom.get()?, None);
    assert!(named(&t, root, "Reset Zoom").is_err());
    zoom.set(Some((2., 5.)))?;
    cross.set(Some(3.))?;
    t.focus(plot)?;
    key(&mut t, KeyCode::Escape)?;
    assert_eq!(zoom.get()?, None);
    assert_eq!(cross.get()?, None);
    Ok(())
}
fn ink_rects(marks: &[Primitive], ink: Color) -> Vec<Rect> {
    marks
        .iter()
        .filter_map(|p| match p {
            Primitive::Fill(r, _, Brush::Solid(c)) if *c == ink => Some(*r),
            _ => None,
        })
        .collect()
}
#[test]
fn bar_mode_repositions_actual_marks_and_selection_reads_exact_values() -> Test {
    for orientation in [BarOrientation::Vertical, BarOrientation::Horizontal] {
        let mode = signal(BarMode::Grouped)?;
        let selected = signal(None)?;
        let hidden = signal(BTreeSet::new())?;
        let (mut t, root) = mount(
            BarChart::new(
                vec!["Jan".into(), "Feb".into()],
                vec![
                    BarSeries::new("a", "A", vec![2., -3.]),
                    BarSeries::new("b", "B", vec![5., 4.]),
                ],
            )
            .reactive_mode(mode)
            .selected_category(selected)
            .hidden_series(hidden)
            .orientation(orientation)
            .view(),
        )?;
        t.set_reduced_motion_policy(oxiview_core::ReducedMotionPolicy::Always)?;
        let plot = named(&t, root, "Bar chart")?;
        t.focus(plot)?;
        key(&mut t, KeyCode::ArrowRight)?;
        flush(&mut t)?;
        assert_eq!(selected.get()?, Some(0));
        assert!(text(&t, root, "Jan   A 2   B 5   Total 7"));
        let color = SeriesPalette::light().color(1);
        let grouped = ink_rects(&marks(&mut t)?, color);
        mode.set(BarMode::Stacked)?;
        let stacked = ink_rects(&marks(&mut t)?, color);
        assert_ne!(grouped, stacked);
        let p = at(t.bounds(plot)?, 0.8, 0.8);
        pointer(&mut t, p, None)?;
        assert_eq!(selected.get()?, Some(1));
        let pill = named(&t, root, "B")?;
        assert_eq!(
            t.style(pill)?.background,
            oxiview_style::linear::LinearPalette::light().accent_container
        );
        t.focus(pill)?;
        key(&mut t, KeyCode::Space)?;
        flush(&mut t)?;
        assert!(hidden.get()?.contains("b"));
        assert_eq!(t.style(pill)?.opacity, 0.5);
        assert!(text(&t, root, "Feb   A -3   Total -3"));
        key(&mut t, KeyCode::Enter)?;
        assert!(hidden.get()?.is_empty());
    }
    Ok(())
}
#[test]
fn scatter_marquee_counts_domain_points_and_reports_centroid() -> Test {
    let region = signal(None)?;
    let hover = signal(None)?;
    let points = [(0., 0.), (2., 4.), (4., 6.), (10., 10.)]
        .map(|(x, y)| ScatterPoint::new(x, y))
        .to_vec();
    let (mut t, root) = mount(
        ScatterChart::new(vec![ScatterSeries::new("s", "Samples", points)])
            .selected_region(region)
            .hovered_point(hover)
            .view(),
    )?;
    let plot = named(&t, root, "Scatter chart")?;
    let bounds = t.bounds(plot)?;
    let a = at(bounds, 0.1, 0.8);
    let b = at(bounds, 0.55, 0.25);
    pointer(&mut t, a, Some(true))?;
    pointer(&mut t, b, None)?;
    pointer(&mut t, b, Some(false))?;
    flush(&mut t)?;
    assert!(region.get()?.is_some());
    assert!(text(&t, root, "Selected 2   Centroid (3.00, 5.00)"));
    key(&mut t, KeyCode::Escape)?;
    assert_eq!(region.get()?, None);
    pointer(
        &mut t,
        Point::new(
            bounds.origin().x() + 8.,
            bounds.origin().y() + bounds.size().height() - 8.,
        ),
        None,
    )?;
    assert_eq!(hover.get()?, Some((0, 0)));
    Ok(())
}
#[test]
fn donut_uses_cubic_sectors_and_supports_plot_and_breakdown_selection() -> Test {
    let selected = signal(None)?;
    let (mut t, root) = mount(
        DonutChart::new(vec![
            DonutSlice::new("a", "A", 1.),
            DonutSlice::new("b", "B", 3.),
        ])
        .selected_slice(selected)
        .view(),
    )?;
    let plot = named(&t, root, "Donut chart")?;
    let bounds = t.bounds(plot)?;
    let center = at(bounds, 0.5, 0.5);
    let r = bounds.size().width().min(bounds.size().height()) * 0.5 - 8.;
    let p = Point::new(center.x() + r * 0.55, center.y() - r * 0.55);
    pointer(&mut t, p, Some(true))?;
    pointer(&mut t, p, Some(false))?;
    assert_eq!(selected.get()?, Some(0));
    key(&mut t, KeyCode::ArrowRight)?;
    flush(&mut t)?;
    assert!(text(&t, root, "3 · 75.0%"));
    let row = named(&t, root, "A  1  25.0%")?;
    let p = at(t.bounds(row)?, 0.5, 0.5);
    pointer(&mut t, p, Some(true))?;
    pointer(&mut t, p, Some(false))?;
    assert_eq!(selected.get()?, Some(0));
    assert!(marks(&mut t)?.iter().any(|p|matches!(p,Primitive::FillPath(path,_,_) if path.commands().iter().any(|c|matches!(c,PathCommand::CubicTo(..))))));
    let (mut empty, root) = mount(
        DonutChart::new(vec![
            DonutSlice::new("z", "Z", 0.),
            DonutSlice::new("bad", "Invalid", f64::NAN),
        ])
        .inner_radius_ratio(0.)
        .view(),
    )?;
    assert!(text(&empty, root, "0"));
    assert!(text(&empty, root, "Z  0  0.0%"));
    marks(&mut empty)?;
    Ok(())
}
#[test]
fn sparkline_tracks_stream_and_appearance_in_all_three_modes() -> Test {
    for kind in [
        SparklineKind::Line,
        SparklineKind::Area,
        SparklineKind::Columns,
    ] {
        let values = signal(vec![1., 4., 2.])?;
        let appearance = signal(AppearanceMode::Light)?;
        let (mut t, root) = mount(
            Sparkline::reactive(values)
                .kind(kind)
                .color_slot(2)
                .show_endpoints(true)
                .appearance(appearance)
                .view(),
        )?;
        assert_eq!(t.bounds(root)?.size(), Size::new(120., 28.));
        for mode in [AppearanceMode::Light, AppearanceMode::Dark] {
            appearance.set(mode)?;
            let marks = marks(&mut t)?;
            let palette = SeriesPalette::for_mode(mode);
            let color = palette.color(2);
            assert!(ink_rects(&marks, color).len() >= 3);
            if kind == SparklineKind::Area {
                assert!(marks.iter().any(|p|matches!(p,Primitive::FillPath(_,_,Brush::Solid(c)) if *c==palette.fill_tint(2,0.2))));
            }
        }
        values.set(Vec::new())?;
        assert!(ink_rects(&marks(&mut t)?, SeriesPalette::dark().color(2)).is_empty());
    }
    Ok(())
}

#[test]
fn sparse_zoom_draws_intersections_and_preserves_threshold_annotations() -> Test {
    let zoom = signal(Some((2., 3.)))?;
    let line = ChartSeries::new(
        "r",
        "Rate",
        vec![DataPoint::new(0., -1.), DataPoint::new(10., 9.)],
    )
    .stroke_width(3.);
    let (mut t, root) = mount(
        LineChart::new(vec![line])
            .zoom_domain(zoom)
            .y_bounds(Some((0., 10.)))
            .show_legend(false)
            .reference_lines(vec![
                ReferenceLine::horizontal(5., "Warning").tone(ReferenceTone::Warning),
            ])
            .view(),
    )?;
    let drawing = marks(&mut t)?;
    assert!(drawing.iter().any(
        |p| matches!(p,Primitive::StrokePath(path,s,_) if s.width==3. && path.commands().len()==2)
    ));
    assert_eq!(
        ink_rects(
            &drawing,
            oxiview_style::linear::LinearPalette::light().warning_border
        )
        .len(),
        1
    );
    assert!(text(&t, root, "Warning  5"));
    assert!(text(&t, root, "Rate  min 1  max 2  latest 2"));
    Ok(())
}

#[test]
fn standalone_legend_wraps_and_clicks_toggle_stable_keys() -> Test {
    let hidden = signal(BTreeSet::new())?;
    let items = (0..12)
        .map(|i| LegendItem::new(i.to_string(), format!("Measurement series {i}"), i))
        .collect();
    let (mut t, root) = mount(ChartLegend::new(items, hidden).view())?;
    let first = named(&t, root, "Measurement series 0")?;
    let last = named(&t, root, "Measurement series 11")?;
    assert!(t.bounds(last)?.origin().y() > t.bounds(first)?.origin().y());
    let p = at(t.bounds(last)?, 0.5, 0.5);
    pointer(&mut t, p, Some(true))?;
    pointer(&mut t, p, Some(false))?;
    flush(&mut t)?;
    assert_eq!(hidden.get()?, BTreeSet::from(["11".to_owned()]));
    assert_eq!(t.semantics(last)?.and_then(|s| s.selected), Some(false));
    Ok(())
}

#[test]
fn stacked_max_values_each_fill_half_the_plot() -> Test {
    let (mut tree, root) = mount(
        BarChart::new(
            vec!["Jan".into()],
            vec![
                BarSeries::new("a", "A", vec![f64::MAX]),
                BarSeries::new("b", "B", vec![f64::MAX]),
            ],
        )
        .show_legend(false)
        .bar_mode(BarMode::Stacked)
        .view(),
    )?;
    let primitives = marks(&mut tree)?;
    let height = tree
        .bounds(named(&tree, root, "Bar chart")?)?
        .size()
        .height();
    let mut segments = vec![];
    for slot in 0..2 {
        let rects = ink_rects(&primitives, SeriesPalette::light().color(slot));
        assert_eq!(rects.len(), 1);
        let rect = rects[0];
        assert!(rect.edges().into_iter().all(f64::is_finite));
        assert!((rect.size().height() - (height - 16.) / 2.).abs() < 1e-8);
        segments.push(rect);
    }
    assert_eq!(segments[0].edges()[1], segments[1].edges()[3]);
    Ok(())
}
