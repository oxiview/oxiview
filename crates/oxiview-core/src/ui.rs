//! Retained UI ownership, layout projection, painting, and input routing.

mod action;
mod arena;
mod commands;
mod composition;
mod diagnostics;
mod editable;
mod external_texture;
pub use external_texture::ExternalTextureSource;
mod focus;
mod frame_clock;
mod image;
mod inspect;
mod interaction;
mod keyboard;
mod keymap;
mod layers;
mod layout;
mod mailbox;
mod mask_and_ref;
mod motion;
mod native_views;
mod overlay;
mod paint;
mod pointer;
mod presence;
mod scroll;
mod semantics;
mod sparse;
mod spatial;
mod text;
mod theme;
mod underlay;
mod view;
mod visual;
pub use action::{Action, ActionEvent, ActionSource};
pub use commands::{UiBatchReport, UiCommandOutcome, UiCommands, UiDispatchResult};
pub use diagnostics::UiDiagnostics;
pub use editable::{Editable, EditorInputError, EditorWindowState, editable_text};
pub use focus::{FocusEvent, FocusEventKind, FocusPolicy};
pub use image::{ImageFit, ImageView, image, image_mask};
pub use inspect::{
    BoxModel, InspectHighlight, InspectNode, InspectNodeKind, InspectOptions, InspectSnapshot,
    InspectStateFlags, InspectStyleSummary,
};
pub use keyboard::KEY_SEQUENCE_TIMEOUT;
pub use keymap::{KeyBinding, KeyChord, Keymap, KeymapError, ShortcutKey};
pub use mailbox::UiCommandSender;
pub use motion::{AnimationStatus, ReducedMotionPolicy};
pub use overlay::{
    AnchorPlacement, AnchoredPlacement, DismissReason, OverlayLayer, OverlayOptions,
    OverlayPlacement, PointPlacement, ViewportAlign, ViewportPlacement,
};
pub use pointer::{PointerEventKind, UiPointerEvent};
pub use presence::{PresenceSpec, presence_show};
pub use scroll::{ScrollAxes, ScrollState};
pub use semantics::{CheckedState, NodeSemantics, NumericSemantics, SemanticRole};
pub use text::{InlineView, rich_text, rich_text_inlines, text};
pub use theme::PreferenceSignals;
pub use view::{View, component, for_each, keyed_for, node, show};

use arena::{Identities, Node, Reservation};
use oxiview_base::Size;
use oxiview_layout::{AvailableSpace, Dimensions, IncrementalTaffyLayout, LayoutBox};
use oxiview_scene::Primitive;
use oxiview_style::{Display, Style};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_DEPTH: usize = oxiview_layout::MAX_LAYOUT_DEPTH;
static NEXT_TREE: AtomicU64 = AtomicU64::new(1);

fn allocate_tree_owner(counter: &AtomicU64) -> Result<u64, UiError> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| UiError::IdentityExhausted)
}

/// Opaque identity of a UI node, distinct from a painting Scene identity.
///
/// ```compile_fail
/// use oxiview_core::NodeId;
///
/// let _ = NodeId { owner: 1, slot: 0, generation: 1 };
/// ```
///
/// ```compile_fail
/// use oxiview_core::{UiError, UiTree};
///
/// fn add_retained_child(tree: &mut UiTree, parent: oxiview_scene::NodeId) -> Result<(), UiError> {
///     tree.append(parent, oxiview_style::Style::default()).map(|_| ())
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    owner: u64,
    slot: usize,
    generation: u64,
}

/// Rejected UI operations; no platform or layout-engine types escape this boundary.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UiError {
    /// A native view is invalid or already leased by a mount.
    #[error("native view unavailable: {0:?}")]
    NativeViewUnavailable(oxiview_base::NativeViewId),
    /// A live node already owns this window's underlay.
    #[error("window already has an underlay")]
    DuplicateUnderlay,
    /// The identity belongs to another UI tree.
    #[error("node belongs to another UI tree")]
    ForeignNode,
    /// The identity was removed, canceled, or never allocated.
    #[error("node identity is no longer valid")]
    StaleNode,
    /// A creation command reserved the identity but has not created its node yet.
    #[error("node has not been created yet")]
    NotYetCreated,
    /// This tree has been closed.
    #[error("UI tree is closed")]
    Closed,
    /// A unique owner, slot generation, or batch number could not be allocated.
    #[error("UI identities exhausted")]
    IdentityExhausted,
    /// The root cannot be removed or reparented.
    #[error("the UI root cannot be removed or reparented")]
    RootOperation,
    /// Child insertion indices are evaluated after conceptual removal for moves.
    #[error("child index {index} exceeds insertion length {len}")]
    ChildIndex {
        /// Requested insertion index.
        index: usize,
        /// Inclusive maximum insertion index.
        len: usize,
    },
    /// A reparenting operation would introduce a cycle.
    #[error("UI edit would create a cycle")]
    Cycle,
    /// Retained tree depth and component construction nesting are bounded.
    #[error("UI tree exceeds its supported depth")]
    DepthLimit,
    /// The viewport must have finite, nonnegative dimensions.
    #[error("invalid UI viewport or scale")]
    InvalidViewport,
    /// A scroll offset or content extent contains invalid coordinates.
    #[error("invalid scroll geometry")]
    InvalidScrollGeometry,
    /// The retained node has no configured scroll content extent.
    #[error("node is not a scroll viewport")]
    ScrollUnavailable,
    /// Style validation rejected an edit.
    #[error("invalid style: {0}")]
    Style(String),
    /// The owned layout port rejected preparation.
    #[error("layout failed: {0}")]
    Layout(String),
    /// An external producer failed during the frame turn.
    #[error("external texture preparation failed: {0}")]
    ExternalTexture(String),
    /// The owned scene port rejected painting content.
    #[error("scene preparation failed: {0}")]
    Scene(#[from] oxiview_scene::Error),
    /// Capture requires a live, unsuppressed node and at least one pressed button.
    #[error("pointer capture is unavailable for this node")]
    CaptureUnavailable,
    /// Existing capture must be explicitly released before another node acquires it.
    #[error("pointer capture is already owned by another node")]
    CaptureOwned,
    /// This live node cannot receive logical focus.
    #[error("focus is unavailable for this node")]
    FocusUnavailable,
    /// Action registration requires a nonempty identifier.
    #[error("Action identifier is empty")]
    InvalidAction,
    /// This node does not expose the requested Action or is ineligible.
    #[error("Action {0:?} is unavailable for this node")]
    ActionUnavailable(String),
    /// A bounded input processing budget was exhausted.
    #[error("UI command or event processing budget exceeded")]
    BudgetExceeded,
    /// A queued command was canceled when its tree closed.
    #[error("UI command canceled because its queue closed")]
    QueueClosed,
    /// An internal reservation is already borrowed by another operation.
    #[error("UI identity reservation is already in use")]
    ReservationBusy,
    /// A deferred command buffer is already borrowed.
    #[error("UI command buffer is already in use")]
    CommandBufferBusy,
    /// A node callback attempted reentrant use of the same mutable callback.
    #[error("UI handler is already in use")]
    HandlerBusy,
    /// A reactive binding or scope operation failed.
    #[error("reactive UI operation failed: {0}")]
    Reactive(String),
    /// A keyed list contains duplicate keys.
    #[error("keyed children require unique keys")]
    DuplicateKey,
    /// Component construction returned an invalid view.
    #[error("view construction failed: {0}")]
    View(String),
    /// Text shaping, font selection, or glyph generation failed.
    #[error("text preparation failed: {0}")]
    Text(String),
    /// Intrinsic measurement cache versions cannot advance without wrapping.
    #[error("UI measurement revision exhausted")]
    RevisionExhausted,
}

/// Intrinsic leaf measurement using only owned layout-port values.
pub trait NodeMeasure {
    /// Returns intrinsic content dimensions under the supplied constraints.
    fn measure(
        &self,
        known: Dimensions<Option<f64>>,
        available: Dimensions<AvailableSpace>,
    ) -> Dimensions<f64>;

    /// Returns the first baseline from the content top at the final content width.
    /// The default delegates baseline synthesis to the layout engine.
    fn first_baseline(&self, _content_width: f64) -> Option<f64> {
        None
    }
}
impl<F> NodeMeasure for F
where
    F: Fn(Dimensions<Option<f64>>, Dimensions<AvailableSpace>) -> Dimensions<f64>,
{
    fn measure(
        &self,
        known: Dimensions<Option<f64>>,
        available: Dimensions<AvailableSpace>,
    ) -> Dimensions<f64> {
        self(known, available)
    }
}

/// One window's retained UI tree. All methods run on its window thread.
///
/// Direct edits support initial construction. During interaction, use the
/// command buffer supplied by [`UiTree::dispatch`] so lifecycle notifications
/// and mutation ordering remain observable by the same callback.
pub struct UiTree {
    pending_mask: Option<NodeId>,
    inline_paragraphs: HashMap<usize, NodeId>,
    arena: arena::Arena,
    visual: visual::VisualState,
    spatial: spatial::SpatialState,
    interaction: interaction::InteractionSystem,
    commands: commands::CommandBus,
}

impl UiTree {
    /// Creates a tree and its persistent root.
    /// Interaction-state transitions follow the window options active on this thread.
    pub fn new() -> Result<Self, UiError> {
        Self::with_options(oxiview_window::WindowRunOptions::active())
    }

    /// Creates a tree and its persistent root using explicit window options.
    /// `options.state_transitions_enabled` is applied directly.
    pub fn with_options(options: oxiview_window::WindowRunOptions) -> Result<Self, UiError> {
        let owner = allocate_tree_owner(&NEXT_TREE)?;
        let identities = Rc::new(RefCell::new(Identities {
            owner,
            slots: Vec::new(),
            free: Vec::new(),
            closed: false,
        }));
        let reservation = Reservation::new(&identities)?;
        let root = reservation.id;
        let scope = oxiview_reactive::Scope::new().map_err(reactive_error)?;
        let theme = scope
            .owner()
            .run(theme::ThemeState::new)
            .map_err(reactive_error)?;
        identities
            .try_borrow_mut()
            .map_err(|_| UiError::ReservationBusy)?
            .commit(root)?;
        let node = Node {
            id: root,
            parent: None,
            children: Vec::new(),
            style: Style::default(),
            layout: LayoutBox::default(),
            mounted_at_layout: 0,
            intrinsic: Size::default(),
            content_revision: 1,
            content: Vec::new(),
            painting: None,
            scopes: vec![scope],
            focus_policy: FocusPolicy::None,
            disabled: false,
            hidden: false,
        };
        let mailbox = UiCommandSender::new(Rc::clone(&identities));
        Ok(Self {
            pending_mask: None,
            inline_paragraphs: HashMap::new(),
            arena: arena::Arena {
                owner,
                root,
                identities,
                nodes: vec![Some(node)],
                measures: sparse::SparseColumn::new(),
                semantics: sparse::SparseColumn::new(),
                texts: sparse::SparseColumn::new(),
                attachments: sparse::SparseColumn::new(),
                debug_names: sparse::SparseColumn::new(),
                closing: false,
                closed: false,
            },
            visual: visual::VisualState {
                theme,
                node_styles: sparse::SparseColumn::new(),
                style_motion: motion::StyleMotion::new(options.state_transitions_enabled),
                composites: sparse::SparseColumn::new(),
                alpha_masks: sparse::SparseColumn::new(),
                subtree_references: sparse::SparseColumn::new(),
                reference_counts: sparse::SparseColumn::new(),
                layers: layers::Layers::default(),
                external: Default::default(),
                native_views: Default::default(),
                underlay: None,
                paint_cache: None,
                paint_dirty: true,
                inspector_highlight: None,
                frame_clock: frame_clock::FrameClock::default(),
                text_system: std::cell::OnceCell::new(),
                mounting_text_system: None,
            },
            spatial: spatial::SpatialState {
                engine: IncrementalTaffyLayout::default(),
                viewport: Size::default(),
                layout_dirty: true,
                layout_changes: HashMap::new(),
                layout_observers: Default::default(),
                viewports: sparse::SparseColumn::new(),
                scroll_signals: RefCell::new(sparse::SparseColumn::new()),
                scroll_listeners: sparse::SparseColumn::new(),
                scroll_input: scroll::ScrollInput::default(),
                overlays: overlay::OverlayState::default(),
            },
            interaction: interaction::InteractionSystem {
                pointer: pointer::PointerState::default(),
                handlers: sparse::SparseColumn::new(),
                node_interactions: sparse::SparseColumn::new(),
                interaction_signals: RefCell::new(sparse::SparseColumn::new()),
                editors: sparse::SparseColumn::new(),
                state: interaction::Interaction::default(),
                disabled_nodes: 0,
                activation_nodes: 0,
            },
            commands: commands::CommandBus {
                queue: VecDeque::new(),
                mailbox,
                report_handler: None,
                next_batch: 1,
                diagnostics: UiDiagnostics::default(),
            },
        })
    }
    /// Returns the stable root identity.
    pub fn root(&self) -> NodeId {
        self.arena.root
    }
    /// Copies cumulative committed-work counters without causing any work.
    pub fn diagnostics(&self) -> UiDiagnostics {
        self.commands.diagnostics
    }
    /// Whether this ID currently identifies a live node in this tree.
    pub fn contains(&self, id: NodeId) -> bool {
        self.node(id).is_ok()
    }
    /// Returns the number of live nodes, including the root.
    pub fn len(&self) -> usize {
        self.arena
            .nodes
            .iter()
            .filter(|node| node.is_some())
            .count()
    }
    /// Whether the tree has no live nodes, which occurs only after closure.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Returns ordered child identities.
    pub fn children(&self, id: NodeId) -> Result<&[NodeId], UiError> {
        Ok(&self.node(id)?.children)
    }
    /// Returns the parent, or None for the root.
    pub fn parent(&self, id: NodeId) -> Result<Option<NodeId>, UiError> {
        Ok(self.node(id)?.parent)
    }
    /// Reads the effective retained style. Reserved identities report `NotYetCreated`.
    pub fn style(&self, id: NodeId) -> Result<&Style, UiError> {
        Ok(&self.node(id)?.style)
    }
    /// Appends a newly created node under a live parent.
    pub fn append(&mut self, parent: NodeId, style: Style) -> Result<NodeId, UiError> {
        let index = self.node(parent)?.children.len();
        self.insert(parent, index, style)
    }
    /// Creates and mounts a node at a zero-based insertion position.
    pub fn insert(
        &mut self,
        parent: NodeId,
        index: usize,
        style: Style,
    ) -> Result<NodeId, UiError> {
        let reservation = Reservation::new(&self.arena.identities)?;
        let id = reservation.id;
        self.insert_reserved(id, parent, index, style)?;
        Ok(id)
    }
    /// Updates a style atomically; returns whether visual work was invalidated.
    pub fn set_style(&mut self, id: NodeId, style: Style) -> Result<bool, UiError> {
        let mut handler = |_: &UiPointerEvent, _: &UiTree, _: &mut UiCommands| {};
        let mut work = commands::Work::default();
        let changed = self.set_local_style(id, style, &mut handler, &mut work)?;
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(&mut handler, &mut work)?;
        }
        self.publish_pointer_cursor();
        Ok(changed)
    }
    fn apply_style(&mut self, id: NodeId, style: Style) -> Result<bool, UiError> {
        let node = self.node(id)?;
        let composite = self.style_composite_changed(node, &style);
        let old = &node.style;
        let layout = old.layout != style.layout;
        let insets_changed = old.layout.padding != style.layout.padding
            || old.layout.border_width != style.layout.border_width;
        let box_geometry = old.border_radii != style.border_radii
            || old.layout.border_width != style.layout.border_width
            || old.overflow != style.overflow;
        let rebuild = box_geometry || old.z_index != style.z_index;
        let background = old.background != style.background
            || old.background_gradient != style.background_gradient;
        let border =
            old.border_color != style.border_color || old.border_gradient != style.border_gradient;
        let shadow = old.box_shadow != style.box_shadow;
        let draws_changed = background || border || shadow;
        if !(layout || rebuild || draws_changed || composite) && old == &style {
            self.image_style_applied(id, false, false)?;
            return Ok(false);
        }
        let suppression_changed =
            (old.layout.display == Display::None) != (style.layout.display == Display::None);
        let hiding = suppression_changed && style.layout.display == Display::None;
        if hiding {
            self.prepare_layout_motion()?;
        }
        let node = self.node_mut(id)?;
        node.style = style;
        if box_geometry {
            node.painting = None;
        }
        if layout {
            self.dirty_layout(id, true, false)?;
            if suppression_changed {
                self.invalidate_focus_order();
                self.refresh_repeating_rotations()?;
                self.refresh_animation_drivers()?;
                if hiding {
                    self.capture_hidden_layout_motion()?;
                }
            }
        } else if rebuild {
            self.dirty_paint();
        } else {
            if composite {
                self.dirty_composite(id);
            }
            if draws_changed && let Some(draws) = self.dirty_draws(id) {
                draws.background |= background;
                draws.border |= border;
                draws.box_shadow |= shadow;
            }
        }
        self.image_style_applied(id, box_geometry, insets_changed)?;
        Ok(layout || rebuild || draws_changed || composite)
    }
    /// Sets intrinsic leaf content size, invalidating its layout.
    pub fn set_intrinsic_size(&mut self, id: NodeId, size: Size) -> Result<(), UiError> {
        validate_viewport(size)?;
        if self.node(id)?.intrinsic != size {
            self.bump_measure_revision(id)?;
            self.node_mut(id)?.intrinsic = size;
        }
        Ok(())
    }
    /// Installs an intrinsic leaf measurement callback.
    pub fn set_measure(
        &mut self,
        id: NodeId,
        measure: impl NodeMeasure + 'static,
    ) -> Result<(), UiError> {
        self.bump_measure_revision(id)?;
        self.arena.measures.insert(id.slot, Box::new(measure));
        Ok(())
    }
    /// Invalidates cached geometry after data used by custom measurement changes.
    pub fn invalidate_measure(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        if let Some(text) = self.arena.texts.get(id.slot).cloned() {
            text.invalidate()?;
            self.node_mut(id)?.painting = None;
        }
        self.bump_measure_revision(id)
    }
    /// Replaces node-local custom Scene primitives, drawn after its box background.
    pub fn set_content(&mut self, id: NodeId, content: Vec<Primitive>) -> Result<(), UiError> {
        let retained_layer = !self.visual.layers.is_empty() && self.enclosing_layer(id).is_some();
        let node = self.node_mut(id)?;
        if node.content != content {
            // DrawHandles::replace can append and remove draws inside an existing
            // content transform. Only crossing empty can change that transform.
            let same_scope = node.content.is_empty() == content.is_empty();
            node.content = content;
            if same_scope || retained_layer {
                if let Some(draws) = self.dirty_draws(id) {
                    draws.custom = true;
                }
            } else {
                node.painting = None;
                self.dirty_paint();
            }
        }
        Ok(())
    }
    /// Stores a typed value on a live node, replacing any previous value of that type.
    ///
    /// The value moves with the node and is released in child-before-parent order
    /// when the node is removed or the tree is destroyed.
    pub fn set_attachment<T: 'static>(
        &mut self,
        id: NodeId,
        value: T,
    ) -> Result<Option<T>, UiError> {
        self.node(id)?;
        Ok(self
            .arena
            .attachments
            .get_or_insert_with(id.slot, sparse::NodeAttachments::default)?
            .insert(value))
    }
    /// Reads one typed attachment from a live node.
    pub fn attachment<T: 'static>(&self, id: NodeId) -> Result<Option<&T>, UiError> {
        self.node(id)?;
        Ok(self
            .arena
            .attachments
            .get(id.slot)
            .and_then(sparse::NodeAttachments::get))
    }
    /// Borrows one typed attachment from a live node for modification.
    pub fn attachment_mut<T: 'static>(&mut self, id: NodeId) -> Result<Option<&mut T>, UiError> {
        self.node(id)?;
        Ok(self
            .arena
            .attachments
            .get_mut(id.slot)
            .and_then(sparse::NodeAttachments::get_mut))
    }
    /// Removes one typed attachment. An emptied attachment map drops its column slot.
    pub fn remove_attachment<T: 'static>(&mut self, id: NodeId) -> Result<Option<T>, UiError> {
        self.node(id)?;
        let removed = self
            .arena
            .attachments
            .get_mut(id.slot)
            .and_then(sparse::NodeAttachments::remove);
        if self
            .arena
            .attachments
            .get(id.slot)
            .is_some_and(sparse::NodeAttachments::is_empty)
        {
            self.arena.attachments.remove(id.slot);
        }
        Ok(removed)
    }
    /// Removes an ordinary subtree. Interaction-time edits should use UiCommands.
    pub fn remove(&mut self, id: NodeId) -> Result<(), UiError> {
        self.direct_command(commands::Command::Remove(id))
    }
    /// Removes all descendants of a node, preserving that node's identity and state.
    pub fn clear(&mut self, id: NodeId) -> Result<(), UiError> {
        self.direct_command(commands::Command::Clear(id))
    }
    /// Moves a complete subtree using destination indices after conceptual removal.
    pub fn reparent(&mut self, id: NodeId, parent: NodeId, index: usize) -> Result<(), UiError> {
        self.direct_command(commands::Command::Reparent(id, parent, index))
    }
    fn reparent_raw(
        &mut self,
        id: NodeId,
        parent: NodeId,
        index: usize,
        old_parent: NodeId,
        old_index: usize,
    ) -> Result<(), UiError> {
        if old_parent == parent && old_index == index {
            return Ok(());
        }
        let has_overlays = !self.spatial.overlays.is_empty();
        let was_in_base = !has_overlays
            || (!self.is_overlay_node(old_parent) && !self.has_overlay_ancestor(old_parent)?);
        let now_in_base = !has_overlays
            || (!self.is_overlay_node(parent) && !self.has_overlay_ancestor(parent)?);
        if old_parent != parent {
            self.outer_scope_owner(id)?
                .adopt(self.lifetime_owner(parent)?)
                .map_err(reactive_error)?;
            self.prepare_layout_reparent(id)?;
        }
        self.node_mut(old_parent)?.children.remove(old_index);
        self.node_mut(parent)?.children.insert(index, id);
        self.node_mut(id)?.parent = Some(parent);
        self.invalidate_focus_order();
        if old_parent == parent {
            self.dirty_layout(parent, false, true)?;
        } else if was_in_base && now_in_base {
            self.dirty_layout(parent, false, true)?;
            self.dirty_layout(old_parent, false, true)?;
            self.dirty_layout(id, false, false)?;
            self.refresh_repeating_rotations()?;
            self.refresh_animation_drivers()?;
        } else {
            if now_in_base {
                self.dirty_layout(parent, false, true)?;
                self.restore_subtree_to_base_layout(id)?;
            } else if was_in_base {
                self.dirty_layout(old_parent, false, true)?;
                self.retire_subtree_from_base_layout(id)?;
            }
            self.spatial.overlays.dirty = true;
            self.invalidate_paint_geometry();
            self.refresh_repeating_rotations()?;
            self.refresh_animation_drivers()?;
        }
        Ok(())
    }
    /// Returns the current capture holder.
    pub fn capture_holder(&self) -> Option<NodeId> {
        self.interaction.pointer.capture
    }
    /// Returns the innermost retained hover member, which may differ from geometry.
    pub fn hover_target(&self) -> Option<NodeId> {
        self.interaction.pointer.hover.last().copied()
    }
    /// Returns the retained root-to-target hover path.
    pub fn hover_path(&self) -> &[NodeId] {
        &self.interaction.pointer.hover
    }
    fn dirty_paint(&mut self) {
        if let Err(error) = self.refresh_pending_mask() {
            tracing::error!(%error, "mask foreground update failed");
        }
        self.set_paint_dirty(true);
        self.visual.paint_cache = None;
    }
    fn bump_measure_revision(&mut self, id: NodeId) -> Result<(), UiError> {
        if self.pending_mask == Some(id) {
            self.refresh_pending_mask()?;
        }
        let revision = self
            .node(id)?
            .content_revision
            .checked_add(1)
            .ok_or(UiError::RevisionExhausted)?;
        self.node_mut(id)?.content_revision = revision;
        self.invalidate_inline_measure_proxy(id)?;
        self.dirty_layout(id, false, false)
    }
    fn validate_style(&self, style: &Style) -> Result<(), UiError> {
        style
            .validate()
            .map_err(|error| UiError::Style(error.to_string()))
    }
}

impl Drop for UiTree {
    fn drop(&mut self) {
        let _ = self.commands.mailbox.close();
        let _ = self.commands.mailbox.take_pending();
        self.visual.paint_cache = None;
        if !self.arena.closed {
            match self.postorder(self.arena.root) {
                Ok(order) => {
                    for id in order {
                        self.purge_node_columns(id.slot);
                        if let Some(slot) = self.arena.nodes.get_mut(id.slot) {
                            drop(slot.take());
                        }
                    }
                }
                Err(error) => tracing::error!(%error, "UI teardown encountered invalid structure"),
            }
        }
        if let Ok(mut identities) = self.arena.identities.try_borrow_mut() {
            identities.closed = true;
        }
    }
}

fn reactive_error(error: oxiview_reactive::ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}

fn validate_viewport(size: Size) -> Result<(), UiError> {
    if !size.width().is_finite()
        || !size.height().is_finite()
        || size.width() < 0.0
        || size.height() < 0.0
    {
        return Err(UiError::InvalidViewport);
    }
    Ok(())
}

#[cfg(test)]
mod attachment_tests;
#[cfg(test)]
mod inspect_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod scroll_tests;
#[cfg(test)]
mod semantics_and_scroll_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tree_contract_tests;
