//! Optical material constants and retained style builders for [`super::ClearGlassStudio`].

use oxiview_base::{Color, CornerRadii, PointerCursor};
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, Style,
};

/// Frosted Matte Acrylic (`Clear glass = OFF`) backdrop blur radius in points.
pub(super) const FROSTED_BLUR_SIGMA: f64 = 30.0;
/// Clear Liquid Glass (`Clear glass = ON`) backdrop blur radius in points.
pub(super) const CLEAR_BLUR_SIGMA: f64 = 16.0;
/// Frosted Matte Acrylic (`Clear glass = OFF`) sidebar tint alpha.
pub(super) const FROSTED_TINT_ALPHA: f64 = 0.58;
/// Clear Liquid Glass (`Clear glass = ON`) sidebar tint alpha.
pub(super) const CLEAR_TINT_ALPHA: f64 = 0.08;
/// Frosted Matte Acrylic subtle border rim alpha.
pub(super) const FROSTED_RIM_ALPHA: f64 = 0.10;
/// Clear Liquid Glass specular refraction border rim alpha.
pub(super) const CLEAR_RIM_ALPHA: f64 = 0.26;
/// Solid pitch-black obsidian right project stage surface (`#0B0C0F`).
pub(super) fn obsidian_stage_bg() -> Color {
    Color::from_rgba8(0x0B, 0x0C, 0x0F, 0xFF)
}

/// Crisp porcelain-white active navigation pill fill (`#F4F5F7`).
pub(super) fn porcelain_pill_bg() -> Color {
    Color::from_rgba8(0xF4, 0xF5, 0xF7, 0xF5)
}

/// Dark ink text color on the active porcelain navigation pill.
pub(super) fn porcelain_pill_fg() -> Color {
    Color::from_rgba8(0x0F, 0x11, 0x17, 0xFF)
}

/// Narrow Tier 1 icon rail width (`52pt`).
pub(super) const ICON_RAIL_WIDTH: f64 = 52.0;
/// Translucent Tier 2 workspace sidebar width (`224pt`).
pub(super) const SIDEBAR_WIDTH: f64 = 224.0;

/// Workspace navigation items rendered inside Tier 2.
pub(super) const NAV_ITEMS: [&str; 5] = ["Overview", "Projects", "Inbox", "Files", "Calendar"];

/// Tier 1 smoked-glass icon rail entries `(glyph, aria_label, has_alert_dot)`.
pub(super) const RAIL_ICONS: [(&str, &str, bool); 5] = [
    ("⌂", "Home", false),
    ("✦", "Studio", false),
    ("◎", "Chat", false),
    ("◷", "History", false),
    ("◈", "Alerts", true),
];

/// Linearly interpolates `a` to `b` by `t` clamped to `0.0..=1.0`.
pub(super) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    let k = t.clamp(0.0, 1.0);
    a + (b - a) * k
}

/// Computes the sidebar tint alpha for `clear_t` (`0.0 = Frosted`, `1.0 = Clear`).
pub(super) fn sidebar_tint_alpha_for(clear_t: f64) -> f64 {
    lerp(FROSTED_TINT_ALPHA, CLEAR_TINT_ALPHA, clear_t)
}

/// Computes the sidebar specular rim alpha for `clear_t` (`0.0 = Frosted`, `1.0 = Clear`).
pub(super) fn sidebar_rim_alpha_for(clear_t: f64) -> f64 {
    lerp(FROSTED_RIM_ALPHA, CLEAR_RIM_ALPHA, clear_t)
}

pub(super) fn outer_shell_style(min_height: f64) -> Style {
    Style {
        background: Color::from_rgba8(0x09, 0x0B, 0x0F, 0xFF),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x1C),
        border_radii: CornerRadii::uniform(18.0),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Percent(1.0),
            min_height: Length::Points(min_height),
            padding: Edges::all(Length::Points(26.0)),
            align_items: Alignment::Stretch,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn backdrop_layer_style() -> Style {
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

pub(super) fn focus_dim_scrim_style(focus_t: f64) -> Style {
    let alpha = (focus_t.clamp(0.0, 1.0) * 0.48 * 255.0).round() as u8;
    Style {
        hit_test: false,
        background: Color::from_rgba8(0x05, 0x07, 0x0B, alpha),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn floating_window_style(clear_t: f64) -> Style {
    let rim_a = (sidebar_rim_alpha_for(clear_t) * 255.0).round() as u8;
    let catch_a = (lerp(0.14, 0.36, clear_t) * 255.0).round() as u8;
    Style {
        background: Color::from_rgba8(0, 0, 0, 0),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, rim_a),
        border_radii: CornerRadii::uniform(16.0),
        overflow: Overflow::Clip,
        box_shadow: vec![
            BoxShadow {
                color: Color::from_rgba8(0x00, 0x00, 0x00, 0x8C),
                offset_x: 0.0,
                offset_y: 22.0,
                blur: 44.0,
                spread: -8.0,
                inset: false,
            },
            BoxShadow {
                color: Color::from_rgba8(0xFF, 0xFF, 0xFF, catch_a),
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            },
        ],
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Row,
            width: Length::Percent(1.0),
            flex_grow: 1.0,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn icon_rail_style(blur_sigma: f64, clear_t: f64, focus_t: f64) -> Style {
    let base_alpha = lerp(0.68, 0.24, clear_t) + focus_t.clamp(0.0, 1.0) * 0.14;
    let tint_a = (base_alpha.clamp(0.0, 0.92) * 255.0).round() as u8;
    let r = lerp(22.0, 34.0, clear_t).round() as u8;
    let g = lerp(25.0, 40.0, clear_t).round() as u8;
    let b = lerp(31.0, 48.0, clear_t).round() as u8;
    let rim_a = (lerp(0.12, 0.22, clear_t) * 255.0).round() as u8;
    let bevel_a = (lerp(0.08, 0.26, clear_t) * 255.0).round() as u8;
    Style {
        background: Color::from_rgba8(r, g, b, tint_a),
        backdrop_blur: blur_sigma.clamp(4.0, 48.0),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, rim_a),
        box_shadow: vec![BoxShadow {
            color: Color::from_rgba8(0xFF, 0xFF, 0xFF, bevel_a),
            offset_x: 1.0,
            offset_y: 0.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            width: Length::Points(ICON_RAIL_WIDTH),
            flex_shrink: 0.0,
            padding: Edges::symmetric(Length::Points(8.0), Length::Points(14.0)),
            border_width: Edges {
                right: 1.0,
                ..Edges::all(0.0)
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn sidebar_style(blur_sigma: f64, tint_alpha: f64, clear_t: f64, focus_t: f64) -> Style {
    let focus_boost = focus_t.clamp(0.0, 1.0) * 0.16;
    let alpha = (tint_alpha + focus_boost).clamp(0.04, 0.90);
    let tint_a = (alpha * 255.0).round() as u8;
    let r = lerp(26.0, 255.0, clear_t).round() as u8;
    let g = lerp(29.0, 255.0, clear_t).round() as u8;
    let b = lerp(34.0, 255.0, clear_t).round() as u8;
    let seam_a = (sidebar_rim_alpha_for(clear_t) * 255.0).round() as u8;
    let top_bevel_a = (lerp(0.10, 0.34, clear_t) * 255.0).round() as u8;
    let sky_top_a = (clear_t.clamp(0.0, 1.0) * 0.14 * 255.0).round() as u8;
    let sky_bot_a = (clear_t.clamp(0.0, 1.0) * 0.04 * 255.0).round() as u8;

    let background_gradient = if clear_t > 0.02 {
        Some(BackgroundGradient::Linear {
            angle_deg: 180.0,
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: Color::from_rgba8(0xFF, 0xFF, 0xFF, sky_top_a),
                },
                GradientStop {
                    position: 0.45,
                    color: Color::from_rgba8(0xE8, 0xF2, 0xFF, sky_bot_a),
                },
                GradientStop {
                    position: 1.0,
                    color: Color::from_rgba8(0x0A, 0x10, 0x16, sky_top_a),
                },
            ],
        })
    } else {
        None
    };

    Style {
        background: Color::from_rgba8(r, g, b, tint_a),
        background_gradient,
        backdrop_blur: blur_sigma.clamp(4.0, 48.0),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, seam_a),
        box_shadow: vec![BoxShadow {
            color: Color::from_rgba8(0xFF, 0xFF, 0xFF, top_bevel_a),
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            justify_content: ContentAlignment::SpaceBetween,
            width: Length::Points(SIDEBAR_WIDTH),
            flex_shrink: 0.0,
            padding: Edges::all(Length::Points(14.0)),
            row_gap: Length::Points(12.0),
            border_width: Edges {
                right: 1.0,
                ..Edges::all(0.0)
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn rail_brand_tile_style() -> Style {
    Style {
        background: porcelain_pill_bg(),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x44),
        border_radii: CornerRadii::uniform(9.0),
        layout: LayoutStyle {
            width: Length::Points(30.0),
            height: Length::Points(30.0),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn rail_icon_style(active: bool) -> Style {
    let bg = if active {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x26)
    } else {
        Color::from_rgba8(0, 0, 0, 0)
    };
    let border = if active {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x32)
    } else {
        Color::from_rgba8(0, 0, 0, 0)
    };
    Style {
        background: bg,
        border_color: border,
        border_radii: CornerRadii::uniform(9.0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(34.0),
            height: Length::Points(34.0),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn search_pill_style() -> Style {
    Style {
        background: Color::from_rgba8(0x0F, 0x12, 0x18, 0x52),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x1E),
        border_radii: CornerRadii::uniform(8.0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            width: Length::Percent(1.0),
            height: Length::Points(30.0),
            padding: Edges::symmetric(Length::Points(10.0), Length::Points(4.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn nav_row_style(active: bool, hovered: bool) -> Style {
    if active {
        return Style {
            background: porcelain_pill_bg(),
            border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x60),
            border_radii: CornerRadii::uniform(8.0),
            cursor: Some(PointerCursor::Hand),
            box_shadow: vec![BoxShadow {
                color: Color::from_rgba8(0x00, 0x00, 0x00, 0x2E),
                offset_x: 0.0,
                offset_y: 4.0,
                blur: 10.0,
                spread: -2.0,
                inset: false,
            }],
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                height: Length::Points(32.0),
                padding: Edges::symmetric(Length::Points(10.0), Length::Points(4.0)),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };
    }
    if hovered {
        // Translucent liquid-glass hover pill with 1pt top specular catchlight.
        return Style {
            background: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x29),
            border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x36),
            border_radii: CornerRadii::uniform(8.0),
            cursor: Some(PointerCursor::Hand),
            box_shadow: vec![BoxShadow {
                color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x56),
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            }],
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                width: Length::Percent(1.0),
                height: Length::Points(32.0),
                padding: Edges::symmetric(Length::Points(10.0), Length::Points(4.0)),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };
    }
    Style {
        background: Color::from_rgba8(0, 0, 0, 0),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(8.0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            width: Length::Percent(1.0),
            height: Length::Points(32.0),
            padding: Edges::symmetric(Length::Points(10.0), Length::Points(4.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn project_stage_style() -> Style {
    Style {
        background: obsidian_stage_bg(),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            min_width: Length::Points(360.0),
            padding: Edges::all(Length::Points(24.0)),
            row_gap: Length::Points(18.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn avatar_badge_style(bg: Color, overlap: bool) -> Style {
    Style {
        background: bg,
        border_color: obsidian_stage_bg(),
        border_radii: CornerRadii::uniform(13.0),
        layout: LayoutStyle {
            width: Length::Points(26.0),
            height: Length::Points(26.0),
            margin: Edges {
                left: Length::Points(if overlap { -6.0 } else { 0.0 }),
                ..Edges::all(Length::Points(0.0))
            },
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(2.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn share_pill_style() -> Style {
    Style {
        background: Color::from_rgba8(0x18, 0x1B, 0x24, 0xE6),
        border_color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x24),
        border_radii: CornerRadii::uniform(999.0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            padding: Edges::symmetric(Length::Points(12.0), Length::Points(5.0)),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

pub(super) fn thumb_card_style(selected: bool, accent: Color) -> Style {
    Style {
        background: Color::from_rgba8(0x14, 0x17, 0x20, 0xFF),
        border_color: if selected {
            accent
        } else {
            Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x1A)
        },
        border_radii: CornerRadii::uniform(10.0),
        overflow: Overflow::Clip,
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Relative,
            flex_grow: 1.0,
            height: Length::Points(68.0),
            border_width: Edges::all(if selected { 2.0 } else { 1.0 }),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
