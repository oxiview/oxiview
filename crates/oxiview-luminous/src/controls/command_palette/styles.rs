//! Layout and optical glass styles for [`super::OpticalCommandPalette`].

use super::LuminousCommandItem;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, PointerCursor};
use oxiview_core::{View, node, text};
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, Style,
};
use oxiview_widgets::Icon;

pub(super) const PALETTE_WIDTH: f64 = 580.0;
pub(super) const ROW_HEIGHT: f64 = 38.0;
pub(super) const FIELD_HEIGHT: f64 = 42.0;
pub(super) const ROW_RADIUS: f64 = 8.0;
pub(super) const LIST_MAX_HEIGHT: f64 = 8.0 * ROW_HEIGHT;

pub(super) fn edge_fade_alpha_mask(top: bool, bottom: bool) -> BackgroundGradient {
    BackgroundGradient::Linear {
        angle_deg: 180.0,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: Color::from_rgba8(255, 255, 255, if top { 0 } else { 255 }),
            },
            GradientStop {
                position: 0.032,
                color: Color::from_rgba8(255, 255, 255, 255),
            },
            GradientStop {
                position: 0.968,
                color: Color::from_rgba8(255, 255, 255, 255),
            },
            GradientStop {
                position: 1.0,
                color: Color::from_rgba8(255, 255, 255, if bottom { 0 } else { 255 }),
            },
        ],
    }
}

pub(super) fn backdrop_style() -> Style {
    Style {
        backdrop_blur: 8.,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            align_items: Alignment::Start,
            justify_content: ContentAlignment::Center,
            padding: Edges::all(Length::Points(20.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn panel_glass_style(palette: LuminousPalette, rows: usize, footer: bool) -> Style {
    const PANEL_PADDING: f64 = 8.0;
    const FIELD_GAP: f64 = 8.0;
    let height = 2.0 * (PANEL_PADDING + 1.0)
        + FIELD_HEIGHT
        + FIELD_GAP
        + if footer { 35. } else { 0. }
        + (rows.max(1) as f64 * ROW_HEIGHT).min(LIST_MAX_HEIGHT);
    Style {
        background: palette.glass_fill,
        backdrop_blur: 24.0,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(16.0),
        overflow: Overflow::Clip,
        box_shadow: vec![BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            width: Length::Percent(1.0),
            max_width: Length::Points(PALETTE_WIDTH),
            height: Length::Points(height),
            max_height: Length::Percent(1.0),
            padding: Edges::all(Length::Points(PANEL_PADDING)),
            row_gap: Length::Points(FIELD_GAP),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn list_style() -> Style {
    Style {
        z_index: Some(0),
        overflow: Overflow::Clip,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            max_height: Length::Points(LIST_MAX_HEIGHT),
            min_height: Length::Points(0.0),
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn rows_stack_style() -> Style {
    Style {
        z_index: Some(1),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn row_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            height: Length::Points(ROW_HEIGHT),
            flex_shrink: 0.0,
            padding: Edges::symmetric(Length::Points(12.0), Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn active_pill_style(palette: LuminousPalette, y: f64, visible: bool) -> Style {
    Style {
        z_index: Some(0),
        hit_test: false,
        background: palette.obsidian_core,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(ROW_RADIUS),
        opacity: if visible { 1.0 } else { 0.0 },
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Absolute,
            height: Length::Points(ROW_HEIGHT),
            inset: Edges {
                left: Length::Points(0.0),
                right: Length::Points(0.0),
                top: Length::Points(y),
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn comet_layer_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn command_label(item: &LuminousCommandItem, p: LuminousPalette) -> View {
    let label = text(
        &item.title,
        luminous_text_style(LuminousTypeRole::Body, p.text_primary),
    );
    if let Some(icon) = item.icon {
        node()
            .style(oxiview_style::Style {
                layout: oxiview_style::LayoutStyle {
                    align_items: oxiview_style::Alignment::Center,
                    column_gap: Length::Points(7.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(Icon::new(icon).color(p.text_secondary).size(14.).view())
            .child(label)
    } else {
        label
    }
}
