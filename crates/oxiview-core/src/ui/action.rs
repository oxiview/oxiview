//! Named action dispatch and handler registration on the owning window thread.

use super::{NodeId, NodeSemantics, UiCommands, UiError, UiTree, View};
use oxiview_reactive::ReactiveError;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// An enumerable user command associated with a retained node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// Stable application-qualified name used by Keymaps and saved settings.
    pub id: String,
    /// Human-readable description for shortcut settings, menus and accessibility.
    pub description: String,
}

impl Action {
    /// Creates metadata for a node's Action registration.
    pub fn new(id: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            description: description.into(),
        }
    }
}

/// How a node's Action was invoked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionSource {
    /// Primary press and release inside the same control.
    Pointer,
    /// Keymap or ordinary keyboard control activation.
    Keyboard,
    /// Explicit application invocation.
    Programmatic,
}

/// One Action delivery to its registered node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEvent {
    /// Node that owns the selected handler.
    pub target: NodeId,
    /// Stable identifier of the invoked Action.
    pub action: String,
    /// Invocation origin.
    pub source: ActionSource,
    /// Capture time of the completing input, if any.
    pub timestamp: Option<Duration>,
}

pub(super) type ActionHandler = dyn FnMut(&ActionEvent, &UiTree, &mut UiCommands);

pub(super) struct RegisteredAction {
    pub(super) action: Action,
    handler: Rc<RefCell<Box<ActionHandler>>>,
}

impl View {
    /// Registers a named, node-owned Action and its handler.
    pub fn on_action(
        mut self,
        action: Action,
        handler: impl FnMut(&ActionEvent, &UiTree, &mut UiCommands) + 'static,
    ) -> Self {
        self.setup.push(Box::new(move |tree, id, _| {
            tree.register_action(id, action, handler)
        }));
        self
    }

    /// Marks which registered Action a click, Space or Enter activates.
    pub fn activate_with(mut self, action: impl Into<String>) -> Self {
        let action = action.into();
        self.setup.push(Box::new(move |tree, id, _| {
            tree.set_activation_action(id, Some(action))
        }));
        self
    }
}

impl UiTree {
    /// Installs or replaces the node's handler for this Action identifier.
    pub fn register_action(
        &mut self,
        id: NodeId,
        action: Action,
        handler: impl FnMut(&ActionEvent, &UiTree, &mut UiCommands) + 'static,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if action.id.trim().is_empty() {
            return Err(UiError::InvalidAction);
        }
        let registration = RegisteredAction {
            action,
            handler: Rc::new(RefCell::new(Box::new(handler))),
        };
        let enables_activation = self
            .interaction
            .node_interactions
            .get(id.slot)
            .and_then(|interaction| interaction.activation.as_deref())
            == Some(registration.action.id.as_str());
        let replaced = {
            let interaction = self.interaction_mut(id)?;
            if let Some(old) = interaction
                .actions
                .iter_mut()
                .find(|old| old.action.id == registration.action.id)
            {
                *old = registration;
                true
            } else {
                interaction.actions.push(registration);
                false
            }
        };
        if replaced {
            self.cancel_activation_for(id)?;
        } else if enables_activation && !self.spatial.layout_dirty {
            self.publish_pointer_cursor();
        }
        self.sync_action_semantics(id)
    }

    /// Returns the node's Action descriptions in registration order.
    pub fn actions(&self, id: NodeId) -> Result<Vec<Action>, UiError> {
        self.node(id)?;
        Ok(self
            .interaction
            .node_interactions
            .get(id.slot)
            .map(|interaction| {
                interaction
                    .actions
                    .iter()
                    .map(|registration| registration.action.clone())
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Assigns the Action used for normal control activation.
    pub fn set_activation_action(
        &mut self,
        id: NodeId,
        action: Option<String>,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if action.as_ref().is_some_and(|name| name.trim().is_empty()) {
            return Err(UiError::InvalidAction);
        }
        let previous = self
            .interaction
            .node_interactions
            .get(id.slot)
            .and_then(|interaction| interaction.activation.clone());
        if previous == action {
            return Ok(());
        }
        let had_assignment = previous.is_some();
        let has_assignment = action.is_some();
        self.interaction_mut(id)?.activation = action;
        self.interaction.activation_nodes += usize::from(has_assignment);
        self.interaction.activation_nodes -= usize::from(had_assignment);
        self.cancel_activation_for(id)?;
        if !self.spatial.layout_dirty {
            self.publish_pointer_cursor();
        }
        Ok(())
    }

    /// Invokes the Action on this exact live target and applies its queued work.
    /// Returns false if the target cannot currently perform the named Action.
    pub fn invoke_action(&mut self, target: NodeId, action: &str) -> Result<bool, UiError> {
        self.direct_interaction(|tree| {
            tree.perform_action(target, action, ActionSource::Programmatic, None)
        })
    }

    pub(super) fn sync_action_semantics(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        let actions: Vec<String> = self
            .interaction
            .node_interactions
            .get(id.slot)
            .map(|interaction| {
                interaction
                    .actions
                    .iter()
                    .map(|registration| registration.action.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if !actions.is_empty() {
            self.arena
                .semantics
                .get_or_insert_with(id.slot, NodeSemantics::default)?
                .actions = actions;
        }
        Ok(())
    }

    pub(super) fn activation_action(&self, id: NodeId) -> Result<Option<&str>, UiError> {
        self.node(id)?;
        let Some(interaction) = self.interaction.node_interactions.get(id.slot) else {
            return Ok(None);
        };
        let Some(action) = interaction.activation.as_deref() else {
            return Ok(None);
        };
        Ok(interaction
            .actions
            .iter()
            .any(|registered| registered.action.id == action)
            .then_some(action))
    }

    pub(super) fn perform_focused_action(
        &mut self,
        action: &str,
        timestamp: Duration,
    ) -> Result<(), UiError> {
        let top_modal = self.top_active_modal()?;
        let start = self.focused_node().or(top_modal).unwrap_or(self.arena.root);
        if top_modal.is_some() && !self.interaction_available(start)? {
            return Ok(());
        }
        let mut current = Some(start);
        while let Some(target) = current {
            let parent = self.node(target)?.parent;
            let callback = self
                .interaction
                .node_interactions
                .get(target.slot)
                .and_then(|interaction| {
                    interaction
                        .actions
                        .iter()
                        .find(|registration| registration.action.id == action)
                })
                .map(|registration| Rc::clone(&registration.handler));
            if let Some(callback) = callback {
                self.invoke_action_callback(
                    target,
                    callback,
                    action,
                    ActionSource::Keyboard,
                    Some(timestamp),
                )?;
                break;
            }
            if Some(target) == top_modal {
                break;
            }
            current = match parent {
                Some(p) if top_modal.is_some() && self.is_inert_by_modal(p, None)? => {
                    top_modal.filter(|&m| self.interaction_available(m).unwrap_or(false))
                }
                other => other,
            };
        }
        Ok(())
    }

    pub(super) fn perform_action(
        &mut self,
        target: NodeId,
        action: &str,
        source: ActionSource,
        timestamp: Option<Duration>,
    ) -> Result<bool, UiError> {
        self.node(target)?;
        let Some(callback) = self
            .interaction
            .node_interactions
            .get(target.slot)
            .and_then(|interaction| {
                interaction
                    .actions
                    .iter()
                    .find(|registration| registration.action.id == action)
            })
            .map(|registration| Rc::clone(&registration.handler))
        else {
            return Ok(false);
        };
        self.invoke_action_callback(target, callback, action, source, timestamp)
    }

    fn invoke_action_callback(
        &mut self,
        target: NodeId,
        callback: Rc<RefCell<Box<ActionHandler>>>,
        action: &str,
        source: ActionSource,
        timestamp: Option<Duration>,
    ) -> Result<bool, UiError> {
        if !self.interaction_available(target)? {
            return Ok(false);
        }
        let mut callback = callback
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let owner = self.lifetime_owner(target)?;
        let event = ActionEvent {
            target,
            action: action.to_owned(),
            source,
            timestamp,
        };
        let mut commands = UiCommands::new(self);
        {
            let _active = self.commands.mailbox.activate(&commands)?;
            let _span = tracing::trace_span!(
                "ui.action_handler",
                target_slot = target.slot,
                target_generation = target.generation,
                action,
                source = source as u8
            )
            .entered();
            match owner.run(|| {
                callback(&event, self, &mut commands);
                Ok(())
            }) {
                Ok(()) => {}
                Err(ReactiveError::Disposed) => return Ok(false),
                Err(error) => return Err(super::reactive_error(error)),
            }
        }
        self.enqueue(commands)?;
        Ok(true)
    }
}
