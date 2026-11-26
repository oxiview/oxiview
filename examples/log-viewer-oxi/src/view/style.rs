//! Palette, typography, and layout shared by the shell and record views.

use super::Ui;
use oxiview_core::{TextStyle, View, linear_text_style, node, text};
use oxiview_style::{Edges, LayoutStyle, Length, Overflow, Style, StylePatch, linear::TypeRole};

pub(super) const INK: &str = "log-text";
pub(super) const MUTED: &str = "log-text-secondary";
pub(super) const ELEVATED: &str = "log-surface-elevated";
pub(super) const BASE: &str = "log-surface-base";
pub(super) const CANVAS: &str = "log-surface-canvas";
pub(super) const LINE: &str = "log-divider";

pub(super) fn surface(style: Style, role: &str) -> View {
    node().theme_type(role).style_patch(StylePatch {
        layout: style.layout.into(),
        overflow: Some(style.overflow),
        hit_test: Some(style.hit_test),
        stationary_hover_updates: Some(style.stationary_hover_updates),
        ..Default::default()
    })
}

pub(super) fn px(n: f64) -> Length {
    Length::Points(n)
}

pub(super) fn pad(x: f64, y: f64) -> Edges<Length> {
    Edges {
        left: px(x),
        right: px(x),
        top: px(y),
        bottom: px(y),
    }
}

pub(super) fn fill() -> LayoutStyle {
    LayoutStyle {
        flex_basis: px(0.),
        flex_grow: 1.,
        min_width: px(0.),
        min_height: px(0.),
        ..Default::default()
    }
}

pub(super) fn typeface(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, TextStyle::default().color);
    if cfg!(test)
        && let Some(family) = &mut style.family
    {
        family.push_str(", \"Noto Sans\"");
    }
    style
}

pub(super) fn label(
    ui: &Ui,
    value: impl Into<String>,
    font: TextStyle,
    layout: LayoutStyle,
    role: &str,
) -> View {
    text(ui.text.clone(), value, font)
        .theme_type(role)
        .style(Style {
            layout,
            hit_test: false,
            overflow: Overflow::Clip,
            ..Default::default()
        })
}

pub(super) fn caption(ui: &Ui, value: impl Into<String>, width: Length, role: &str) -> View {
    label(
        ui,
        value,
        typeface(TypeRole::LabelSm),
        LayoutStyle {
            width,
            height: px(16.),
            ..Default::default()
        },
        role,
    )
}
