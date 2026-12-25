//! Retained input state and deferred interaction work for the UI tree.

mod group;

use super::{
    Keymap, Node, NodeId, UiError, UiTree, View,
    action::RegisteredAction,
    focus::{FocusHandler, FocusOrder, FocusPath, FocusScope},
    keyboard::{HeldKey, KeyboardState},
};
use oxiview_reactive::{ReactiveError, Signal, batch, effect, signal};
use oxiview_style::{Display, InteractionState};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Default)]
pub(super) struct NodeInteraction {
    interaction_group: bool,
    pub(super) focus_handler: Option<Rc<RefCell<Box<FocusHandler>>>>,
    pub(super) return_target: Option<NodeId>,
    pub(super) actions: Vec<RegisteredAction>,
    pub(super) activation: Option<String>,
    pub(super) keymap: Option<Keymap>,
}

impl Node {
    pub(super) fn blocks_interaction(&self) -> bool {
        self.hidden || self.style.layout.display == Display::None || self.disabled
    }
}

impl UiTree {
    pub(super) fn interaction_mut(&mut self, id: NodeId) -> Result<&mut NodeInteraction, UiError> {
        self.node(id)?;
        self.interaction
            .node_interactions
            .get_or_insert_with(id.slot, NodeInteraction::default)
    }
}

pub(super) struct Interaction {
    pub(super) focused: Option<NodeId>,
    pub(super) focused_signal: Cell<Option<Signal<Option<NodeId>>>>,
    pub(super) focus_order: FocusOrder,
    pub(super) focus_path: FocusPath,
    groups: group::HoveredGroups,
    hover_changes: Vec<NodeId>,
    pub(super) keyboard_visible: bool,
    pub(super) armed: Option<ArmedActivation>,
    pub(super) keyboard: KeyboardState,
    active: bool,
    pub(super) visible: bool,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            focused: None,
            focused_signal: Cell::default(),
            focus_order: FocusOrder::default(),
            focus_path: FocusPath::default(),
            groups: group::HoveredGroups::default(),
            hover_changes: Vec::new(),
            keyboard_visible: true,
            armed: None,
            keyboard: KeyboardState::default(),
            active: true,
            visible: true,
        }
    }
}

pub(super) struct ArmedActivation {
    pub(super) target: NodeId,
    pub(super) action: String,
    pub(super) input: ArmedInput,
}

pub(super) enum ArmedInput {
    Pointer { inside: bool },
    Keyboard(HeldKey),
}

impl View {
    /// Sets the disabled state inherited by this node's subtree.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.change_disabled(id, disabled)
        }));
        self
    }

    /// Binds disabled state to the Signals read by this computation.
    pub fn bind_disabled(
        mut self,
        mut compute: impl FnMut() -> Result<bool, ReactiveError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(move |id, sender| {
            effect(move || {
                sender
                    .set_disabled(id, compute()?)
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map_err(super::reactive_error)?;
            Ok(())
        }));
        self
    }
}

impl UiTree {
    /// Returns the effective states used by visual bindings and themes.
    /// Focused indicates keyboard-visible focus in an active, visible window.
    pub fn interaction_state(&self, id: NodeId) -> Result<InteractionState, UiError> {
        Ok(InteractionState {
            hovered: self.interaction.pointer.hover.contains(&id),
            pressed: self.interaction.state.armed.as_ref().is_some_and(|press| {
                press.target == id && !matches!(press.input, ArmedInput::Pointer { inside: false })
            }),
            focused: self.interaction.state.focused == Some(id)
                && self.interaction.state.keyboard_visible
                && self.accepts_input(),
            disabled: self.effectively_disabled(id)?,
            focus_within: self.focus_within(id)?,
            group_hovered: self.group_hovered(id)?,
            ..self.semantic_interaction_state(id)
        })
    }

    /// Returns a reactive snapshot that is disposed together with this node.
    pub fn interaction_signal(&self, id: NodeId) -> Result<Signal<InteractionState>, UiError> {
        self.node(id)?;
        if let Some(existing) = self
            .interaction
            .interaction_signals
            .borrow()
            .get(id.slot)
            .copied()
        {
            return Ok(existing);
        }
        let initial = self.interaction_state(id)?;
        let created = self
            .lifetime_owner(id)?
            .run(|| signal(initial))
            .map_err(super::reactive_error)?;
        self.interaction
            .interaction_signals
            .borrow_mut()
            .insert(id.slot, created);
        Ok(created)
    }

    /// Sets whether this node and its descendants accept focus and Actions.
    pub fn set_disabled(&mut self, id: NodeId, disabled: bool) -> Result<(), UiError> {
        self.direct_interaction(|tree| tree.change_disabled(id, disabled))
    }

    pub(super) fn effectively_disabled(&self, id: NodeId) -> Result<bool, UiError> {
        if self.interaction.disabled_nodes == 0 {
            self.node(id)?;
            return Ok(false);
        }
        for node in self.ancestors(id) {
            if node?.disabled {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn interaction_available(&self, id: NodeId) -> Result<bool, UiError> {
        self.interaction_available_with_departing(id, None)
    }

    pub(super) fn interaction_available_with_departing(
        &self,
        id: NodeId,
        departing: Option<FocusScope<'_>>,
    ) -> Result<bool, UiError> {
        for node in self.ancestors(id) {
            if node?.blocks_interaction() {
                return Ok(false);
            }
        }
        Ok(!self.is_inert_by_modal(id, departing)?)
    }

    pub(super) fn change_disabled(&mut self, id: NodeId, disabled: bool) -> Result<(), UiError> {
        if self.node(id)?.disabled == disabled {
            return Ok(());
        }
        let scope = FocusScope::Subtree(id);
        let recovery = if disabled {
            self.plan_focus_loss(scope)?
        } else {
            None
        };
        self.node_mut(id)?.disabled = disabled;
        self.invalidate_focus_order();
        if disabled {
            self.interaction.disabled_nodes += 1;
            self.apply_focus_loss(scope, recovery)?;
        } else {
            self.interaction.disabled_nodes -= 1;
        }
        self.publish_subtree_interaction(id)
    }

    pub(super) fn publish_subtree_interaction(&mut self, subtree: NodeId) -> Result<(), UiError> {
        self.publish_node_states(self.postorder(subtree)?)
    }

    // Pointer reconciliation supplies the difference between the old and new
    // hover paths. Expand group changes before sampling any node's signal.
    pub(super) fn publish_interaction(
        &mut self,
        changed: impl IntoIterator<Item = NodeId>,
    ) -> Result<(), UiError> {
        let mut nodes = std::mem::take(&mut self.interaction.state.hover_changes);
        nodes.clear();
        for id in changed {
            nodes.push(id);
            self.collect_group_hover_change(id, &mut nodes)?;
        }
        let result = self.publish_node_states(nodes.iter().copied());
        self.interaction.state.hover_changes = nodes;
        result
    }

    pub(super) fn publish_node_states(
        &mut self,
        changed: impl IntoIterator<Item = NodeId>,
    ) -> Result<(), UiError> {
        let mut updates = Vec::new();
        for id in changed {
            self.node(id)?;
            let signal = self
                .interaction
                .interaction_signals
                .borrow()
                .get(id.slot)
                .copied();
            if self.visual.node_styles.contains(id.slot) {
                self.mark_interaction_style(id)?;
            }
            if let Some(signal) = signal {
                updates.push((signal, self.interaction_state(id)?));
            }
        }
        let focused = self.interaction.state.focused_signal.get();
        if updates.is_empty() && focused.is_none() {
            return Ok(());
        }
        batch(|| {
            if let Some(signal) = focused {
                signal.set_if_changed(self.interaction.state.focused)?;
            }
            for (signal, state) in updates {
                signal.set_if_changed(state)?;
            }
            Ok(())
        })
        .map_err(super::reactive_error)
    }

    pub(super) fn accepts_input(&self) -> bool {
        self.interaction.state.active && self.interaction.state.visible
    }

    pub(super) fn update_window_input(
        &mut self,
        active: Option<bool>,
        visible: Option<bool>,
    ) -> Result<(), UiError> {
        let was_active = self.accepts_input();
        let active = active.unwrap_or(self.interaction.state.active);
        let visible = visible.unwrap_or(self.interaction.state.visible);
        let accepts_input = active && visible;
        if was_active != accepts_input && !self.interaction.editors.is_empty() {
            let focused = self.focused_node();
            if accepts_input {
                self.editor_focus_transition(None, focused)?;
            } else {
                self.editor_focus_transition(focused, None)?;
            }
        }
        let visibility_changed = visible != self.interaction.state.visible;
        self.interaction.state.active = active;
        self.interaction.state.visible = visible;
        if visibility_changed {
            self.refresh_repeating_rotations()?;
            self.refresh_animation_drivers()?;
        }
        if was_active == accepts_input {
            return Ok(());
        }
        let mut canceled = None;
        if !accepts_input {
            canceled = self
                .interaction
                .state
                .armed
                .take()
                .map(|press| press.target);
            self.interaction.state.keyboard.clear_sequence();
        }
        self.publish_node_states(self.interaction.state.focused.into_iter().chain(canceled))
    }

    pub(super) fn set_armed(&mut self, armed: Option<ArmedActivation>) -> Result<(), UiError> {
        let next_target = armed.as_ref().map(|press| press.target);
        let old = std::mem::replace(&mut self.interaction.state.armed, armed);
        self.publish_node_states(old.map(|press| press.target).into_iter().chain(next_target))
    }

    pub(super) fn cancel_activation_for(&mut self, id: NodeId) -> Result<(), UiError> {
        if self
            .interaction
            .state
            .armed
            .as_ref()
            .is_some_and(|press| press.target == id)
        {
            self.set_armed(None)?;
        }
        Ok(())
    }

    pub(super) fn take_arm(
        &mut self,
        matches: impl FnOnce(&ArmedInput) -> bool,
    ) -> Result<Option<ArmedActivation>, UiError> {
        if self
            .interaction
            .state
            .armed
            .as_ref()
            .is_some_and(|press| matches(&press.input))
        {
            let armed = self.interaction.state.armed.take();
            self.publish_node_states(armed.iter().map(|press| press.target))?;
            Ok(armed)
        } else {
            Ok(None)
        }
    }

    pub(super) fn pointer_press_inside(&mut self, path: &[NodeId]) -> Result<(), UiError> {
        if let Some(press) = &mut self.interaction.state.armed
            && let ArmedInput::Pointer { inside } = &mut press.input
            && *inside != path.contains(&press.target)
        {
            *inside = !*inside;
            let target = press.target;
            self.publish_node_states([target])?;
        }
        Ok(())
    }
}

/// Pointer, focus, editors, and per-node interaction columns.
pub(super) struct InteractionSystem {
    pub(super) pointer: super::pointer::PointerState,
    pub(super) handlers: super::sparse::SparseColumn<
        std::rc::Rc<std::cell::RefCell<Box<super::pointer::NodeHandler>>>,
    >,
    pub(super) node_interactions: super::sparse::SparseColumn<NodeInteraction>,
    pub(super) interaction_signals: std::cell::RefCell<
        super::sparse::SparseColumn<oxiview_reactive::Signal<oxiview_style::InteractionState>>,
    >,
    pub(super) editors: super::sparse::SparseColumn<super::editable::EditorNode>,
    pub(super) state: Interaction,
    pub(super) disabled_nodes: usize,
    pub(super) activation_nodes: usize,
}
