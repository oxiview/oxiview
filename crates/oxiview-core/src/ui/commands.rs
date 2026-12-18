//! Deferred mutation commands, batch reports, and FIFO validation.

mod execution;

use super::pointer::{Handler, NodeHandler, UiPointerEvent};
use super::{
    FocusPolicy, Keymap, NodeId, Reservation, UiDiagnostics, UiError, UiTree,
    mailbox::UiCommandSender,
};
use oxiview_base::Point;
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
    /// Framework clipboard routing consumed this clipboard reply.
    pub clipboard_handled: bool,
    /// Completed and canceled command batches, in execution order.
    pub reports: Vec<UiBatchReport>,
}

type AttachmentUpdate = Box<dyn FnOnce(&mut super::UiTree) -> Result<(), UiError>>;

pub(super) enum Command {
    // Keep a complete style out of the inline payload of every queued mutation.
    Create {
        reservation: Reservation,
        parent: NodeId,
        index: Option<usize>,
        style: Box<Style>,
    },
    Style(NodeId, Box<Style>),
    TransitionStyle(NodeId, Box<Style>, oxiview_style::motion::MotionSpec),
    ScrollOffset(NodeId, Point),
    FramePolicy(NodeId, oxiview_platform::FramePolicy),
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
    SetOverlay(NodeId, Option<super::OverlayOptions>),
    DismissHandler(NodeId, Option<Box<super::overlay::DismissHandler>>),
    SetAttachment(NodeId, AttachmentUpdate),
    RemoveAttachment(NodeId, AttachmentUpdate),
}

impl Command {
    pub(super) fn node(&self) -> NodeId {
        match self {
            Self::Create { reservation, .. } => reservation.id,
            Self::Style(id, _)
            | Self::TransitionStyle(id, _, _)
            | Self::ScrollOffset(id, _)
            | Self::FramePolicy(id, _)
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
}

// Scope checks belong to the queue. Carry the owner alongside the mutation
// so a binding does not need a second, boxed command for every signal write.
pub(super) enum QueuedCommand {
    Explicit(Command),
    Binding(Owner, Command),
    CanceledBinding,
}

impl From<Command> for QueuedCommand {
    fn from(command: Command) -> Self {
        Self::Explicit(command)
    }
}

impl QueuedCommand {
    fn into_active(self) -> Result<Option<Command>, UiError> {
        match self {
            Self::Explicit(command) => Ok(Some(command)),
            Self::CanceledBinding => Ok(None),
            Self::Binding(owner, command) => match owner.run(|| Ok(())) {
                Ok(()) => Ok(Some(command)),
                Err(ReactiveError::Disposed) => Ok(None),
                Err(error) => Err(UiError::Reactive(error.to_string())),
            },
        }
    }
}

pub(super) struct Batch {
    number: u64,
    commands: Vec<QueuedCommand>,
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
            style: Box::new(style),
        })?;
        Ok(id)
    }
    /// Queues a validated style replacement.
    pub fn set_style(&mut self, id: NodeId, style: Style) {
        self.push(Command::Style(id, Box::new(style)));
    }
    /// Queues a typed style transition at this input event's time.
    pub fn transition_style(
        &mut self,
        id: NodeId,
        style: Style,
        spec: oxiview_style::motion::MotionSpec,
    ) {
        self.push(Command::TransitionStyle(id, Box::new(style), spec));
    }
    /// Queues a clamped viewport offset and interrupts the current scroll gesture.
    pub fn set_scroll_offset(&mut self, id: NodeId, offset: Point) {
        self.push(Command::ScrollOffset(id, offset));
    }
    /// Queues a window display policy change in this callback's command order.
    pub fn set_frame_policy(&mut self, policy: oxiview_platform::FramePolicy) {
        self.push(Command::FramePolicy(self.root, policy));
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
