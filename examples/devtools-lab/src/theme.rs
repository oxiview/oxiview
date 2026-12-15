//! Linear Precision theme and typography helpers for the DevTools Lab task board.

use oxiview::{
    UiError, UiTree, View, node,
    style::{
        Alignment, Display, Edges, FlexDirection, LayoutPatch, Length, StylePatch, Theme,
        linear::{LinearPalette, TypeRole},
    },
    text::{TextStyle, linear_tabular_text_style, linear_text_style},
};

/// Embedded Linear Precision theme rules for the DevTools Lab task board.
pub(crate) const LAB_THEME: &str = include_str!("theme.toml");

/// Installs the Linear Precision base theme and task board rules on a UI tree.
pub(crate) fn install_lab_theme(tree: &mut UiTree) -> Result<(), UiError> {
    let theme = Theme::from_linear_toml(LAB_THEME).map_err(|e| UiError::View(e.to_string()))?;
    tree.set_theme(theme)?;
    Ok(())
}

/// Returns a Linear Precision text style for the given typographic role.
pub(crate) fn text_role(role: TypeRole) -> TextStyle {
    linear_text_style(role, LinearPalette::light().text_primary)
}

/// Returns a Linear Precision tabular-figure text style for counters and metrics.
pub(crate) fn tabular_role(role: TypeRole) -> TextStyle {
    linear_tabular_text_style(role, LinearPalette::light().text_primary)
}

/// Builds a vertical flex column container with the given logical gap.
pub(crate) fn column(gap: f64) -> View {
    node().style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(Length::Points(gap)),
            ..Default::default()
        },
        ..Default::default()
    })
}

/// Builds a horizontal flex row container with centered cross-axis alignment.
pub(crate) fn row(gap: f64) -> View {
    node().style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(Alignment::Center),
            column_gap: Some(Length::Points(gap)),
            ..Default::default()
        },
        ..Default::default()
    })
}

/// Builds a uniform padding patch in logical points.
pub(crate) fn padding_all(points: f64) -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            padding: Some(Edges::all(Length::Points(points))),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Builds a compact status pill badge.
pub(crate) fn badge(label: impl Into<String>, accent: bool) -> View {
    let (theme_type, text_theme) = if accent {
        ("lab-badge-accent", "lab-text-accent")
    } else {
        ("lab-badge", "lab-text-secondary")
    };
    node()
        .theme_type(theme_type)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(Display::Flex),
                align_items: Some(Alignment::Center),
                flex_shrink: Some(0.0),
                padding: Some(Edges::axes(Length::Points(2.0), Length::Points(10.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(oxiview::text(label, tabular_role(TypeRole::CaptionXs)).theme_type(text_theme))
}
