//! Shared activation, checked semantics, and signal binding for two-state controls.

use super::{Handle, activating, reactive_ui_error, ui_reactive_error, update_semantics};
use oxiview_core::{CheckedState, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View};
use oxiview_reactive::{Signal, effect, untrack};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(super) struct CheckedControl {
    face: Handle,
    current: Rc<Cell<CheckedState>>,
}

impl Default for CheckedControl {
    fn default() -> Self {
        Self {
            face: Handle::default(),
            current: Rc::new(Cell::new(CheckedState::Unchecked)),
        }
    }
}

impl CheckedControl {
    pub(super) fn node(&self) -> Option<NodeId> {
        self.face.node()
    }

    pub(super) fn mount(
        &self,
        view: View,
        role: SemanticRole,
        label: &str,
        checked: impl Into<CheckedState>,
        mut callback: impl FnMut(bool) + 'static,
    ) -> View {
        let checked = checked.into();
        let current = self.current.clone();
        let mounted = self.current.clone();
        self.face.mount(
            activating(view, label, move || {
                callback(!current.get().is_checked());
            })
            .semantics(NodeSemantics::new(role, label).with_checked(checked))
            .on_setup(move |_, _| {
                mounted.set(checked);
                Ok(())
            }),
        )
    }

    pub(super) fn set_checked(
        &self,
        tree: &mut UiTree,
        checked: impl Into<CheckedState>,
        paint: impl FnOnce(&mut UiTree, NodeId) -> Result<(), UiError>,
    ) -> Result<(), UiError> {
        let checked = checked.into();
        if self.current.get() != checked {
            if let Some(id) = self.node() {
                paint(tree, id)?;
                update_semantics(tree, id, |sem| {
                    sem.checked = Some(checked);
                })?;
            }
            self.current.set(checked);
        }
        Ok(())
    }

    pub(super) fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }
}

pub(super) fn flip_signal(checked: Signal<bool>) -> impl FnMut(bool) {
    move |_| {
        // Multiple activations can precede the next queued update of the retained face.
        if let Ok(current) = untrack(|| checked.get()) {
            let _ = checked.set_if_changed(!current);
        }
    }
}

pub(super) fn bind_checked(
    checked: Signal<bool>,
    build: impl FnOnce(bool) -> View,
    apply: impl Fn(&mut UiTree, bool) -> Result<(), UiError> + Clone + 'static,
) -> View {
    let initial = untrack(|| checked.get()).unwrap_or(false);
    build(initial).on_binding(move |id, sender| {
        effect(move || {
            let next = checked.get()?;
            let apply = apply.clone();
            sender
                .update(id, move |tree| apply(tree, next))
                .map_err(reactive_ui_error)
        })
        .map(|_| ())
        .map_err(ui_reactive_error)
    })
}
