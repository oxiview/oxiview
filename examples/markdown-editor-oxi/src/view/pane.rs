//! Document frames keep the active outline on the source pane throughout an editing session.

use super::{Slot, Ui, bar, editor, fill, label, padding, px, status_dot};
use oxiview_base::CornerRadii;
use oxiview_core::{FocusEventKind, NodeSemantics, SemanticRole, UiError, View, node};
use oxiview_style::{FlexDirection, LayoutPatch, Overflow, StylePatch, linear::TypeRole};

pub(super) fn source_pane(ui: &Ui) -> View {
    let dot = Slot::default();
    let heading = Slot::default();
    let header = pane_header()
        .child(dot.mount(status_dot("active-pane-dot")))
        .child(heading.mount(label(
            "Markdown source",
            TypeRole::LabelSm,
            "secondary-text",
        )));
    let source = ui.source.clone();
    let body = editor(source.clone(), "Markdown source", TypeRole::CodeMd)
        .theme_type("source-editor")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(padding(14., 14.)),
                ..fill()
            },
            ..Default::default()
        });

    document_pane(header, body).on_setup(move |tree, pane| {
        let source = source
            .node()
            .ok_or_else(|| UiError::View("Source editor is missing".into()))?;
        let (dot, heading) = (dot.get()?, heading.get()?);
        tree.set_visible(dot, false)?;
        tree.set_focus_handler(source, move |event, _, commands| {
            let active = event.kind == FocusEventKind::Focus;
            if active {
                commands.set_theme_variant(pane, "document-pane", "document-pane-active");
                commands.set_theme_type(heading, "active-pane-heading");
            } else {
                commands.set_theme_type(pane, "document-pane");
                commands.set_theme_type(heading, "secondary-text");
            }
            commands.set_visible(dot, active);
        })
    })
}

pub(super) fn preview_pane(ui: &Ui) -> View {
    let header = pane_header().child(label("Live preview", TypeRole::LabelSm, "secondary-text"));
    let body = ui.slots.preview.mount(
        node()
            .semantics(NodeSemantics::new(SemanticRole::Document, "Live preview"))
            .style_patch(StylePatch {
                layout: fill(),
                overflow: Some(Overflow::Clip),
                ..StylePatch::default()
            }),
    );
    document_pane(header, body)
}

fn document_pane(header: View, body: View) -> View {
    node()
        .theme_type("document-pane")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..fill()
            },
            overflow: Some(Overflow::Clip),
            ..StylePatch::default()
        })
        .child(header)
        .child(body)
}

fn pane_header() -> View {
    bar("pane-header", 28.).style_patch(StylePatch {
        layout: LayoutPatch {
            column_gap: Some(px(6.)),
            ..Default::default()
        },
        border_radii: Some(CornerRadii::new(7., 7., 0., 0.)),
        ..Default::default()
    })
}
