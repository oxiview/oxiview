//! Pairs a decorative in-field warning with a single accessible explanation below it.

use crate::controls::{
    glyph::{adaptive_ink, circle},
    label, px,
};
use oxiview_base::{BezierPath, Color, PathCommand, Point};
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    Edges, LayoutPatch, StylePatch,
    linear::{LinearPalette, TypeRole},
};

#[derive(Clone, Copy)]
pub(super) struct Alert {
    icon: NodeId,
    row: NodeId,
}

impl Alert {
    pub(super) fn mount(
        tree: &mut UiTree,
        host: NodeId,
        shell: NodeId,
        style: TextStyle,
        message: &str,
    ) -> Result<Self, UiError> {
        let message_view = label(message, style, TypeRole::BodySm, "text-field-validation")
            .semantics(NodeSemantics::new(SemanticRole::Alert, message))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    min_width: Some(px(0.)),
                    flex_shrink: Some(0.),
                    margin: Some(Edges {
                        top: px(5.),
                        ..Edges::all(px(0.))
                    }),
                    ..Default::default()
                },
                ..Default::default()
            });
        let parts = tree.mount_many([(shell, error_icon()?), (host, message_view)])?;
        let &[icon, row] = parts.as_slice() else {
            return Err(UiError::View("missing text field error indicators".into()));
        };
        Ok(Self { icon, row })
    }

    pub(super) fn message(self, tree: &UiTree) -> Result<&str, UiError> {
        tree.semantics(self.row)?
            .map(|sem| sem.label.as_str())
            .ok_or_else(|| UiError::View("missing validation alert".into()))
    }

    pub(super) fn set_message(self, tree: &mut UiTree, message: &str) -> Result<(), UiError> {
        tree.set_text(self.row, message)?;
        tree.set_semantics(
            self.row,
            Some(NodeSemantics::new(SemanticRole::Alert, message)),
        )
    }

    pub(super) fn remove(self, tree: &mut UiTree) -> Result<(), UiError> {
        tree.remove(self.icon)?;
        tree.remove(self.row)
    }
}

fn error_icon() -> Result<View, UiError> {
    let ring = circle(Point::new(7.5, 7.5), 6.)?;
    let mark = BezierPath::new(vec![
        PathCommand::MoveTo(Point::new(7.5, 4.4)),
        PathCommand::LineTo(Point::new(7.5, 8.)),
        PathCommand::MoveTo(Point::new(7.5, 10.5)),
        // A short segment yields a round dot even for backends that drop zero-length strokes.
        PathCommand::LineTo(Point::new(7.5, 10.55)),
    ])
    .map_err(|error| UiError::View(error.to_string()))?;
    let strokes = |color: Color| {
        vec![
            Primitive::StrokePath(ring.clone(), StrokeStyle::new(1.4), Brush::Solid(color)),
            Primitive::StrokePath(mark.clone(), StrokeStyle::round(1.5), Brush::Solid(color)),
        ]
    };
    Ok(adaptive_ink(
        strokes(LinearPalette::light().error),
        strokes(LinearPalette::dark().error),
    )
    .style_patch(StylePatch {
        layout: LayoutPatch {
            width: Some(px(15.)),
            height: Some(px(15.)),
            flex_shrink: Some(0.),
            ..Default::default()
        },
        ..Default::default()
    }))
}
