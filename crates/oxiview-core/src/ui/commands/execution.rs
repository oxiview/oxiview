//! Executes deferred mutations, settles interaction, and publishes FIFO batch outcomes.

use super::{
    Batch, COMMAND_BUDGET, Command, UiBatchReport, UiCommandOutcome, UiCommands, UiDispatchResult,
    Work,
};
use crate::ui::{
    ActionSource, NodeId, UiError, UiTree,
    focus::FocusScope,
    interaction::ArmedInput,
    pointer::{EVENT_BUDGET, Handler, UiPointerEvent},
};
use oxiview_base::Size;
use oxiview_reactive::ReactiveError;
use oxiview_window::{FrameStage, WindowFrameContext};
use std::{cell::RefCell, rc::Rc};

impl UiTree {
    /// Receives each complete batch before stationary-hover reconciliation.
    /// Callback mutations join the queue tail and never alter the completed report.
    pub fn set_batch_report_handler(
        &mut self,
        handler: impl FnMut(&UiBatchReport, &UiTree, &mut UiCommands) + 'static,
    ) -> Result<(), UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        self.commands.report_handler = Some(Rc::new(RefCell::new(Box::new(handler))));
        Ok(())
    }

    /// Removes the custom report callback; rejected commands remain logged.
    pub fn clear_batch_report_handler(&mut self) {
        self.commands.report_handler = None;
    }

    /// Hides or shows this subtree without removing its nodes.
    pub fn set_visible(&mut self, id: NodeId, visible: bool) -> Result<(), UiError> {
        self.direct_command(Command::Visible(id, visible))
    }

    pub(in crate::ui) fn run_node_update(
        &mut self,
        id: NodeId,
        callback: impl FnOnce(&mut Self) -> Result<(), UiError>,
    ) -> Result<(), UiError> {
        let owner = self.lifetime_owner(id)?;
        let saved_hover_pending =
            std::mem::replace(&mut self.spatial.scroll_input.hover_pending, false);
        let mut saved_queue = std::mem::take(&mut self.commands.queue);
        let result = match owner.run(|| Ok(callback(self))) {
            Ok(inner) => inner,
            Err(ReactiveError::Disposed) => Ok(()),
            Err(error) => Err(crate::ui::reactive_error(error)),
        };
        let update_hover_pending = self.spatial.scroll_input.hover_pending;
        saved_queue.append(&mut self.commands.queue);
        self.commands.queue = saved_queue;
        self.spatial.scroll_input.hover_pending = saved_hover_pending || update_hover_pending;
        result
    }

    pub(in crate::ui) fn direct_command(&mut self, command: Command) -> Result<(), UiError> {
        let mut handler = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
        let mut work = Work::default();
        self.apply(command, &mut handler, &mut work)?;
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(&mut handler, &mut work)?;
        }
        self.publish_pointer_cursor();
        Ok(())
    }

    pub(in crate::ui) fn direct_interaction<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> Result<T, UiError>,
    ) -> Result<T, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        let mut work = Work::default();
        let mut observer = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
        self.finish_input(&mut observer, &mut work)?;
        let result = action(self)?;
        self.finish_input(&mut observer, &mut work)?;
        self.publish_pointer_cursor();
        Ok(result)
    }

    /// Applies pending reactive or application-sent commands at a safe boundary.
    pub fn flush_updates(
        &mut self,
        viewport: Size,
        mut observer: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands),
    ) -> Result<UiDispatchResult, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        let mut work = Work::default();
        WindowFrameContext::profile_current_stage(FrameStage::ReactiveFlush, || {
            self.finish_input(&mut observer, &mut work)
        })?;
        self.layout_for_input(viewport, &mut observer, &mut work)?;
        if self.spatial.scroll_input.hover_pending {
            self.finish_input(&mut observer, &mut work)?;
        }
        self.publish_pointer_cursor();
        work.result.changed = self.visual.paint_dirty;
        Ok(work.result)
    }

    pub(in crate::ui) fn settle_interaction_styles(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        // An effective style can hide its own node and cause another round of
        // interaction updates. Bound the work if the styles cycle.
        for _ in 0..COMMAND_BUDGET {
            if !self.sync_interaction_styles(handler, work)? {
                return Ok(());
            }
        }
        Err(UiError::BudgetExceeded)
    }

    pub(in crate::ui) fn enqueue(&mut self, commands: UiCommands) -> Result<(), UiError> {
        if commands.buffer.failed.get() {
            return Err(UiError::CommandBufferBusy);
        }
        self.collect_mailbox()?;
        let submitted = std::mem::take(
            &mut *commands
                .buffer
                .commands
                .try_borrow_mut()
                .map_err(|_| UiError::CommandBufferBusy)?,
        );
        self.push_batch(submitted, commands.notify)
    }

    pub(in crate::ui) fn collect_mailbox(&mut self) -> Result<(), UiError> {
        let pending = self.commands.mailbox.take_pending()?;
        self.push_batch(pending, true)
    }

    pub(in crate::ui) fn push_batch(
        &mut self,
        commands: Vec<Command>,
        notify: bool,
    ) -> Result<(), UiError> {
        if commands.is_empty() {
            return Ok(());
        }
        let next = self
            .commands
            .next_batch
            .checked_add(1)
            .ok_or(UiError::IdentityExhausted)?;
        self.commands.queue.push_back(Batch {
            number: self.commands.next_batch,
            commands,
            notify,
        });
        self.commands.next_batch = next;
        Ok(())
    }

    pub(in crate::ui) fn finish_input(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.collect_mailbox()?;
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(handler, work)?;
            self.collect_mailbox()?;
        }
        loop {
            let Some(batch) = self.commands.queue.pop_front() else {
                if !std::mem::take(&mut self.spatial.scroll_input.hover_pending) {
                    break;
                }
                let old_hover = self.interaction.pointer.hover.clone();
                self.stationary(&old_hover, handler, work)?;
                self.collect_mailbox()?;
                if self.visual.theme.has_pending_styles() {
                    self.settle_interaction_styles(handler, work)?;
                    self.collect_mailbox()?;
                }
                continue;
            };
            let old_hover = self.interaction.pointer.hover.clone();
            let mut report = UiBatchReport {
                batch: batch.number,
                outcomes: Vec::new(),
                canceled_bindings: 0,
            };
            let mut exceeded = false;
            for (sequence, command) in batch.commands.into_iter().enumerate() {
                if command.canceled_binding()? {
                    report.canceled_bindings += 1;
                    continue;
                }
                let id = command.node();
                let mut result = if exceeded
                    || work.commands >= COMMAND_BUDGET
                    || work.result.events >= EVENT_BUDGET
                {
                    exceeded = true;
                    Err(UiError::BudgetExceeded)
                } else {
                    work.commands += 1;
                    self.apply(command, handler, work)
                };
                self.collect_mailbox()?;
                if result != Err(UiError::BudgetExceeded) && self.visual.theme.has_pending_styles()
                {
                    // Later commands validate against the effective state of
                    // earlier commands, including any visibility changes.
                    result = result.and(self.settle_interaction_styles(handler, work));
                    self.collect_mailbox()?;
                }
                if result == Err(UiError::BudgetExceeded) {
                    exceeded = true;
                }
                report.outcomes.push(UiCommandOutcome {
                    sequence,
                    node: Some(id),
                    result,
                });
            }
            self.publish_report(report, batch.notify, !exceeded && !self.arena.closing, work)?;
            if exceeded {
                self.cancel_queue(UiError::BudgetExceeded, handler, work)?;
                break;
            }
            self.spatial.scroll_input.hover_pending = false;
            let result = self.stationary(&old_hover, handler, work).and_then(|()| {
                if self.visual.theme.has_pending_styles() {
                    self.collect_mailbox()?;
                    self.settle_interaction_styles(handler, work)?;
                    self.collect_mailbox()?;
                }
                Ok(())
            });
            if let Err(error) = result {
                if error == UiError::BudgetExceeded {
                    self.cancel_queue(error, handler, work)?;
                    break;
                }
                return Err(error);
            }
            work.deleted_options.clear();
        }
        Ok(())
    }

    pub(in crate::ui) fn apply(
        &mut self,
        command: Command,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        match command {
            Command::Scoped(_, command) => self.apply(*command, handler, work),
            Command::CanceledBinding(_) => Err(UiError::QueueClosed),
            Command::Create {
                reservation,
                parent,
                index,
                style,
            } => {
                let index = index.unwrap_or(self.node(parent)?.children.len());
                self.insert_reserved(reservation.id, parent, index, style)
            }
            Command::Style(id, style) => {
                self.set_local_style(id, style, handler, work)?;
                Ok(())
            }
            Command::TransitionStyle(id, style, spec) => self
                .transition_local_style(id, style, spec, handler, work)
                .map(|_| ()),
            Command::ScrollOffset(id, offset) => self.set_scroll_offset(id, offset).map(|_| ()),
            Command::FramePolicy(_, policy) => {
                self.set_frame_policy(policy);
                Ok(())
            }
            Command::Content(id, content) => self.set_content(id, content),
            Command::Text(id, text) => self.set_rich_text(id, text),
            Command::Handler(id, callback) => {
                self.node(id)?;
                self.interaction
                    .handlers
                    .insert(id.slot, Rc::new(RefCell::new(callback)));
                Ok(())
            }
            Command::Mutation(id, mutation) => {
                self.node(id)?;
                mutation(self, handler, work)
            }
            Command::Rejected(_, reason) => Err(reason),
            Command::Visible(id, visible) => self.apply_visibility(id, visible, handler, work),
            Command::Remove(id) => {
                self.validate_remove(id)?;
                self.cleanup(id, true, handler, work)?;
                self.remove_raw(id)
            }
            Command::Clear(id) => self.apply_clear(id, handler, work),
            Command::Reparent(id, parent, index) => {
                self.apply_reparent(id, parent, index, handler, work)
            }
            Command::Capture(id) => self.apply_capture(id, handler, work),
            Command::Release(id) => self.apply_release(id, handler, work),
            Command::Focus(id) => self.request_focus(id),
            Command::ClearFocus(_) => self.transition_focus(None, None),
            Command::FocusPolicy(id, policy) => self.change_focus_policy(id, policy),
            Command::FocusReturn(id, target) => self.set_focus_return_target(id, target),
            Command::Disabled(id, disabled) => self.change_disabled(id, disabled),
            Command::Keymap(id, keymap) => self.set_keymap(id, keymap),
            Command::InvokeAction(id, action) => {
                if self.perform_action(id, &action, ActionSource::Programmatic, None)? {
                    Ok(())
                } else {
                    Err(UiError::ActionUnavailable(action))
                }
            }
            Command::SetOverlay(id, config) => self.set_overlay_inner(id, config, handler, work),
            Command::DismissHandler(id, callback) => {
                self.node(id)?;
                if let Some(cb) = callback {
                    self.spatial
                        .overlays
                        .dismiss_handlers
                        .insert(id.slot, Rc::new(RefCell::new(cb)));
                } else {
                    self.spatial.overlays.dismiss_handlers.remove(id.slot);
                }
                Ok(())
            }
            Command::SetAttachment(_, update) | Command::RemoveAttachment(_, update) => {
                update(self)
            }
        }
    }

    fn apply_visibility(
        &mut self,
        id: NodeId,
        visible: bool,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if self.node(id)?.hidden == visible {
            if !visible {
                self.cleanup(id, false, handler, work)?;
                self.lose_interaction(FocusScope::Subtree(id))?;
            }
            self.node_mut(id)?.hidden = !visible;
            if !visible {
                self.finish_invisible_style_transitions()?;
            }
            self.invalidate_focus_order();
            self.dirty_layout(id, true, false)?;
            self.refresh_repeating_rotations()?;
            self.sync_overlay_activations(handler, work)?;
        }
        Ok(())
    }

    fn apply_clear(
        &mut self,
        id: NodeId,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        let children = self.node(id)?.children.clone();
        let capture_cost = self.interaction.pointer.capture.map_or(Ok(0), |holder| {
            self.surface_path(holder).map(|path| path.len())
        })?;
        self.check_budget(work, self.interaction.pointer.hover.len() + capture_cost)?;
        self.lose_interaction(FocusScope::Descendants(id))?;
        for child in children {
            self.cleanup(child, true, handler, work)?;
            self.remove_raw(child)?;
        }
        Ok(())
    }

    fn apply_reparent(
        &mut self,
        id: NodeId,
        parent: NodeId,
        index: usize,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        let (old_parent, old_index) = self.validate_reparent(id, parent, index)?;
        if old_parent == parent && old_index == index {
            return Ok(());
        }
        let parent_suppressed = self.suppressed(parent)?;
        let parent_disabled = self.effectively_disabled(parent)?;
        let parent_inert = !self.is_overlay_node(id) && self.is_inert_by_modal(parent, None)?;
        let inherited_disabled_changed =
            parent != old_parent && parent_disabled != self.effectively_disabled(old_parent)?;
        let captured = self
            .interaction
            .pointer
            .capture
            .is_some_and(|holder| self.descendant(holder, id).unwrap_or(false));
        if captured
            && !parent_suppressed
            && !parent_inert
            && let Some(holder) = self.interaction.pointer.capture
        {
            let old_path = self.surface_path(holder)?;
            if let Some(suffix) = old_path.iter().position(|ancestor| *ancestor == id) {
                let mut next = if self.is_overlay_node(id) {
                    Vec::new()
                } else {
                    self.surface_path(parent)?
                };
                next.extend(old_path.into_iter().skip(suffix));
                self.check_hover_budget(&next, work)?;
            }
        }
        if parent_suppressed || parent_inert {
            self.cleanup(id, false, handler, work)?;
        }
        if parent_suppressed || parent_disabled || parent_inert {
            self.lose_interaction(FocusScope::Subtree(id))?;
        } else if old_parent != parent
            && let Some(focused) = self.focused_node()
            && self.descendant(focused, id)?
        {
            self.interaction.state.keyboard.clear_sequence();
        }
        self.reparent_raw(id, parent, index, old_parent, old_index)?;
        self.sync_overlay_activations(handler, work)?;
        if inherited_disabled_changed {
            self.publish_subtree_interaction(id)?;
        }
        if captured && self.interaction.pointer.capture.is_some() {
            self.layout_for_input(self.spatial.viewport, handler, work)?;
            self.reconcile(self.effective_path()?, handler, work)?;
        }
        Ok(())
    }

    fn apply_capture(
        &mut self,
        id: NodeId,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if self.interaction.pointer.pressed.is_empty()
            || !self.interaction.pointer.active
            || self.suppressed(id)?
            || self.is_inert_by_modal(id, None)?
        {
            return Err(UiError::CaptureUnavailable);
        }
        if let Some(holder) = self.interaction.pointer.capture {
            return if holder == id {
                Ok(())
            } else {
                Err(UiError::CaptureOwned)
            };
        }
        self.layout_for_input(self.spatial.viewport, handler, work)?;
        let next = self.surface_path(id)?;
        self.check_hover_budget(&next, work)?;
        if let Some(press) = &self.interaction.state.armed
            && matches!(press.input, ArmedInput::Pointer { .. })
            && !next.contains(&press.target)
        {
            self.take_arm(|source| matches!(source, ArmedInput::Pointer { .. }))?;
        }
        self.interrupt_scroll();
        self.interaction.pointer.capture = Some(id);
        self.reconcile(next, handler, work)
    }

    fn apply_release(
        &mut self,
        id: NodeId,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if self.interaction.pointer.capture.is_none() {
            return Ok(());
        }
        if self.interaction.pointer.capture != Some(id) {
            return Err(UiError::CaptureOwned);
        }
        self.layout_for_input(self.spatial.viewport, handler, work)?;
        let next = self.geometric_path()?;
        self.check_hover_budget(&next, work)?;
        self.interaction.pointer.capture = None;
        self.reconcile(next, handler, work)
    }

    pub(in crate::ui) fn publish_report(
        &mut self,
        report: UiBatchReport,
        notify: bool,
        accepting: bool,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if notify && let Some(callback) = self.commands.report_handler.as_ref().cloned() {
            let mut commands = UiCommands::new(self);
            commands.buffer = crate::ui::mailbox::CommandBuffer::new(accepting);
            // Rejections generated by terminal result callbacks are recorded once
            // without recursively notifying the same callback again.
            commands.notify = accepting;
            {
                let _active = self.commands.mailbox.activate(&commands)?;
                let mut callback = callback
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)?;
                callback(&report, self, &mut commands);
            }
            self.enqueue(commands)?;
        } else if self.commands.report_handler.is_none() {
            for outcome in &report.outcomes {
                if let Err(error) = &outcome.result {
                    tracing::warn!(batch=report.batch,sequence=outcome.sequence,node=?outcome.node,%error,"UI command rejected");
                }
            }
        }
        work.result.reports.push(report);
        Ok(())
    }

    pub(in crate::ui) fn cancel_queue(
        &mut self,
        reason: UiError,
        _handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.collect_mailbox()?;
        while let Some(batch) = self.commands.queue.pop_front() {
            let mut outcomes = Vec::new();
            let mut canceled_bindings = 0;
            for (sequence, command) in batch.commands.into_iter().enumerate() {
                if command.canceled_binding()? {
                    canceled_bindings += 1;
                    continue;
                }
                outcomes.push(UiCommandOutcome {
                    sequence,
                    node: Some(command.node()),
                    result: Err(reason.clone()),
                });
            }
            self.publish_report(
                UiBatchReport {
                    batch: batch.number,
                    outcomes,
                    canceled_bindings,
                },
                batch.notify,
                false,
                work,
            )?;
        }
        Ok(())
    }
}
