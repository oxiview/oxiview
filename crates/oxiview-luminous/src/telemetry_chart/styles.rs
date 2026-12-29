//! Layout styles for [`super::LuminousTelemetryChart`] and [`super::RangeScrubber`].

use crate::palette::LuminousPalette;
use oxiview_base::{CornerRadii, PointerCursor};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Position, Style,
};

pub(super) const CHART_HEIGHT: f64 = 214.0;
pub(super) const SCRUBBER_HEIGHT: f64 = 28.0;

pub(super) fn root_style() -> Style {
    Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(8.0),
            width: Length::Percent(1.0),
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

pub(super) fn hud_glass_style(palette: LuminousPalette, x: f64) -> Style {
    Style {
        hit_test: false,
        background: palette.glass_fill,
        backdrop_blur: 18.0,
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
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(2.),
            width: Length::Points(186.),
            padding: Edges::symmetric(Length::Points(11.), Length::Points(8.)),
            border_width: Edges::all(1.0),
            inset: Edges {
                top: Length::Points(10.0),
                left: Length::Points(x),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn hud_row() -> Style {
    Style {
        hit_test: false,
        layout: LayoutStyle {
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            ..Default::default()
        },
        ..Default::default()
    }
}
