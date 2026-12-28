//! Layout styles for [`super::SignalPulseDag`] and [`super::OpticalLoupe`].

use super::render::{CARD_HEIGHT, CARD_WIDTH, DagNodeId, LOUPE_DIAMETER, STAGE_HEIGHT};
use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{Color, CornerRadii, Point, PointerCursor};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Position, Style,
};

pub(super) fn dag_root_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.well,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(14.0),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Percent(1.0),
            height: Length::Points(STAGE_HEIGHT),
            flex_shrink: 0.0,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn stage_content_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn overlay_fill_style() -> Style {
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

pub(super) fn dag_card_style(
    palette: LuminousPalette,
    dag_id: DagNodeId,
    pos: Point,
    flash: f64,
) -> Style {
    let is_glass = dag_id == DagNodeId::GlassPass;
    let border_color = if flash > 0.01 {
        let accent = match dag_id {
            DagNodeId::VirtualTable => palette.emerald,
            _ => palette.cyan,
        };
        with_alpha(accent, (0.45 + 0.55 * flash) as f32)
    } else {
        palette.border_strong
    };
    let mut shadows = vec![BoxShadow {
        color: palette.catchlight,
        offset_x: 0.0,
        offset_y: 1.0,
        blur: 0.0,
        spread: 0.0,
        inset: true,
    }];
    if flash > 0.01 {
        shadows.push(BoxShadow {
            color: with_alpha(palette.cyan, (0.42 * flash) as f32),
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 10.0 * flash,
            spread: 0.5,
            inset: false,
        });
    }
    Style {
        background: if is_glass {
            palette.glass_fill
        } else {
            palette.plate
        },
        backdrop_blur: if is_glass { 18.0 } else { 0.0 },
        border_color,
        border_radii: CornerRadii::uniform(10.0),
        box_shadow: shadows,
        cursor: Some(PointerCursor::Grab),
        layout: LayoutStyle {
            position: Position::Absolute,
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(6.0),
            width: Length::Points(CARD_WIDTH),
            height: Length::Points(CARD_HEIGHT),
            padding: Edges::all(Length::Points(10.0)),
            border_width: Edges::all(1.0),
            inset: Edges {
                left: Length::Points(pos.x()),
                top: Length::Points(pos.y()),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn loupe_overlay_style(center: Point, active: bool) -> Style {
    let half = LOUPE_DIAMETER * 0.5;
    Style {
        hit_test: false,
        opacity: if active { 1.0 } else { 0.0 },
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            flex_direction: FlexDirection::Column,
            align_items: Alignment::Center,
            row_gap: Length::Points(4.0),
            inset: Edges {
                left: Length::Points(center.x() - half),
                top: Length::Points(center.y() - half),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn loupe_lens_style(palette: LuminousPalette) -> Style {
    Style {
        hit_test: false,
        background: palette.obsidian_core,
        border_color: palette.incandescent,
        border_radii: CornerRadii::uniform(LOUPE_DIAMETER * 0.5),
        overflow: Overflow::Clip,
        box_shadow: vec![BoxShadow {
            color: with_alpha(palette.cyan, 0.45),
            offset_x: 0.0,
            offset_y: 4.0,
            blur: 14.0,
            spread: 0.5,
            inset: false,
        }],
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(LOUPE_DIAMETER),
            height: Length::Points(LOUPE_DIAMETER),
            border_width: Edges::all(1.5),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn loupe_badge_style(palette: LuminousPalette) -> Style {
    Style {
        hit_test: false,
        background: palette.obsidian_core,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(4.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            padding: Edges::symmetric(Length::Points(6.0), Length::Points(2.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
