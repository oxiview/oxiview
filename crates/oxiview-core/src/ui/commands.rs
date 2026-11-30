//! Deferred mutation commands, batch reports, and FIFO validation.

use super::pointer::{EVENT_BUDGET, Handler, NodeHandler, UiPointerEvent};
use super::{
    ActionSource, FocusPolicy, Keymap, NodeId, Reservation, UiDiagnostics, UiError, UiTree,
    focus::FocusScope, interaction::ArmedInput, mailbox::UiCommandSender,
};
use oxiview_base::{Point, Size};
use oxiview_reactive::{Owner, ReactiveError};
use oxiview_scene::Primitive;
use oxiview_style::Style;
use oxiview_text::RichText;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
};

/// Upper bound on mutation commands applied in one dispatch.
pub(super) const COMMAND_BUDGET: usize = 4096;

pub(super) type ReportHandler = dyn FnMut(&UiBatchReport, &UiTree, &mut UiCommands);
pub(super) type Mutation =
    dyn FnOnce(&mut UiTree, &mut Handler<'_>, &mut Work) -> Result<(), UiError>;

/// Queued mutation batches and the diagnostics counted when they commit.
pub(super) struct CommandBus {
    pub(super) queue: VecDeque<Batch>,
    pub(super) mailbox: UiCommandSender,
    pub(super) report_handler: Option<Rc<RefCell<Box<ReportHandler>>>>,
    pub(super) next_batch: u64,
    pub(super) diagnostics: UiDiagnostics,
}

/// Result of one deferred command, in submission order.
#[derive(Clone, Debug)]
pub struct UiCommandOutcome {
    /// Zero-based position in this batch.
    pub sequence: usize,
    /// Relevant node identity, including failed creation reservations.
    pub node: Option<NodeId>,
    /// Success or a structured rejection reason.
    pub result: Result<(), UiError>,
}

/// Results for a complete command batch. They do not imply frame presentation.
#[derive(Clone, Debug)]
pub struct UiBatchReport {
    /// Window-tree-local batch identity.
    pub batch: u64,
    /// All command outcomes in submission order.
    pub outcomes: Vec<UiCommandOutcome>,
    /// Automatic binding/reconciliation jobs canceled because their owner was
    /// disposed or the dispatch stopped accepting work. These are not successful
    /// mutations and do not conceal explicit rejections; sequences may skip them.
    pub canceled_bindings: usize,
}

/// Observable work produced by one call to dispatch.
#[derive(Default, Debug)]
pub struct UiDispatchResult {
    /// Retained visual work needs a frame. The application can coalesce invalidation.
    pub changed: bool,
    /// Number of pointer event deliveries, including bubbling and boundaries.
    pub events: usize,
    /// Framework input or the caller's recorder consumed this key transition.
    pub key_handled: bool,
    /// Completed and canceled command batches, in execution order.
    pub reports: Vec<UiBatchReport>,
}

type AttachmentUpdate = Box<dyn FnOnce(&mut super::UiTree) -> Result<(), UiError>>;

pub(super) enum Command {
    Scoped(Owner, Box<Command>),
    CanceledBinding(NodeId),
    Create {
        reservation: Reservation,
        parent: NodeId,
        index: Option<usize>,
        style: Style,
    },
    Style(NodeId, Style),
    TransitionStyle(NodeId, Style, oxiview_style::motion::MotionSpec),
    ScrollOffset(NodeId, Point),
    Content(NodeId, Vec<Primitive>),
    Text(NodeId, RichText),
    Handler(NodeId, Box<NodeHandler>),
    Mutation(NodeId, Box<Mutation>),
    Rejected(NodeId, UiError),
    Visible(NodeId, bool),
    Remove(NodeId),
    Clear(NodeId),
    Reparent(NodeId, NodeId, usize),
    Capture(NodeId),
    Release(NodeId),
    Focus(NodeId),
    ClearFocus(NodeId),
    FocusPolicy(NodeId, FocusPolicy),
    FocusReturn(NodeId, Option<NodeId>),
    Disabled(NodeId, bool),
    Keymap(NodeId, Keymap),
    InvokeAction(NodeId, String),
    SetOverlay(NodeId, Option<super::OverlayConfig>),
    DismissHandler(NodeId, Option<Box<super::overlay::DismissHandler>>),
    SetAttachment(NodeId, AttachmentUpdate),
    RemoveAttachment(NodeId, AttachmentUpdate),
}

impl Command {
    pub(super) fn node(&self) -> NodeId {
        match self {
            Self::Scoped(_, command) => command.node(),
            Self::CanceledBinding(node) => *node,
            Self::Create { reservation, .. } => reservation.id,
            Self::Style(id, _)
            | Self::TransitionStyle(id, _, _)
            | Self::ScrollOffset(id, _)
            | Self::Content(id, _)
            | Self::Text(id, _)
            | Self::Handler(id, _)
            | Self::Mutation(id, _)
            | Self::Rejected(id, _)
            | Self::Visible(id, _)
            | Self::Remove(id)
            | Self::Clear(id)
            | Self::Reparent(id, _, _)
            | Self::Capture(id)
            | Self::Release(id)
            | Self::Focus(id)
            | Self::ClearFocus(id)
            | Self::FocusPolicy(id, _)
            | Self::FocusReturn(id, _)
            | Self::Disabled(id, _)
            | Self::Keymap(id, _)
            | Self::InvokeAction(id, _)
            | Self::SetOverlay(id, _)
            | Self::DismissHandler(id, _)
            | Self::SetAttachment(id, _)
            | Self::RemoveAttachment(id, _) => *id,
        }
    }
    fn canceled_binding(&self) -> Result<bool, UiError> {
        if matches!(self, Self::CanceledBinding(_)) {
            return Ok(true);
        }
        if let Self::Scoped(owner, _) = self {
            match owner.run(|| Ok(())) {
                Ok(()) => Ok(false),
                Err(ReactiveError::Disposed) => Ok(true),
                Err(error) => Err(UiError::Reactive(error.to_string())),
            }
        } else {
            Ok(false)
        }
    }
}

pub(super) struct Batch {
    number: u64,
    commands: Vec<Command>,
    notify: bool,
}

/// Mutations queued by a handler. Reads continue to observe pre-command state.
/// Creation reserves an ID immediately; dropping ID copies never cancels it.
pub struct UiCommands {
    root: NodeId,
    identities: Rc<RefCell<super::Identities>>,
    pub(super) buffer: Rc<super::mailbox::CommandBuffer>,
    notify: bool,
    pub(super) stop: bool,
}

impl UiCommands {
    pub(super) fn new(tree: &UiTree) -> Self {
        Self {
            root: tree.arena.root,
            identities: Rc::clone(&tree.arena.identities),
            buffer: super::mailbox::CommandBuffer::new(!tree.arena.closing),
            notify: true,
            stop: false,
        }
    }
    /// Queues an append and returns its reserved identity.
    pub fn append(&mut self, parent: NodeId, style: Style) -> Result<NodeId, UiError> {
        self.create(parent, None, style)
    }
    /// Queues creation at an insertion position evaluated when the command executes.
    pub fn insert(
        &mut self,
        parent: NodeId,
        index: usize,
        style: Style,
    ) -> Result<NodeId, UiError> {
        self.create(parent, Some(index), style)
    }
    fn create(
        &mut self,
        parent: NodeId,
        index: Option<usize>,
        style: Style,
    ) -> Result<NodeId, UiError> {
        if !self.buffer.accepting {
            return Err(UiError::QueueClosed);
        }
        let reservation = Reservation::new(&self.identities)?;
        let id = reservation.id;
        self.buffer.push(Command::Create {
            reservation,
            parent,
            index,
            style,
        })?;
        Ok(id)
    }
    /// Queues a validated style replacement.
    pub fn set_style(&mut self, id: NodeId, style: Style) {
        self.push(Command::Style(id, style));
    }
    /// Queues a typed style transition at this input event's time.
    pub fn transition_style(
        &mut self,
        id: NodeId,
        style: Style,
        spec: oxiview_style::motion::MotionSpec,
    ) {
        self.push(Command::TransitionStyle(id, style, spec));
    }
    /// Queues a clamped viewport offset and interrupts the current scroll gesture.
    pub fn set_scroll_offset(&mut self, id: NodeId, offset: Point) {
        self.push(Command::ScrollOffset(id, offset));
    }
    /// Queues replacement of node-local painting content.
    pub fn set_content(&mut self, id: NodeId, content: Vec<Primitive>) {
        self.push(Command::Content(id, content));
    }
    /// Queues replacement of a text node's source string and invalidates measurement.
    pub fn set_text(&mut self, id: NodeId, text: impl Into<String>) {
        self.set_rich_text(id, RichText::plain(text.into()));
    }
    /// Queues a rich-text content replacement.
    pub fn set_rich_text(&mut self, id: NodeId, text: RichText) {
        self.push(Command::Text(id, text));
    }
    /// Queues replacement of the node-owned pointer handler.
    pub fn set_pointer_handler(
        &mut self,
        id: NodeId,
        handler: impl FnMut(&UiPointerEvent, &UiTree, &mut UiCommands) + 'static,
    ) {
        self.push(Command::Handler(id, Box::new(handler)));
    }
    /// Queues complete subtree removal.
    pub fn remove(&mut self, id: NodeId) {
        self.push(Command::Remove(id));
    }
    /// Queues descendant removal while retaining the specified parent.
    pub fn clear(&mut self, id: NodeId) {
        self.push(Command::Clear(id));
    }
    /// Queues a subtree move, using an insertion index after conceptual detachment.
    pub fn reparent(&mut self, id: NodeId, parent: NodeId, index: usize) {
        self.push(Command::Reparent(id, parent, index));
    }
    /// Queues capture acquisition. Another holder must release explicitly first.
    pub fn capture(&mut self, id: NodeId) {
        self.push(Command::Capture(id));
    }
    /// Queues release by this holder. Already released capture is a no-op.
    pub fn release_capture(&mut self, id: NodeId) {
        self.push(Command::Release(id));
    }
    /// Queues hiding or showing this subtree without removing its nodes.
    pub fn set_visible(&mut self, id: NodeId, visible: bool) {
        self.push(Command::Visible(id, visible));
    }
    /// Requests focus using eligibility at the command's turn.
    pub fn focus(&mut self, id: NodeId) {
        self.push(Command::Focus(id));
    }
    /// Queues clearing logical focus.
    pub fn clear_focus(&mut self) {
        self.push(Command::ClearFocus(self.root));
    }
    /// Queues a change of focus eligibility.
    pub fn set_focus_policy(&mut self, id: NodeId, policy: FocusPolicy) {
        self.push(Command::FocusPolicy(id, policy));
    }
    /// Queues a preferred return target for focus recovery in this subtree.
    pub fn set_focus_return_target(&mut self, id: NodeId, target: Option<NodeId>) {
        self.push(Command::FocusReturn(id, target));
    }
    /// Queues a change of the disabled state inherited by this subtree.
    pub fn set_disabled(&mut self, id: NodeId, disabled: bool) {
        self.push(Command::Disabled(id, disabled));
    }
    /// Queues replacement of the Keymap for this focus context.
    pub fn set_keymap(&mut self, id: NodeId, keymap: Keymap) {
        self.push(Command::Keymap(id, keymap));
    }
    /// Queues an invocation on the designated live node.
    pub fn invoke_action(&mut self, target: NodeId, action: impl Into<String>) {
        self.push(Command::InvokeAction(target, action.into()));
    }
    /// Queues a typed attachment on a node. Validation runs when the batch drains.
    pub fn set_attachment<T: 'static>(&mut self, id: NodeId, value: T) -> Result<(), UiError> {
        if !self.buffer.accepting {
            return Err(UiError::QueueClosed);
        }
        self.buffer.push(Command::SetAttachment(
            id,
            Box::new(move |tree| tree.set_attachment(id, value).map(|_| ())),
        ))
    }
    /// Queues removal of one typed attachment. Validation runs when the batch drains.
    pub fn remove_attachment<T: 'static>(&mut self, id: NodeId) -> Result<(), UiError> {
        if !self.buffer.accepting {
            return Err(UiError::QueueClosed);
        }
        self.buffer.push(Command::RemoveAttachment(
            id,
            Box::new(move |tree| tree.remove_attachment::<T>(id).map(|_| ())),
        ))
    }
    /// Queues an arbitrary retained-tree update executed within `id`'s reactive scope.
    pub fn update(
        &mut self,
        id: NodeId,
        callback: impl FnOnce(&mut UiTree) -> Result<(), UiError> + 'static,
    ) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.run_node_update(id, callback)),
        ));
    }
    /// Stops remaining ancestors of the current event without discarding commands.
    pub fn stop_propagation(&mut self) {
        self.stop = true;
    }
    pub(super) fn push(&mut self, command: Command) {
        let command = if self.buffer.accepting {
            command
        } else {
            Command::Rejected(command.node(), UiError::QueueClosed)
        };
        if self.buffer.push(command).is_err() {
            self.buffer.failed.set(true);
        }
    }
}

#[derive(Default)]
pub(super) struct Work {
    pub(super) result: UiDispatchResult,
    pub(super) commands: usize,
    pub(super) deleted_options: HashMap<NodeId, bool>,
}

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

    pub(super) fn run_node_update(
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
            Err(error) => Err(super::reactive_error(error)),
        };
        let update_hover_pending = self.spatial.scroll_input.hover_pending;
        saved_queue.append(&mut self.commands.queue);
        self.commands.queue = saved_queue;
        self.spatial.scroll_input.hover_pending = saved_hover_pending || update_hover_pending;
        result
    }

    pub(super) fn direct_command(&mut self, command: Command) -> Result<(), UiError> {
        let mut handler = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
        let mut work = Work::default();
        self.apply(command, &mut handler, &mut work)?;
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(&mut handler, &mut work)?;
        }
        self.publish_pointer_cursor();
        Ok(())
    }

    pub(super) fn direct_interaction<T>(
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
        self.finish_input(&mut observer, &mut work)?;
        self.layout_for_input(viewport, &mut observer, &mut work)?;
        if self.spatial.scroll_input.hover_pending {
            self.finish_input(&mut observer, &mut work)?;
        }
        self.publish_pointer_cursor();
        work.result.changed = self.visual.paint_dirty;
        Ok(work.result)
    }

    pub(super) fn settle_interaction_styles(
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

    pub(super) fn enqueue(&mut self, commands: UiCommands) -> Result<(), UiError> {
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

    pub(super) fn collect_mailbox(&mut self) -> Result<(), UiError> {
        let pending = self.commands.mailbox.take_pending()?;
        self.push_batch(pending, true)
    }

    pub(super) fn push_batch(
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

    pub(super) fn finish_input(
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

    pub(super) fn apply(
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
            Command::Visible(id, visible) => {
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
            Command::Remove(id) => {
                self.validate_remove(id)?;
                self.cleanup(id, true, handler, work)?;
                self.remove_raw(id)
            }
            Command::Clear(id) => {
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
            Command::Reparent(id, parent, index) => {
                let (old_parent, old_index) = self.validate_reparent(id, parent, index)?;
                if old_parent == parent && old_index == index {
                    return Ok(());
                }
                let parent_suppressed = self.suppressed(parent)?;
                let parent_disabled = self.effectively_disabled(parent)?;
                let parent_inert =
                    !self.is_overlay_node(id) && self.is_inert_by_modal(parent, None)?;
                let inherited_disabled_changed = parent != old_parent
                    && parent_disabled != self.effectively_disabled(old_parent)?;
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
            Command::Capture(id) => {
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
            Command::Release(id) => {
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

    pub(super) fn publish_report(
        &mut self,
        report: UiBatchReport,
        notify: bool,
        accepting: bool,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if notify && let Some(callback) = self.commands.report_handler.as_ref().cloned() {
            let mut commands = UiCommands::new(self);
            commands.buffer = super::mailbox::CommandBuffer::new(accepting);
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

    pub(super) fn cancel_queue(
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
