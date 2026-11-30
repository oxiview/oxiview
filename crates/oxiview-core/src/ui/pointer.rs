//! Pointer event routing, hit testing, capture, and hover transitions.

use super::commands::{UiCommands, UiDispatchResult, Work};
use super::{
    ActionSource, NodeId, UiError, UiTree,
    focus::FocusScope,
    interaction::{ArmedActivation, ArmedInput},
};
use oxiview_base::{Point, Size};
use oxiview_platform::{PointerButton, WindowEvent};
use oxiview_reactive::ReactiveError;
use oxiview_style::Display;
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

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

#[derive(Default)]
pub(super) struct PointerState {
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

    /// Routes a platform event and executes its deferred mutation batches.
    ///
    /// Hover boundaries precede move/down/up without flushing their mutations.
    /// The final up releases capture before handler mutations execute. Reports
    /// are delivered per batch and also returned after dispatch. Callbacks can
    /// inspect retained state but modify it only through deferred commands.
    pub fn dispatch(
        &mut self,
        event: &WindowEvent,
        viewport: Size,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        self.dispatch_input(event, viewport, false, handler)
    }

    /// Advances framework momentum using an injected presentation timestamp.
    /// Dispatching a platform frame event advances it on the same clock.
    /// Repeated or older timestamps do not advance the motion again.
    pub fn advance_scroll(&mut self, timestamp: Duration) -> Result<UiDispatchResult, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        let mut work = Work::default();
        let mut observer = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
        self.finish_input(&mut observer, &mut work)?;
        self.layout_for_input(self.spatial.viewport, &mut observer, &mut work)?;
        self.advance_scroll_motion(timestamp)?;
        self.finish_input(&mut observer, &mut work)?;
        work.result.changed = self.visual.paint_dirty;
        Ok(work.result)
    }

    /// Processes an event while consuming any key transition at the input boundary.
    /// Use this for recording a shortcut. Repeats and release of a consumed press
    /// remain consumed after returning to ordinary dispatch.
    pub fn dispatch_consumed_key(
        &mut self,
        event: &WindowEvent,
        viewport: Size,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        self.dispatch_input(event, viewport, true, handler)
    }

    pub(super) fn dispatch_input(
        &mut self,
        event: &WindowEvent,
        viewport: Size,
        key_consumed: bool,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        self.observe_style_event(event)?;
        let result = self.dispatch_input_inner(event, viewport, key_consumed, handler);
        self.clear_style_event();
        result
    }

    pub(super) fn dispatch_input_inner(
        &mut self,
        event: &WindowEvent,
        viewport: Size,
        key_consumed: bool,
        mut handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        let _span = tracing::info_span!("ui_dispatch").entered();
        let mut work = Work::default();
        self.collect_mailbox()?;
        self.layout_for_input(viewport, &mut handler, &mut work)?;
        if !matches!(event, WindowEvent::Destroyed) {
            self.finish_input(&mut handler, &mut work)?;
        }
        match event {
            WindowEvent::PointerMoved {
                position,
                timestamp,
            } => {
                self.set_pointer(*position, *timestamp);
                self.positional(PointerEventKind::Move, None, &mut handler, &mut work)?;
            }
            WindowEvent::PointerButton {
                button,
                pressed,
                position,
                timestamp,
            } => {
                self.set_pointer(*position, *timestamp);
                if *pressed {
                    self.interrupt_scroll();
                }
                if *pressed
                    && self.accepts_input()
                    && self.interaction.pointer.capture.is_none()
                    && !self.spatial.overlays.is_empty()
                {
                    self.dismiss_on_outside_press(*position)?;
                }
                if *pressed && self.interaction.pointer.active {
                    if !self.interaction.pointer.pressed.contains(button) {
                        self.interaction.pointer.pressed.push(*button);
                    }
                } else if !pressed {
                    self.interaction.pointer.pressed.retain(|old| old != button);
                }
                let activation = self.positional(
                    if *pressed {
                        PointerEventKind::Down
                    } else {
                        PointerEventKind::Up
                    },
                    Some(*button),
                    &mut handler,
                    &mut work,
                )?;
                if !pressed
                    && self.interaction.pointer.pressed.is_empty()
                    && self.interaction.pointer.capture.is_some()
                {
                    let next = self.geometric_path()?;
                    self.check_hover_budget(&next, &work)?;
                    self.interaction.pointer.capture = None;
                    self.reconcile(next, &mut handler, &mut work)?;
                }
                if let Some(activation) = activation {
                    self.perform_action(
                        activation.target,
                        &activation.action,
                        ActionSource::Pointer,
                        Some(*timestamp),
                    )?;
                }
            }
            WindowEvent::PointerLeft { timestamp } => {
                self.interaction.pointer.timestamp = *timestamp;
                self.interaction.pointer.inside = false;
                self.pointer_press_inside(&[])?;
                if self.interaction.pointer.capture.is_none() {
                    self.interaction.pointer.active = false;
                    self.reconcile(Vec::new(), &mut handler, &mut work)?;
                }
            }
            WindowEvent::Wheel {
                position,
                delta_x,
                delta_y,
                timestamp,
            } => {
                if self.wheel_scroll(*position, Point::new(*delta_x, *delta_y))? {
                    self.set_pointer(*position, *timestamp);
                }
            }
            WindowEvent::Scroll {
                position,
                delta_x,
                delta_y,
                phase,
                timestamp,
            } => {
                if self.phased_scroll(
                    *position,
                    Point::new(*delta_x, *delta_y),
                    *phase,
                    *timestamp,
                )? {
                    self.set_pointer(*position, *timestamp);
                }
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => self.advance_scroll_motion(*predicted_presentation_timestamp)?,
            WindowEvent::Resized { physical_size, .. }
                if physical_size.width == 0 || physical_size.height == 0 =>
            {
                self.interrupt_scroll();
            }
            WindowEvent::ActivationChanged { active, timestamp } => {
                self.update_window_input(Some(*active), None)?;
                if !active {
                    self.interaction.pointer.timestamp = *timestamp;
                    self.interrupt(&mut handler, &mut work)?;
                }
            }
            WindowEvent::VisibilityChanged { visible, timestamp } => {
                self.update_window_input(None, Some(*visible))?;
                if !visible {
                    self.interaction.pointer.timestamp = *timestamp;
                    self.interrupt(&mut handler, &mut work)?;
                    self.finish_invisible_style_transitions()?;
                }
            }
            WindowEvent::PointerInterrupted { timestamp } => {
                self.interaction.pointer.timestamp = *timestamp;
                self.take_arm(|source| matches!(source, ArmedInput::Pointer { .. }))?;
                self.interrupt(&mut handler, &mut work)?;
            }
            WindowEvent::Key { .. } => {
                work.result.key_handled = self.route_key(event, key_consumed)?;
            }
            WindowEvent::PreferencesChanged { preferences } => {
                self.set_system_preferences(*preferences)?;
            }
            WindowEvent::Destroyed => {
                self.arena.closing = true;
                self.visual.frame_clock = Default::default();
                self.forget_repeating_rotations();
                self.commands.mailbox.close()?;
                self.update_window_input(Some(false), Some(false))?;
                self.interrupt(&mut handler, &mut work)?;
                self.transition_focus(None, None)?;
                self.cancel_queue(UiError::QueueClosed, &mut handler, &mut work)?;
                let order = self.postorder(self.arena.root)?;
                self.visual.paint_cache = None;
                self.interaction.state.focus_order = Default::default();
                for id in order {
                    self.purge_node_columns(id.slot);
                    if let Some(slot) = self.arena.nodes.get_mut(id.slot) {
                        drop(slot.take());
                    }
                }
                self.interaction.disabled_nodes = 0;
                self.interaction.activation_nodes = 0;
                self.clear_theme_consumers();
                self.clear_style_transitions();
                self.arena
                    .identities
                    .try_borrow_mut()
                    .map_err(|_| UiError::ReservationBusy)?
                    .closed = true;
                self.spatial.engine.clear_cache();
                self.spatial.layout_changes = HashMap::new();
                self.spatial.scroll_input = Default::default();
                self.spatial.overlays = Default::default();
                self.arena.closed = true;
            }
            _ => {}
        }
        if !self.arena.closed {
            self.finish_input(&mut handler, &mut work)?;
            self.publish_pointer_cursor();
        }
        work.result.changed = self.visual.paint_dirty && !self.arena.closed;
        Ok(work.result)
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
        let activation = self.update_pointer_activation(kind, button, &route)?;
        if let Some(target) = target {
            self.emit(kind, target, &route, button, handler, work)?;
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
            self.transition_focus(focus.or(self.focused_node()), Some(false))?;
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
                PointerEventKind::Leave,
                *id,
                *id,
                None,
                &mut commands,
                handler,
                work,
            )?;
        }
        for id in next.iter().filter(|id| !old.contains(id)) {
            self.deliver(
                PointerEventKind::Enter,
                *id,
                *id,
                None,
                &mut commands,
                handler,
                work,
            )?;
        }
        self.enqueue(commands)
    }

    pub(super) fn emit(
        &mut self,
        kind: PointerEventKind,
        target: NodeId,
        route: &[NodeId],
        button: Option<PointerButton>,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.check_budget(work, route.len())?;
        let mut commands = UiCommands::new(self);
        for current in route {
            self.deliver(kind, target, *current, button, &mut commands, handler, work)?;
            if commands.stop {
                break;
            }
        }
        self.enqueue(commands)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn deliver(
        &mut self,
        kind: PointerEventKind,
        target: NodeId,
        current_target: NodeId,
        button: Option<PointerButton>,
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
                let _span =
                    tracing::trace_span!("ui_pointer_handler", ?kind, ?target, ?current_target)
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
                PointerEventKind::Cancel,
                holder,
                &route,
                None,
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
            self.emit(
                PointerEventKind::Cancel,
                holder,
                &route,
                None,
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
