//! Linear Precision fallback theme and layout helpers for the Inspector UI.

use oxiview_base::CornerRadii;
use oxiview_core::{
    NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View, linear_tabular_text_style,
    linear_text_style, node, text,
};
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, FlexDirection, LayoutPatch, Length, Overflow,
    StylePatch, Theme,
    linear::{LinearPalette, TypeRole},
};
use std::sync::LazyLock;

/// Complete Inspector theme source combining standard widgets, extension widgets, and Inspector rules.
pub const INSPECTOR_THEME: &str = {
    const BASE: &str = oxiview_widgets_extra::theme::EXTRA_THEME;
    const RULES: &str = concat!("\n", include_str!("theme.toml"));
    static BYTES: [u8; BASE.len() + RULES.len()] = {
        let mut bytes = [0; BASE.len() + RULES.len()];
        let (base, rules) = bytes.split_at_mut(BASE.len());
        base.copy_from_slice(BASE.as_bytes());
        rules.copy_from_slice(RULES.as_bytes());
        bytes
    };
    // Concatenating two complete UTF-8 strings preserves character boundaries.
    match str::from_utf8(&BYTES) {
        Ok(source) => source,
        Err(_) => BASE,
    }
};

struct Installed;

/// Installs the combined Linear Precision theme required by the Inspector on `tree`.
///
/// # Errors
/// Returns a theme parse or tree attachment error if installation fails.
pub fn install_theme(tree: &mut UiTree) -> Result<bool, UiError> {
    if tree.attachment::<Installed>(tree.root())?.is_some() {
        return Ok(false);
    }
    static THEME: LazyLock<Result<Theme, String>> =
        LazyLock::new(|| Theme::from_toml(INSPECTOR_THEME).map_err(|e| e.to_string()));
    let changed = tree.set_theme_fallback(THEME.clone().map_err(UiError::Style)?)?;
    tree.set_attachment(tree.root(), Installed)?;
    Ok(changed)
}

pub(super) fn ui_text(content: impl Into<String>, role: TypeRole, theme_type: &str) -> View {
    text(content, text_style(role)).theme_type(theme_type)
}

pub(super) fn tabular_text(content: impl Into<String>, theme_type: &str) -> View {
    text(content, tabular_style()).theme_type(theme_type)
}

pub(super) fn text_style(role: TypeRole) -> TextStyle {
    linear_text_style(role, LinearPalette::light().text_primary)
}

pub(super) fn tabular_style() -> TextStyle {
    linear_tabular_text_style(TypeRole::TabularSm, LinearPalette::light().text_primary)
}

pub(super) fn column(gap: f64) -> View {
    node().style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(Length::Points(gap)),
            column_gap: Some(Length::Points(gap)),
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(super) fn row(gap: f64) -> View {
    node().style_patch(StylePatch {
        layout: LayoutPatch {
            display: Some(Display::Flex),
            flex_direction: Some(FlexDirection::Row),
            align_items: Some(Alignment::Center),
            row_gap: Some(Length::Points(gap)),
            column_gap: Some(Length::Points(gap)),
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(super) fn flex_fill(view: View) -> View {
    view.style_patch(StylePatch {
        layout: LayoutPatch {
            flex_grow: Some(1.0),
            flex_shrink: Some(1.0),
            min_width: Some(Length::Points(0.0)),
            min_height: Some(Length::Points(0.0)),
            ..Default::default()
        },
        ..Default::default()
    })
}

pub(super) fn toolbar(label: &str) -> View {
    row(8.0)
        .theme_type("inspector-toolbar")
        .semantics(NodeSemantics::new(SemanticRole::Toolbar, label))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(40.0)),
                padding: Some(Edges::symmetric(Length::Points(12.0), Length::Points(6.0))),
                border_width: Some(Edges {
                    top: 0.0,
                    right: 0.0,
                    bottom: 1.0,
                    left: 0.0,
                }),
                justify_content: Some(ContentAlignment::Start),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        })
}

pub(super) fn badge(label: impl Into<String>, active: bool) -> View {
    let theme_type = if active {
        "inspector-badge-active"
    } else {
        "inspector-badge"
    };
    row(4.0)
        .theme_type(theme_type)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::symmetric(Length::Points(8.0), Length::Points(2.0))),
                border_width: Some(Edges::all(1.0)),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            border_radii: Some(CornerRadii::uniform(4.0)),
            ..Default::default()
        })
        .child(tabular_text(label, theme_type))
}

pub(super) fn card(title: &str) -> View {
    column(8.0)
        .theme_type("inspector-card")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::all(Length::Points(12.0))),
                border_width: Some(Edges::all(1.0)),
                ..Default::default()
            },
            border_radii: Some(CornerRadii::uniform(8.0)),
            overflow: Some(Overflow::Clip),
            ..Default::default()
        })
        .child(ui_text(title, TypeRole::TitleSm, "inspector-text-primary"))
}

pub(super) fn padding_all(value: f64) -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            padding: Some(Edges::all(Length::Points(value))),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(super) fn clip_pane(content: View) -> View {
    flex_fill(
        column(0.0)
            .theme_type("inspector-pane")
            .style_patch(StylePatch {
                overflow: Some(Overflow::Clip),
                ..Default::default()
            })
            .child(flex_fill(content)),
    )
}
