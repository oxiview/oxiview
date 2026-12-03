//! Shared passive keycap for native controls and the low-level examples.
//! The keycap and glyph theme fragments follow the mounted window's appearance.

#[path = "ink.rs"]
pub(crate) mod ink;
#[path = "shortcut.rs"]
mod shortcut;

use oxiview_core::{NodeSemantics, SemanticRole, TextAlign, View, linear_text_style, node, text};
use oxiview_style::{
    Alignment, Edges, LayoutPatch,
    Length::Points,
    StylePatch,
    linear::{LinearMetrics, LinearPalette, TypeRole},
};
use shortcut::ShortcutGlyph;

pub(crate) fn keycap(label_text: &str) -> View {
    node()
        .theme_type("keycap")
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                height: Some(Points(18.)),
                align_items: Some(Alignment::Center),
                align_self: Some(Some(Alignment::Center)),
                flex_shrink: Some(0.),
                border_width: Some(Edges::all(LinearMetrics::BORDER_WIDTH)),
                padding: Some(Edges {
                    left: Points(5.),
                    right: Points(5.),
                    top: Points(1.),
                    bottom: Points(1.),
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::Label, label_text))
        .child(keycap_content(label_text))
}

pub(crate) fn keycap_content(label_text: &str) -> View {
    match ShortcutGlyph::split(label_text) {
        None => caption(label_text).center_single_line_cap(),
        Some((symbol, "")) => symbol.view(),
        Some((symbol, suffix)) => node()
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: LayoutPatch {
                    align_items: Some(Alignment::Center),
                    column_gap: Some(Points(2.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .children([symbol.view(), caption(suffix)]),
    }
}

fn caption(source: &str) -> View {
    let mut style = linear_text_style(TypeRole::CodeSm, LinearPalette::light().text_primary);
    style.font_size = 11.;
    style.line_height = 14. / 11.;
    style.align = TextAlign::Center;
    if let Some(family) = &mut style.family {
        family.push_str(r#", "Noto Sans""#);
    }
    text(source, style)
        .theme_type("keycap-label")
        .style_patch(StylePatch {
            hit_test: Some(false),
            // Give a single letter a stable cell even in a proportional fallback font.
            layout: LayoutPatch {
                min_width: Some(Points(8.)),
                ..Default::default()
            },
            ..Default::default()
        })
}
