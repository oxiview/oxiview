//! Layout styles for [`super::odometer::RollingOdometer`].

use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{Affine, Color, CornerRadii};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Position, Style,
};

pub(super) const DIGIT_VIEWPORT_HEIGHT: f64 = 28.0;
pub(super) const DIGIT_CELL_WIDTH: f64 = 15.0;

pub(super) fn odometer_shell_style(palette: LuminousPalette, flash_intensity: f64) -> Style {
    let active = flash_intensity > 0.01;
    let border_color = if active {
        with_alpha(palette.cyan, (0.35 + 0.65 * flash_intensity) as f32)
    } else {
        palette.border_hairline
    };
    let box_shadow = if active {
        vec![BoxShadow {
            color: with_alpha(palette.cyan, (0.42 * flash_intensity) as f32),
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 10.0 * flash_intensity,
            spread: 0.5,
            inset: false,
        }]
    } else {
        Vec::new()
    };
    Style {
        background: palette.plate,
        backdrop_blur: if palette.plate.to_srgb()[3] < 1. {
            14.
        } else {
            0.
        },
        border_color,
        border_radii: CornerRadii::uniform(12.0),
        box_shadow,
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(4.0),
            padding: Edges::symmetric(Length::Points(15.0), Length::Points(13.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn slots_row_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn digit_viewport_style() -> Style {
    Style {
        overflow: Overflow::Clip,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(DIGIT_CELL_WIDTH),
            height: Length::Points(DIGIT_VIEWPORT_HEIGHT),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn reel_style(digit_position: f64) -> Style {
    let offset_y = -digit_position.clamp(0.0, 9.0) * DIGIT_VIEWPORT_HEIGHT;
    Style {
        hit_test: false,
        transform: Affine::new([1.0, 0.0, 0.0, 1.0, 0.0, offset_y]),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            width: Length::Points(DIGIT_CELL_WIDTH),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn digit_cell_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            width: Length::Points(DIGIT_CELL_WIDTH),
            height: Length::Points(DIGIT_VIEWPORT_HEIGHT),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn static_glyph_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            height: Length::Points(DIGIT_VIEWPORT_HEIGHT),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
