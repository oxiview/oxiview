//! Separates the single input-session target from the field's resizable visual shell.

use super::{MIN_WIDTH, TextField, px, typography};
use oxiview_base::Color;
use oxiview_core::{
    Action, NodeId, NodeSemantics, PointerEventKind, SemanticRole, TextStyle, UiError, UiTree,
    View, editable_text, node,
};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Alignment, Edges, FlexDirection, FocusRing, LayoutPatch, Overflow, Position, StateVariant,
    Style, StylePatch,
    linear::{LinearMetrics, TypeRole},
};

const FIELD: &str = "text-field";

/// Identifies the shell-sized ring independently of slot count and order.
struct Outline(NodeId);

impl TextField {
    pub(super) fn field(&self, name: &str, style: TextStyle) -> View {
        let control = self.editable.clone();
        node()
            .theme_type(FIELD)
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    position: Some(Position::Relative),
                    min_height: self.area_height.map(px),
                    min_width: Some(px(MIN_WIDTH)),
                    max_height: Some(oxiview_style::Length::Percent(1.)),
                    flex_shrink: Some(0.),
                    border_width: Some(Edges::all(1.)),
                    padding: Some(Edges {
                        left: px(12.),
                        right: px(12.),
                        ..Edges::all(px(if self.area_height.is_some() { 10. } else { 0. }))
                    }),
                    flex_direction: Some(if self.area_height.is_some() {
                        FlexDirection::Column
                    } else {
                        FlexDirection::Row
                    }),
                    align_items: Some(if self.area_height.is_some() {
                        Alignment::Stretch
                    } else {
                        Alignment::Center
                    }),
                    column_gap: Some(px(6.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(outline())
            .children(self.leading.iter().map(|make| make()))
            .child(self.editor_view(name, style))
            .children(self.trailing.iter().map(|make| make()))
            .on_pointer(move |event, tree, commands| {
                if event.kind == PointerEventKind::Down
                    && event.button == Some(PointerButton::Primary)
                    && let Some(editor) = control.node()
                    && tree.focused_node() != Some(editor)
                    && tree
                        .interaction_state(editor)
                        .is_ok_and(|state| !state.disabled)
                {
                    commands.focus(editor);
                }
            })
            // The host composites the editor, slots and message exactly once.
            .style_variant(
                StateVariant::Disabled,
                StylePatch {
                    opacity: Some(1.),
                    ..Default::default()
                },
            )
    }

    fn editor_view(&self, name: &str, style: TextStyle) -> View {
        let editable = self.editable.clone();
        let register_reveal = editable.is_secure();
        let view = editable_text(editable.clone(), typography(style, TypeRole::BodyMd))
            .editor_placeholder(self.placeholder.clone())
            .semantics(
                NodeSemantics::new(SemanticRole::TextBox, name)
                    .with_read_only(editable.is_read_only()),
            )
            .theme_variant(FIELD, "text-field-editor")
            // Keep the app's text and editor decorations, with all box paint on the shell.
            .style(Style::default())
            .style_patch(StylePatch {
                overflow: Some(Overflow::Clip),
                focus_ring: Some(FocusRing {
                    color: Color::from_rgba8(0, 0, 0, 0),
                    width: 0.,
                }),
                layout: LayoutPatch {
                    min_width: Some(px(0.)),
                    flex_grow: Some(1.),
                    flex_basis: Some(px(0.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_setup(|tree, editor| {
                // A focus loss can be delivered while a conditional branch is being
                // removed. Its outline update must end with the editor's lifetime.
                let sender = tree.scoped_command_sender(editor)?;
                tree.set_focus_handler(editor, move |_, _, _| {
                    let _ = sender.update(editor, move |tree| sync_focus(tree, editor));
                })
            });
        if !register_reveal {
            return view;
        }
        view.on_setup(move |tree, id| {
            let control = editable;
            tree.register_action(
                id,
                Action::new(
                    TextField::TOGGLE_REVEAL_ACTION,
                    "Toggle password visibility",
                ),
                move |_, _, commands| {
                    let next_secure = !control.is_secure();
                    commands.update(id, move |tree| {
                        tree.set_editor_secure(id, next_secure).map(|_| ())
                    });
                },
            )
        })
    }
}

fn outline() -> View {
    // Absolute insets begin at the padding edge. Cross the shell's border as well as
    // the desired gap and ring width to keep the complete focus stroke outside.
    let inset =
        LinearMetrics::BORDER_WIDTH + LinearMetrics::FOCUS_OUTSET + LinearMetrics::FOCUS_WIDTH;
    node()
        .theme_type("text-field-outline")
        .style_patch(StylePatch {
            hit_test: Some(false),
            z_index: Some(Some(1)),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges::all(px(-inset))),
                border_width: Some(Edges::all(LinearMetrics::FOCUS_WIDTH)),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_setup(|tree, ring| {
            tree.set_attachment(parent(tree, ring)?, Outline(ring))?;
            tree.set_visible(ring, false)
        })
}

pub(super) fn parent(tree: &UiTree, editor: NodeId) -> Result<NodeId, UiError> {
    tree.parent(editor)?
        .ok_or_else(|| UiError::View("missing text field shell".into()))
}

pub(in crate::controls) fn sync_focus(tree: &mut UiTree, editor: NodeId) -> Result<(), UiError> {
    let shell = parent(tree, editor)?;
    let focused = tree.focused_node() == Some(editor);
    let invalid = tree.semantics(editor)?.is_some_and(|sem| sem.invalid);
    if invalid {
        tree.set_theme_variant(shell, FIELD, "text-field-error")?;
    } else if focused {
        tree.set_theme_variant(shell, FIELD, "text-field-focused")?;
    } else {
        tree.set_theme_type(shell, FIELD)?;
    }
    if let Some(&Outline(outline)) = tree.attachment(shell)? {
        let role = if invalid {
            "text-field-error-outline"
        } else {
            "text-field-outline"
        };
        tree.set_theme_type(outline, role)?;
        tree.set_visible(outline, focused)?;
    }
    Ok(())
}
