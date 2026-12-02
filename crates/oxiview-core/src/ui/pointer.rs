//! Pointer event routing, hit testing, capture, and hover transitions.

mod dispatch;
mod text_selection;

use super::commands::{UiCommands, Work};
use super::{
    NodeId, UiError, UiTree,
    focus::FocusScope,
    interaction::{ArmedActivation, ArmedInput},
};
use oxiview_base::Point;
use oxiview_platform::PointerButton;
use oxiview_reactive::ReactiveError;
use oxiview_style::Display;
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Upper bound on pointer deliveries, including bubbling and hover boundaries.
pub(super) const EVENT_BUDGET: usize = 16384;

pub(super) type Handler<'a> =
    dyn FnMut(&UiPointerEvent, &UiTree, &mut super::commands::UiCommands) + 'a;
pub(super) type NodeHandler = dyn FnMut(&UiPointerEvent, &UiTree, &mut super::commands::UiCommands);

/// Framework pointer event kind. Enter and leave are direct notifications.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerEventKind {
    /// Pointer position changed or was freshly established.
    Move,
    /// A mouse button was pressed.
    Down,
    /// A mouse button was released.
    Up,
    /// A node joined the effective hover path.
    Enter,
    /// A node left the effective hover path.
    Leave,
    /// The current captured interaction was interrupted.
    Cancel,
}

/// One delivery on a frozen target/ancestor route, in logical coordinates.
#[derive(Clone, Copy, Debug)]
pub struct UiPointerEvent {
    /// Event kind.
    pub kind: PointerEventKind,
    /// Original target, unchanged during bubbling.
    pub target: NodeId,
    /// Node currently receiving this delivery.
    pub current_target: NodeId,
    /// Position in logical window coordinates.
    pub position: Point,
    /// Position relative to the current target's border-box origin, before composition.
    pub local_position: Point,
    /// Pressed-button mask: primary 1, secondary 2, middle 4, other buttons 8.
    pub buttons: u8,
    /// The button that changed, for down/up events.
    pub button: Option<PointerButton>,
    /// Original platform input timestamp.
    pub timestamp: Duration,
}

#[derive(Clone, Copy)]
pub(super) struct PointerDelivery {
    pub(super) kind: PointerEventKind,
    pub(super) target: NodeId,
    pub(super) button: Option<PointerButton>,
}

#[derive(Default)]
pub(super) struct PointerState {
    text_gesture: text_selection::TextGesture,
    pub(super) capture: Option<NodeId>,
    pub(super) hover: Vec<NodeId>,
    pub(super) position: Point,
    pub(super) pressed: Vec<PointerButton>,
    pub(super) timestamp: Duration,
    pub(super) inside: bool,
    pub(super) active: bool,
}

impl PointerState {
    fn buttons(&self) -> u8 {
        self.pressed.iter().fold(0, |mask, button| {
            mask | match button {
                PointerButton::Primary => 1,
                PointerButton::Secondary => 2,
                PointerButton::Middle => 4,
                _ => 8,
            }
        })
    }
}

impl UiTree {
    /// Installs a node-owned callback; event delivery still follows the fixed route.
    pub fn set_pointer_handler(
        &mut self,
        id: NodeId,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands) + 'static,
    ) -> Result<(), UiError> {
        self.node(id)?;
        self.interaction
            .handlers
            .insert(id.slot, Rc::new(RefCell::new(Box::new(handler))));
        Ok(())
    }

    /// Removes a handler without changing geometric hit participation.
    pub fn clear_pointer_handler(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        self.interaction.handlers.remove(id.slot);
        Ok(())
    }

    pub(super) fn set_pointer(&mut self, position: Point, timestamp: Duration) {
        self.interaction.pointer.position = position;
        self.interaction.pointer.timestamp = timestamp;
        self.interaction.pointer.inside = position.x() >= 0.0
            && position.y() >= 0.0
            && position.x() < self.spatial.viewport.width()
            && position.y() < self.spatial.viewport.height();
        self.interaction.pointer.active = self.accepts_input();
    }

    pub(super) fn geometric_path(&self) -> Result<Vec<NodeId>, UiError> {
        if self.interaction.pointer.inside
            && self.interaction.pointer.active
            && let Some(target) = self.hit_test(self.interaction.pointer.position)?
        {
            return self.surface_path(target);
        }
        Ok(Vec::new())
    }

    pub(super) fn effective_path(&self) -> Result<Vec<NodeId>, UiError> {
        self.interaction
            .pointer
            .capture
            .map_or_else(|| self.geometric_path(), |holder| self.surface_path(holder))
    }

    pub(super) fn positional(
        &mut self,
        kind: PointerEventKind,
        button: Option<PointerButton>,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<Option<ArmedActivation>, UiError> {
        self.layout_for_input(self.spatial.viewport, handler, work)?;
        let path = self.effective_path()?;
        let target = path.last().copied();
        let mut route = path.clone();
        route.reverse();
        self.check_budget(work, self.hover_cost(&path) + route.len())?;
        self.reconcile(path, handler, work)?;
        let activation = if self.route_text_selection(kind, button, &route, handler, work)? {
            None
        } else {
            self.update_pointer_activation(kind, button, &route)?
        };
        if let Some(target) = target {
            self.emit(
                PointerDelivery {
                    kind,
                    target,
                    button,
                },
                &route,
                handler,
                work,
            )?;
        }
        Ok(activation)
    }

    pub(super) fn update_pointer_activation(
        &mut self,
        kind: PointerEventKind,
        button: Option<PointerButton>,
        route: &[NodeId],
    ) -> Result<Option<ArmedActivation>, UiError> {
        if !self.accepts_input() {
            return Ok(None);
        }
        let primary = button == Some(PointerButton::Primary);
        let pointer_armed = self
            .interaction
            .state
            .armed
            .as_ref()
            .is_some_and(|press| matches!(press.input, ArmedInput::Pointer { .. }));
        let geometric;
        let inside_path = if self.interaction.pointer.capture.is_some() && pointer_armed {
            geometric = self.geometric_path()?;
            geometric.as_slice()
        } else {
            route
        };
        if kind == PointerEventKind::Down && primary {
            let mut focus = None;
            let mut armed = None;
            for &candidate in route {
                if focus.is_none() && self.focus_eligible(candidate)? {
                    focus = Some(candidate);
                }
                if armed.is_none()
                    && let Some(action) = self.activation_action(candidate)?
                    && self.interaction_available(candidate)?
                {
                    let inside = if self.interaction.pointer.capture.is_some() && !pointer_armed {
                        self.geometric_path()?.contains(&candidate)
                    } else {
                        inside_path.contains(&candidate)
                    };
                    armed = Some(ArmedActivation {
                        target: candidate,
                        action: action.to_owned(),
                        input: ArmedInput::Pointer { inside },
                    });
                }
                if focus.is_some() && armed.is_some() {
                    break;
                }
            }
            let retained = self
                .focused_node()
                .filter(|id| !self.is_text_selectable(*id));
            self.transition_focus(focus.or(retained), Some(false))?;
            self.set_armed(armed)?;
        } else if kind == PointerEventKind::Up && primary {
            let press = self.take_arm(|source| matches!(source, ArmedInput::Pointer { .. }))?;
            return Ok(press.filter(|press| {
                inside_path.contains(&press.target) && route.contains(&press.target)
            }));
        } else if pointer_armed {
            self.pointer_press_inside(inside_path)?;
        }
        Ok(None)
    }

    pub(super) fn hover_cost(&self, next: &[NodeId]) -> usize {
        self.interaction
            .pointer
            .hover
            .iter()
            .filter(|id| !next.contains(id))
            .count()
            + next
                .iter()
                .filter(|id| !self.interaction.pointer.hover.contains(id))
                .count()
    }

    pub(super) fn check_budget(&self, work: &Work, count: usize) -> Result<(), UiError> {
        if count > EVENT_BUDGET.saturating_sub(work.result.events) {
            return Err(UiError::BudgetExceeded);
        }
        Ok(())
    }

    pub(super) fn check_hover_budget(&self, next: &[NodeId], work: &Work) -> Result<(), UiError> {
        self.check_budget(work, self.hover_cost(next))
    }

    pub(super) fn reconcile(
        &mut self,
        next: Vec<NodeId>,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        let _span = tracing::trace_span!("ui.reconcile", hover_depth = next.len()).entered();
        self.check_hover_budget(&next, work)?;
        let old = std::mem::replace(&mut self.interaction.pointer.hover, next.clone());
        let mut commands = UiCommands::new(self);
        if old != next {
            let _active = self.commands.mailbox.activate(&commands)?;
            self.publish_interaction(
                old.iter()
                    .filter(|id| !next.contains(id))
                    .chain(next.iter().filter(|id| !old.contains(id)))
                    .copied(),
            )?;
        }
        for id in old.iter().rev().filter(|id| !next.contains(id)) {
            self.deliver(
                PointerDelivery {
                    kind: PointerEventKind::Leave,
                    target: *id,
                    button: None,
                },
                *id,
                &mut commands,
                handler,
                work,
            )?;
        }
        for id in next.iter().filter(|id| !old.contains(id)) {
            self.deliver(
                PointerDelivery {
                    kind: PointerEventKind::Enter,
                    target: *id,
                    button: None,
                },
                *id,
                &mut commands,
                handler,
                work,
            )?;
        }
        self.enqueue(commands)
    }

    pub(super) fn emit(
        &mut self,
        delivery: PointerDelivery,
        route: &[NodeId],
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.check_budget(work, route.len())?;
        let mut commands = UiCommands::new(self);
        for current in route {
            self.deliver(delivery, *current, &mut commands, handler, work)?;
            if commands.stop {
                break;
            }
        }
        self.enqueue(commands)
    }

    fn deliver(
        &mut self,
        PointerDelivery {
            kind,
            target,
            button,
        }: PointerDelivery,
        current_target: NodeId,
        commands: &mut UiCommands,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        let position = self.interaction.pointer.position;
        let event = UiPointerEvent {
            kind,
            target,
            current_target,
            position,
            local_position: self.pointer_local_position(current_target, position)?,
            buttons: self.interaction.pointer.buttons(),
            button,
            timestamp: self.interaction.pointer.timestamp,
        };
        work.result.events += 1;
        let _active = self.commands.mailbox.activate(commands)?;
        self.node(current_target)?;
        if let Some(callback) = self.interaction.handlers.get(current_target.slot).cloned() {
            let mut callback = callback
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let owner = self
                .node(current_target)?
                .scopes
                .first()
                .map(|scope| scope.owner());
            let mut invoke = || {
                let _span = tracing::trace_span!(
                    "ui.pointer_handler",
                    kind = kind as u8,
                    target_slot = target.slot,
                    current_target_slot = current_target.slot
                )
                .entered();
                self.commands.diagnostics.dispatched_handlers = self
                    .commands
                    .diagnostics
                    .dispatched_handlers
                    .saturating_add(1);
                callback(&event, self, commands);
            };
            if let Some(owner) = owner {
                match owner.run(|| {
                    invoke();
                    Ok(())
                }) {
                    Ok(()) | Err(ReactiveError::Disposed) => {}
                    Err(error) => return Err(UiError::Reactive(error.to_string())),
                }
            } else {
                invoke();
            }
        }
        handler(&event, self, commands);
        Ok(())
    }

    pub(super) fn interrupt(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.interrupt_scroll();
        self.interaction.pointer.text_gesture = Default::default();
        if !self.accepts_input()
            && let Some(id) = self.focused_node()
        {
            self.clear_text_selection(id)?;
        }
        let route = if let Some(holder) = self.interaction.pointer.capture {
            let mut path = self.surface_path(holder)?;
            path.reverse();
            path
        } else {
            Vec::new()
        };
        self.check_budget(work, route.len() + self.interaction.pointer.hover.len())?;
        if let Some(holder) = self.interaction.pointer.capture {
            self.emit(
                PointerDelivery {
                    kind: PointerEventKind::Cancel,
                    target: holder,
                    button: None,
                },
                &route,
                handler,
                work,
            )?;
        }
        self.interaction.pointer.capture = None;
        self.interaction.pointer.pressed.clear();
        self.interaction.pointer.active = false;
        self.reconcile(Vec::new(), handler, work)
    }

    pub(super) fn cleanup(
        &mut self,
        subtree: NodeId,
        removed: bool,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if self.interaction.pointer.hover.is_empty() && self.interaction.pointer.capture.is_none() {
            return Ok(());
        }
        let old = self.interaction.pointer.hover.clone();
        let split = old
            .iter()
            .position(|id| self.descendant(*id, subtree).unwrap_or(false));
        let mut next = split.map_or_else(
            || old.clone(),
            |index| old.iter().take(index).copied().collect(),
        );
        let cancel = self
            .interaction
            .pointer
            .capture
            .filter(|holder| self.descendant(*holder, subtree).unwrap_or(false));
        let route = if let Some(holder) = cancel {
            let mut route = self.surface_path(holder)?;
            route.reverse();
            route
        } else {
            Vec::new()
        };
        if cancel.is_some() && !self.interaction.pointer.inside {
            next.clear();
        }
        self.check_budget(work, route.len() + self.hover_cost(&next))?;
        if removed {
            for id in &old {
                if self.descendant(*id, subtree)? {
                    work.deleted_options
                        .insert(*id, self.node(*id)?.style.stationary_hover_updates);
                }
            }
        }
        if let Some(holder) = cancel {
            self.interaction.pointer.text_gesture = Default::default();
            self.emit(
                PointerDelivery {
                    kind: PointerEventKind::Cancel,
                    target: holder,
                    button: None,
                },
                &route,
                handler,
                work,
            )?;
            self.interaction.pointer.capture = None;
        }
        self.reconcile(next, handler, work)
    }

    pub(super) fn prepare_display_suppression(
        &mut self,
        id: NodeId,
        display: Display,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if display != Display::None || self.node(id)?.style.layout.display == Display::None {
            return Ok(());
        }
        self.cleanup(id, false, handler, work)?;
        self.lose_interaction(FocusScope::Subtree(id))
    }

    pub(super) fn stationary(
        &mut self,
        old: &[NodeId],
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if self.interaction.pointer.capture.is_some()
            || !self.interaction.pointer.active
            || !self.interaction.pointer.inside
        {
            return Ok(());
        }
        let some_enabled = self
            .arena
            .nodes
            .iter()
            .filter_map(Option::as_ref)
            .any(|node| node.style.stationary_hover_updates)
            || work.deleted_options.values().any(|enabled| *enabled);
        if !some_enabled {
            return Ok(());
        }
        self.layout_for_input(self.spatial.viewport, handler, work)?;
        self.spatial.scroll_input.hover_pending = false;
        let next = self.geometric_path()?;
        let qualifies = old.iter().chain(next.iter()).any(|id| {
            self.node(*id).map_or_else(
                |_| work.deleted_options.get(id).copied().unwrap_or(false),
                |node| node.style.stationary_hover_updates,
            )
        });
        if qualifies {
            self.pointer_press_inside(&next)?;
            self.reconcile(next, handler, work)?;
        }
        Ok(())
    }
}
