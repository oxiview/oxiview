//! Layout styles for [`super::LuminousTelemetryChart`] and [`super::RangeScrubber`].

use crate::palette::LuminousPalette;
use oxiview_base::{CornerRadii, PointerCursor};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Position, Style,
};

pub(super) const CHART_HEIGHT: f64 = 200.0;
pub(super) const SCRUBBER_HEIGHT: f64 = 42.0;

pub(super) fn root_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.plate,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(14.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(10.0),
            padding: Edges::all(Length::Points(14.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn canvas_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.well,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(10.0),
        overflow: Overflow::Clip,
        cursor: Some(PointerCursor::Crosshair),
        layout: LayoutStyle {
            position: Position::Relative,
            height: Length::Points(CHART_HEIGHT),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn scrubber_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.well,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(8.0),
        overflow: Overflow::Clip,
        cursor: Some(PointerCursor::Grab),
        layout: LayoutStyle {
            height: Length::Points(SCRUBBER_HEIGHT),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn hud_glass_style(palette: LuminousPalette) -> Style {
    Style {
        hit_test: false,
        background: palette.glass_fill,
        backdrop_blur: 20.0,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(8.0),
        box_shadow: vec![BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            position: Position::Absolute,
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Start,
            column_gap: Length::Points(12.0),
            padding: Edges::symmetric(Length::Points(10.0), Length::Points(6.0)),
            border_width: Edges::all(1.0),
            inset: Edges {
                top: Length::Points(10.0),
                left: Length::Points(12.0),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
