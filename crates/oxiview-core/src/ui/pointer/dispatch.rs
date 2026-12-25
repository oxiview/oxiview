//! Dispatches platform window events and settles deferred UI work on the owning thread.

use super::{Handler, PointerEventKind, UiPointerEvent};
use crate::ui::{
    ActionSource, UiError, UiTree,
    commands::{UiCommands, UiDispatchResult, Work},
    interaction::ArmedInput,
};
use oxiview_base::{Point, Size};
use oxiview_platform::{PointerButton, WindowEvent};
use std::{collections::HashMap, time::Duration};

impl UiTree {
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
        self.publish_pointer_cursor();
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

    pub(in crate::ui) fn dispatch_input(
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

    fn dispatch_input_inner(
        &mut self,
        event: &WindowEvent,
        viewport: Size,
        key_consumed: bool,
        mut handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        let _span = tracing::debug_span!("ui.dispatch").entered();
        let mut work = Work::default();
        self.collect_mailbox()?;
        self.layout_for_input(viewport, &mut handler, &mut work)?;
        if !matches!(event, WindowEvent::Destroyed) {
            self.finish_input(&mut handler, &mut work)?;
        }
        self.route_window_event(event, key_consumed, &mut handler, &mut work)?;
        if !self.arena.closed {
            self.finish_input(&mut handler, &mut work)?;
            self.publish_pointer_cursor();
        }
        work.result.changed = self.visual.paint_dirty && !self.arena.closed;
        Ok(work.result)
    }

    fn route_window_event(
        &mut self,
        event: &WindowEvent,
        key_consumed: bool,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        match event {
            WindowEvent::PointerMoved {
                position,
                timestamp,
            } => {
                self.set_pointer(*position, *timestamp);
                self.positional(PointerEventKind::Move, None, handler, work)?;
            }
            WindowEvent::PointerButton {
                button,
                pressed,
                position,
                timestamp,
            } => {
                self.set_pointer(*position, *timestamp);
                self.route_pointer_button(*button, *pressed, *timestamp, handler, work)?;
            }
            WindowEvent::PointerLeft { timestamp } => {
                self.interaction.pointer.timestamp = *timestamp;
                self.interaction.pointer.inside = false;
                self.pointer_press_inside(&[])?;
                if self.interaction.pointer.capture.is_none() {
                    self.interaction.pointer.active = false;
                    self.reconcile(Vec::new(), handler, work)?;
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
                self.route_window_activation(*active, *timestamp, handler, work)?;
            }
            WindowEvent::VisibilityChanged { visible, timestamp } => {
                self.route_window_visibility(*visible, *timestamp, handler, work)?;
            }
            WindowEvent::PointerInterrupted { timestamp } => {
                self.interaction.pointer.timestamp = *timestamp;
                self.take_arm(|source| matches!(source, ArmedInput::Pointer { .. }))?;
                self.interrupt(handler, work)?;
            }
            WindowEvent::Key { .. } => {
                work.result.key_handled = self.route_key(event, key_consumed)?;
            }
            WindowEvent::EditAction { action, timestamp } => {
                work.result.key_handled = self.handle_edit_action(*action, *timestamp)?;
            }
            WindowEvent::Clipboard { id, result } => {
                work.result.clipboard_handled = self.handle_clipboard_event(*id, result)?;
            }
            WindowEvent::NativeViewFocusChanged { id, focused } => {
                self.native_responder_changed(*id, *focused)?;
            }
            WindowEvent::PreferencesChanged { preferences } => {
                self.set_system_preferences(*preferences)?;
            }
            WindowEvent::Destroyed => {
                self.destroy_input(handler, work)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn route_window_activation(
        &mut self,
        active: bool,
        timestamp: Duration,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.update_window_input(Some(active), None)?;
        if !active {
            self.interaction.pointer.timestamp = timestamp;
            self.interrupt(handler, work)?;
        }
        Ok(())
    }

    fn route_window_visibility(
        &mut self,
        visible: bool,
        timestamp: Duration,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.update_window_input(None, Some(visible))?;
        if !visible {
            self.interaction.pointer.timestamp = timestamp;
            self.interrupt(handler, work)?;
            self.finish_invisible_style_transitions()?;
        }
        Ok(())
    }

    fn route_pointer_button(
        &mut self,
        button: PointerButton,
        pressed: bool,
        timestamp: Duration,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if pressed {
            self.interrupt_scroll();
        }
        if pressed
            && self.accepts_input()
            && self.interaction.pointer.capture.is_none()
            && !self.spatial.overlays.is_empty()
        {
            self.dismiss_on_outside_press(self.interaction.pointer.position)?;
        }
        if pressed && self.interaction.pointer.active {
            if !self.interaction.pointer.pressed.contains(&button) {
                self.interaction.pointer.pressed.push(button);
            }
        } else if !pressed {
            self.interaction
                .pointer
                .pressed
                .retain(|old| *old != button);
        }
        let activation = self.positional(
            if pressed {
                PointerEventKind::Down
            } else {
                PointerEventKind::Up
            },
            Some(button),
            handler,
            work,
        )?;
        if !pressed
            && self.interaction.pointer.pressed.is_empty()
            && self.interaction.pointer.capture.is_some()
        {
            let next = self.geometric_path()?;
            self.check_hover_budget(&next, work)?;
            self.interaction.pointer.capture = None;
            self.reconcile(next, handler, work)?;
        }
        if let Some(activation) = activation {
            self.perform_action(
                activation.target,
                &activation.action,
                ActionSource::Pointer,
                Some(timestamp),
            )?;
        }
        Ok(())
    }

    fn destroy_input(&mut self, handler: &mut Handler<'_>, work: &mut Work) -> Result<(), UiError> {
        self.arena.closing = true;
        self.visual.frame_clock = Default::default();
        self.forget_repeating_rotations();
        self.forget_animation_drivers();
        self.commands.mailbox.close()?;
        self.update_window_input(Some(false), Some(false))?;
        self.interrupt(handler, work)?;
        self.transition_focus(None, None)?;
        self.cancel_queue(UiError::QueueClosed, handler, work)?;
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
        Ok(())
    }
}
