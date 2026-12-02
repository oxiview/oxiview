//! Segmented control selection, navigation, and view construction.

use super::theme::ensure_theme;
use super::{
    Handle, activating, face, label, px, reactive_ui_error, ui_reactive_error, update_semantics,
};
use oxiview_core::{
    Action, CheckedState, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics,
    SemanticRole, TextStyle, UiError, UiTree, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{
    ContentAlignment, Display, Edges, GridPlacement, LayoutPatch, Position, StylePatch, TrackSize,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc};

mod thumb;

const SEGMENT: &str = "segment";
const SELECTED_SEGMENT: &str = "segment-selected";

/// A two-option choice with one tab stop and arrow-key traversal.
#[derive(Clone, Default)]
pub struct Segmented {
    group: Handle,
    thumb: thumb::Thumb,
    segments: [Segment; 2],
    selected: Rc<Cell<usize>>,
}

#[derive(Clone, Default)]
struct Segment {
    face: Handle,
    label: Handle,
}

impl Segmented {
    /// Returns the mounted identity for option zero or one.
    #[must_use]
    pub fn node(&self, index: usize) -> Option<NodeId> {
        self.segments.get(index)?.face.node()
    }

    /// Builds a choice whose application updates the selected option.
    ///
    /// # Errors
    /// Returns an error if the arrow-key bindings cannot be built.
    pub fn view(
        &self,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        callback: impl Fn(usize) + 'static,
    ) -> Result<View, UiError> {
        const INACTIVE: &str = "oxiview.segment.other";
        let choose = Rc::new(callback);
        let keymap = arrow_keymap(INACTIVE)?;
        let selected_index = self.selected.get().min(1);
        self.selected.set(selected_index);
        let setup_selected = self.selected.clone();
        let mut group = node()
            .theme_type("segments")
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    display: Some(Display::Grid),
                    position: Some(Position::Relative),
                    height: Some(px(32.)),
                    grid_template_rows: Some(vec![TrackSize::Points(28.)]),
                    align_content: Some(ContentAlignment::Center),
                    grid_template_columns: Some(vec![TrackSize::Fr(1.0); 2]),
                    border_width: Some(Edges::all(LinearMetrics::BORDER_WIDTH)),
                    padding: Some(Edges::all(px(2.))),
                    flex_shrink: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .semantics(NodeSemantics::new(SemanticRole::RadioGroup, name))
            .child(self.thumb.view(selected_index));
        for (index, (option, nodes)) in options.into_iter().zip(&self.segments).enumerate() {
            let press = choose.clone();
            let arrow = choose.clone();
            let other = 1usize.saturating_sub(index);

            let selected = index == selected_index;
            let face = face(
                SEGMENT,
                focus_policy(selected),
                LinearMetrics::COMPACT_ROW_MIN,
                LinearMetrics::SPACE_3,
                0.,
            );
            let face = face.style_patch(StylePatch {
                layout: LayoutPatch {
                    grid_column_start: Some(GridPlacement::Line(if index == 0 { 1 } else { 2 })),
                    grid_row_start: Some(GridPlacement::Line(1)),
                    ..Default::default()
                },
                z_index: Some(Some(1)),
                ..Default::default()
            });
            let face = if selected {
                face.theme_variant(SEGMENT, SELECTED_SEGMENT)
            } else {
                face
            };
            let segment = activating(face, option, move || press(index))
                .semantics(
                    NodeSemantics::new(SemanticRole::Radio, option)
                        .with_checked(CheckedState::from(selected))
                        .with_selected(selected),
                )
                .on_action(
                    Action::new(INACTIVE, "Select the other option"),
                    move |_, _, _| arrow(other),
                )
                .keymap(keymap.clone())
                .child(
                    nodes
                        .label
                        .mount(option_label(option, typography.clone(), selected)),
                );
            group = group.child(nodes.face.mount(segment));
        }
        Ok(ensure_theme(self.group.mount(group.on_setup(
            move |_, _| {
                setup_selected.set(selected_index);
                Ok(())
            },
        ))))
    }

    /// Builds a two-way reactive choice synchronized with `selected`.
    ///
    /// # Errors
    /// Returns an error if the option keymap cannot be built.
    pub fn bound_view(
        &self,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        selected: Signal<usize>,
    ) -> Result<View, UiError> {
        let initial = untrack(|| selected.get()).unwrap_or(0).min(1);
        self.selected.set(initial);
        let seg = self.clone();
        let view = self.view(name, options, typography, move |index| {
            let _ = selected.set_if_changed(index);
        })?;
        Ok(view.on_binding(move |id, sender| {
            effect(move || {
                let next = selected.get()?;
                let seg = seg.clone();
                sender
                    .update(id, move |tree| seg.set_selected(tree, next))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        }))
    }

    /// Binds availability of both options to a reactive signal within the mounted node's scope.
    #[must_use = "mount the returned view to install the control"]
    pub fn bind_enabled(&self, view: View, enabled: Signal<bool>) -> View {
        let seg = self.clone();
        view.on_binding(move |id, sender| {
            effect(move || {
                let is_enabled = enabled.get()?;
                let seg = seg.clone();
                sender
                    .update(id, move |tree| seg.set_enabled(tree, is_enabled))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Updates availability of both options.
    ///
    /// # Errors
    /// Returns a tree error if the mounted group cannot update its input state.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.group.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }

    /// Applies an option change and moves focus within the group if it owns focus.
    ///
    /// # Errors
    /// Returns a tree error if a mounted option, its semantics or focus cannot be updated.
    pub fn set_selected(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let old = self.selected.get();
        if old == index || index >= self.segments.len() {
            return Ok(());
        }
        let transfer = self
            .node(old)
            .is_some_and(|old_id| tree.focused_node() == Some(old_id));
        if let (Some(previous), Some(next)) = (self.node(old), self.node(index)) {
            self.thumb.move_to(tree, previous, next, index)?;
            for (option, segment) in self.segments.iter().enumerate() {
                segment.set_selected(tree, option == index)?;
            }
        }
        if transfer && let Some(id) = self.node(index) {
            tree.focus(id)?;
        }
        self.selected.set(index);
        Ok(())
    }
}

impl Segment {
    fn set_selected(&self, tree: &mut UiTree, selected: bool) -> Result<(), UiError> {
        let Some(id) = self.face.node() else {
            return Ok(());
        };
        if selected {
            tree.set_theme_variant(id, SEGMENT, SELECTED_SEGMENT)?;
        } else {
            tree.set_theme_type(id, SEGMENT)?;
        }
        if let Some(label) = self.label.node() {
            if selected {
                tree.set_theme_variant(label, "segment-label", "segment-label-selected")?;
            } else {
                tree.set_theme_type(label, "segment-label")?;
            }
        }
        tree.set_focus_policy(id, focus_policy(selected))?;
        update_semantics(tree, id, |sem| {
            sem.checked = Some(CheckedState::from(selected));
            sem.selected = Some(selected);
        })
    }
}

fn option_label(option: &str, typography: TextStyle, selected: bool) -> View {
    let label = label(option, typography, TypeRole::LabelLg, "segment-label");
    if selected {
        label.theme_variant("segment-label", "segment-label-selected")
    } else {
        label
    }
}

fn focus_policy(selected: bool) -> FocusPolicy {
    if selected {
        FocusPolicy::Tab
    } else {
        FocusPolicy::Programmatic
    }
}

fn arrow_keymap(action: &str) -> Result<Keymap, UiError> {
    Keymap::new([KeyCode::ArrowLeft, KeyCode::ArrowRight].map(|key| {
        KeyBinding::new(
            action,
            [KeyChord::logical(
                LogicalKey::Named(key),
                KeyModifiers::default(),
            )],
        )
    }))
    .map_err(|error| UiError::View(error.to_string()))
}
