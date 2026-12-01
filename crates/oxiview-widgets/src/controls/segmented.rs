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
    Edges, LayoutPatch, Length, Position, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc};

const SEGMENT: &str = "segment";
const SELECTED_SEGMENT: &str = "segment-selected";

/// A two-option choice with one tab stop and arrow-key traversal.
#[derive(Clone, Default)]
pub struct Segmented {
    group: Handle,
    segments: [Handle; 2],
    indicators: [Handle; 2],
    selected: Rc<Cell<usize>>,
}

impl Segmented {
    /// Returns the mounted identity for option zero or one.
    pub fn node(&self, index: usize) -> Option<NodeId> {
        self.segments.get(index)?.node()
    }

    /// Builds a choice whose application updates the selected option.
    pub fn view(
        &self,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        callback: impl Fn(usize) + 'static,
    ) -> Result<View, UiError> {
        const INACTIVE: &str = "oxiview.segment.other";
        let choose = Rc::new(callback);
        let keymap = Keymap::new([KeyCode::ArrowLeft, KeyCode::ArrowRight].map(|key| {
            KeyBinding::new(
                INACTIVE,
                [KeyChord::logical(
                    LogicalKey::Named(key),
                    KeyModifiers::default(),
                )],
            )
        }))
        .map_err(|error| UiError::View(error.to_string()))?;
        let selected_index = self.selected.get().min(1);
        self.selected.set(selected_index);
        let setup_selected = self.selected.clone();
        let mut group = node()
            .theme_type("segments")
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    border_width: Some(LinearMetrics::BORDER_WIDTH),
                    padding: Some(Edges::all(px(2.))),
                    column_gap: Some(px(2.)),
                    flex_shrink: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .semantics(NodeSemantics::new(SemanticRole::RadioGroup, name));
        for (index, ((option, seg_handle), ind_handle)) in options
            .into_iter()
            .zip(&self.segments)
            .zip(&self.indicators)
            .enumerate()
        {
            let press = choose.clone();
            let arrow = choose.clone();
            let other = 1usize.saturating_sub(index);

            let selected = index == selected_index;
            let face = face(
                SEGMENT,
                if selected {
                    FocusPolicy::Tab
                } else {
                    FocusPolicy::Programmatic
                },
                LinearMetrics::COMPACT_ROW_MIN,
                LinearMetrics::SPACE_3,
                0.,
            );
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
                .child(label(
                    option,
                    typography.clone(),
                    TypeRole::LabelLg,
                    "segment-label",
                ))
                .child(ind_handle.mount(indicator(selected)));
            group = group.child(seg_handle.mount(segment));
        }
        Ok(ensure_theme(self.group.mount(group.on_setup(
            move |_, _| {
                setup_selected.set(selected_index);
                Ok(())
            },
        ))))
    }

    /// Builds a two-way reactive choice synchronized with `selected`.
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
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.group.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }

    /// Applies an option change and moves focus within the group if it owns focus.
    pub fn set_selected(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let old = self.selected.get();
        if old == index || index >= self.segments.len() {
            return Ok(());
        }
        let transfer = self
            .node(old)
            .is_some_and(|old_id| tree.focused_node() == Some(old_id));
        for (option, (seg_handle, ind_handle)) in
            self.segments.iter().zip(&self.indicators).enumerate()
        {
            if let Some(id) = seg_handle.node() {
                let selected = option == index;
                if selected {
                    tree.set_theme_variant(id, SEGMENT, SELECTED_SEGMENT)?;
                } else {
                    tree.set_theme_type(id, SEGMENT)?;
                }
                if let Some(indicator) = ind_handle.node() {
                    tree.set_theme_type(indicator, indicator_type(selected))?;
                }
                tree.set_focus_policy(
                    id,
                    if selected {
                        FocusPolicy::Tab
                    } else {
                        FocusPolicy::Programmatic
                    },
                )?;
                update_semantics(tree, id, |sem| {
                    sem.checked = Some(CheckedState::from(selected));
                    sem.selected = Some(selected);
                })?;
            }
        }
        if transfer && let Some(id) = self.node(index) {
            tree.focus(id)?;
        }
        self.selected.set(index);
        Ok(())
    }
}

fn indicator_type(selected: bool) -> &'static str {
    if selected {
        "segment-indicator"
    } else {
        "segment-indicator-hidden"
    }
}

fn indicator(selected: bool) -> View {
    node()
        .theme_type(indicator_type(selected))
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(LinearMetrics::SELECTION_INDICATOR_WIDTH)),
                inset: Some(Edges {
                    left: px(LinearMetrics::SPACE_1),
                    top: px(LinearMetrics::SPACE_2),
                    bottom: px(LinearMetrics::SPACE_2),
                    right: Length::Auto,
                }),
                ..Default::default()
            },
            ..Default::default()
        })
}
