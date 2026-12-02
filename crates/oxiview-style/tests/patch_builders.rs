//! Checks compact box geometry and sparse patch declarations through the public API.

use oxiview_base::{Color, CornerRadii};
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, FlexDirection, LayoutPatch, Length, Style,
    StyleError, StylePatch,
};

#[test]
fn edge_axis_constructors_preserve_order_and_work_in_constants() {
    const AXES: Edges<Length> = Edges::axes(Length::Percent(0.1), Length::Points(4.0));
    assert_eq!(Edges::symmetric(1, 2).values(), [1, 1, 2, 2]);
    assert_eq!(
        AXES,
        Edges::symmetric(Length::Percent(0.1), Length::Points(4.0))
    );
}

#[test]
fn edge_shorthands_zero_unspecified_edges_in_logical_points() {
    let value = Length::Percent(0.5);
    let zero = Length::Points(0.0);
    for (lengths, points, expected) in [
        (
            Edges::horizontal(value),
            Edges::horizontal(1.0),
            [1., 1., 0., 0.],
        ),
        (
            Edges::vertical(value),
            Edges::vertical(1.0),
            [0., 0., 1., 1.],
        ),
        (Edges::top(value), Edges::top(1.0), [0., 0., 1., 0.]),
        (Edges::bottom(value), Edges::bottom(1.0), [0., 0., 0., 1.]),
        (Edges::left(value), Edges::left(1.0), [1., 0., 0., 0.]),
        (Edges::right(value), Edges::right(1.0), [0., 1., 0., 0.]),
    ] {
        assert_eq!(points.values(), expected);
        assert_eq!(
            lengths.values(),
            expected.map(|edge| if edge == 0.0 { zero } else { value })
        );
    }
}

#[test]
fn layout_presets_override_only_the_corresponding_flex_properties() {
    let gap = Length::Points(7.0);
    let zero = Length::Points(0.0);
    assert_eq!(LayoutPatch::new(), LayoutPatch::default());
    assert_eq!(
        LayoutPatch::row(gap),
        LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Row),
            column_gap: Some(gap),
            ..LayoutPatch::default()
        }
    );
    assert_eq!(
        LayoutPatch::column(gap),
        LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(gap),
            ..LayoutPatch::default()
        }
    );
    assert_eq!(
        LayoutPatch::fill(),
        LayoutPatch {
            flex_grow: Some(1.0),
            flex_basis: Some(zero),
            min_width: Some(zero),
            min_height: Some(zero),
            ..LayoutPatch::default()
        }
    );
    assert_eq!(
        LayoutPatch::fixed(),
        LayoutPatch {
            flex_shrink: Some(0.0),
            ..LayoutPatch::default()
        }
    );
}

#[test]
fn chained_style_declarations_preserve_unrelated_resolved_values() {
    let mut style = Style::default();
    style.layout.max_height = Length::Percent(0.9);
    style.z_index = Some(12);
    let x = Length::Points(10.0);
    let y = Length::Percent(0.5);
    let layout = LayoutPatch::new()
        .size(x, y)
        .padding(Edges::vertical(x))
        .margin(Edges::left(y))
        .border_width(Edges::bottom(1.0))
        .align_items(Alignment::Center)
        .justify_content(ContentAlignment::SpaceBetween);
    assert_eq!((layout.width, layout.height), (Some(x), Some(y)));
    let background = Color::from_rgba8(255, 0, 64, 255);
    let border = Color::from_rgba8(0, 0, 64, 128);
    let radii = CornerRadii::uniform(4.0);
    let patch = StylePatch::layout(layout.width(y).height(x))
        .with_background(background)
        .with_border_color(border)
        .with_radii(radii)
        .with_opacity(0.75)
        .inert();
    assert_eq!(patch.validate(), Ok(()));
    patch.apply_to(&mut style);
    assert_eq!((style.layout.width, style.layout.height), (y, x));
    assert_eq!(style.layout.padding, Edges::vertical(x));
    assert_eq!(style.layout.margin, Edges::left(y));
    assert_eq!(style.layout.border_width, Edges::bottom(1.0));
    assert_eq!(style.layout.align_items, Alignment::Center);
    assert_eq!(style.layout.justify_content, ContentAlignment::SpaceBetween);
    assert_eq!(style.background, background);
    assert_eq!(style.border_color, border);
    assert_eq!(style.border_radii, radii);
    assert_eq!(style.opacity, 0.75);
    assert!(!style.hit_test);
    assert_eq!(style.layout.max_height, Length::Percent(0.9));
    assert_eq!(style.z_index, Some(12));
}

#[test]
fn invalid_builder_values_reach_style_validation() {
    assert_eq!(
        StylePatch::layout(LayoutPatch::new().border_width(Edges::left(-1.0))).validate(),
        Err(StyleError {
            property: "border_width"
        })
    );
    assert_eq!(
        StylePatch::default().with_opacity(f64::NAN).validate(),
        Err(StyleError {
            property: "opacity"
        })
    );
}
