//! Selects native Scene artwork for the effective window appearance.

use oxiview_core::{View, node};
use oxiview_scene::Primitive;
use oxiview_style::{Edges, LayoutPatch, Length, Overflow, Position, StylePatch};

/// Wraps up to 16 × 16 logical points of palette-dependent strokes in an inline box.
pub(crate) fn adaptive_ink(light: Vec<Primitive>, dark: Vec<Primitive>) -> View {
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Relative),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(layer("control-glyph-light", light))
        .child(layer("control-glyph-dark", dark))
}

// Scene brushes store literal colors. The active theme opens a 16-point clip on its
// layer and collapses the other, including when the app overrides the OS appearance.
fn layer(role: &str, content: Vec<Primitive>) -> View {
    node()
        .theme_type(role)
        .style_patch(StylePatch {
            hit_test: Some(false),
            overflow: Some(Overflow::Clip),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges {
                    left: Length::Points(0.),
                    top: Length::Points(0.),
                    ..Edges::all(Length::Auto)
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .content(content)
}
