//! Arena identity, node slots, and topology storage.

use super::{
    FocusPolicy, MAX_DEPTH, NodeId, NodeMeasure, NodeSemantics, UiError, UiTree, focus::FocusScope,
    paint::NodePainting, reactive_error, sparse, text::TextNode,
};
use oxiview_base::Size;
use oxiview_layout::{LayoutBox, LayoutChange};
use oxiview_scene::Primitive;
use oxiview_style::{Display, Style};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IdentityState {
    Reserved,
    Live,
    Free,
    Retired,
}
pub(super) struct IdentitySlot {
    pub(super) generation: u64,
    pub(super) state: IdentityState,
}
pub(super) struct Identities {
    pub(super) owner: u64,
    pub(super) slots: Vec<IdentitySlot>,
    pub(super) free: Vec<usize>,
    pub(super) closed: bool,
}
impl Identities {
    pub(super) fn reserve(&mut self) -> Result<NodeId, UiError> {
        if self.closed {
            return Err(UiError::Closed);
        }
        let slot = if let Some(slot) = self.free.pop() {
            slot
        } else {
            let slot = self.slots.len();
            self.slots.push(IdentitySlot {
                generation: 1,
                state: IdentityState::Free,
            });
            slot
        };
        let entry = self.slots.get_mut(slot).ok_or(UiError::StaleNode)?;
        entry.state = IdentityState::Reserved;
        Ok(NodeId {
            owner: self.owner,
            slot,
            generation: entry.generation,
        })
    }
    fn state(&self, id: NodeId) -> Result<IdentityState, UiError> {
        if id.owner != self.owner {
            return Err(UiError::ForeignNode);
        }
        if self.closed {
            return Err(UiError::Closed);
        }
        let entry = self.slots.get(id.slot).ok_or(UiError::StaleNode)?;
        if entry.generation != id.generation
            || matches!(entry.state, IdentityState::Free | IdentityState::Retired)
        {
            return Err(UiError::StaleNode);
        }
        Ok(entry.state)
    }
    pub(super) fn commit(&mut self, id: NodeId) -> Result<(), UiError> {
        if self.state(id)? != IdentityState::Reserved {
            return Err(UiError::StaleNode);
        }
        self.slots.get_mut(id.slot).ok_or(UiError::StaleNode)?.state = IdentityState::Live;
        Ok(())
    }
    pub(super) fn release(&mut self, id: NodeId, reserved_only: bool) {
        if id.owner != self.owner {
            return;
        }
        let Some(entry) = self.slots.get_mut(id.slot) else {
            return;
        };
        if entry.generation != id.generation
            || (reserved_only && entry.state != IdentityState::Reserved)
            || matches!(entry.state, IdentityState::Free | IdentityState::Retired)
        {
            return;
        }
        if let Some(generation) = entry.generation.checked_add(1) {
            entry.generation = generation;
            entry.state = IdentityState::Free;
            self.free.push(id.slot);
        } else {
            entry.state = IdentityState::Retired;
        }
    }
}
pub(super) struct Reservation {
    pub(super) id: NodeId,
    pub(super) identities: Rc<RefCell<Identities>>,
}
impl Reservation {
    pub(super) fn new(identities: &Rc<RefCell<Identities>>) -> Result<Self, UiError> {
        let id = identities
            .try_borrow_mut()
            .map_err(|_| UiError::ReservationBusy)?
            .reserve()?;
        Ok(Self {
            id,
            identities: Rc::clone(identities),
        })
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        match self.identities.try_borrow_mut() {
            Ok(mut identities) => identities.release(self.id, true),
            Err(_) => {
                tracing::error!(?self.id, "reservation cleanup encountered an active identity borrow");
            }
        }
    }
}
pub(super) struct Node {
    pub(super) id: NodeId,
    pub(super) parent: Option<NodeId>,
    pub(super) children: Vec<NodeId>,
    pub(super) style: Style,
    pub(super) layout: LayoutBox,
    pub(super) mounted_at_layout: u64,
    pub(super) intrinsic: Size,
    pub(super) content_revision: u64,
    pub(super) content: Vec<Primitive>,
    pub(super) painting: Option<Box<NodePainting>>,
    pub(super) scopes: Vec<oxiview_reactive::Scope>,
    pub(super) focus_policy: FocusPolicy,
    pub(super) disabled: bool,
    pub(super) hidden: bool,
}

/// Identity slots, hot node records, and sparse columns owned by the arena.
pub(super) struct Arena {
    pub(super) owner: u64,
    pub(super) root: NodeId,
    pub(super) identities: Rc<RefCell<Identities>>,
    pub(super) nodes: Vec<Option<Node>>,
    pub(super) measures: sparse::SparseColumn<Box<dyn NodeMeasure>>,
    pub(super) semantics: sparse::SparseColumn<NodeSemantics>,
    pub(super) texts: sparse::SparseColumn<Rc<TextNode>>,
    pub(super) attachments: sparse::SparseColumn<sparse::NodeAttachments>,
    pub(super) debug_names: sparse::SparseColumn<String>,
    pub(super) closing: bool,
    pub(super) closed: bool,
}

impl UiTree {
    pub(super) fn insert_reserved(
        &mut self,
        id: NodeId,
        parent: NodeId,
        index: usize,
        style: Style,
    ) -> Result<(), UiError> {
        self.validate_insertion(parent, index, &style)?;
        let scope = self
            .lifetime_owner(parent)?
            .run(oxiview_reactive::Scope::new)
            .map_err(reactive_error)?;
        self.mount_reserved(id, parent, index, style, scope)
    }

    pub(super) fn validate_insertion(
        &self,
        parent: NodeId,
        index: usize,
        style: &Style,
    ) -> Result<(), UiError> {
        self.validate_style(style)?;
        let len = self.node(parent)?.children.len();
        if index > len {
            return Err(UiError::ChildIndex { index, len });
        }
        if self.depth(parent)? >= MAX_DEPTH {
            return Err(UiError::DepthLimit);
        }
        Ok(())
    }

    pub(super) fn append_scoped(
        &mut self,
        parent: NodeId,
        style: Style,
        scope: oxiview_reactive::Scope,
    ) -> Result<NodeId, UiError> {
        let index = self.node(parent)?.children.len();
        let reservation = Reservation::new(&self.arena.identities)?;
        let id = reservation.id;
        self.validate_insertion(parent, index, &style)?;
        self.mount_reserved(id, parent, index, style, scope)?;
        Ok(id)
    }

    pub(super) fn mount_reserved(
        &mut self,
        id: NodeId,
        parent: NodeId,
        index: usize,
        style: Style,
        scope: oxiview_reactive::Scope,
    ) -> Result<(), UiError> {
        if !self.spatial.overlays.nodes.is_empty() {
            for &ov in &self.spatial.overlays.nodes {
                if let Some(entry) = self.spatial.overlays.entries.get(ov.slot)
                    && entry.id == ov
                    && let super::OverlayPlacement::Anchored(anc) = entry.config.placement
                    && anc.anchor == id
                    && self.descendant(parent, ov)?
                {
                    return Err(UiError::Cycle);
                }
            }
        }
        self.arena
            .identities
            .try_borrow_mut()
            .map_err(|_| UiError::ReservationBusy)?
            .commit(id)?;
        if id.slot >= self.arena.nodes.len() {
            self.arena.nodes.resize_with(id.slot + 1, || None);
        }
        let slot = self
            .arena
            .nodes
            .get_mut(id.slot)
            .ok_or(UiError::StaleNode)?;
        *slot = Some(Node {
            id,
            parent: Some(parent),
            children: Vec::new(),
            style,
            layout: LayoutBox::default(),
            mounted_at_layout: self.visual.style_motion.layout_epoch(),
            intrinsic: Size::default(),
            content_revision: 1,
            content: Vec::new(),
            painting: None,
            scopes: vec![scope],
            focus_policy: FocusPolicy::None,
            disabled: false,
            hidden: false,
        });
        self.node_mut(parent)?.children.insert(index, id);
        self.invalidate_focus_order();
        self.dirty_layout(id, true, true)?;
        self.dirty_layout(parent, false, true)?;
        Ok(())
    }

    pub(super) fn check_node_owner(&self, id: NodeId) -> Result<(), UiError> {
        if id.owner != self.arena.owner {
            return Err(UiError::ForeignNode);
        }
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        Ok(())
    }

    pub(super) fn check_live_or_reserved(&self, id: NodeId) -> Result<(), UiError> {
        self.check_node_owner(id)?;
        let identities = self
            .arena
            .identities
            .try_borrow()
            .map_err(|_| UiError::ReservationBusy)?;
        match identities.state(id)? {
            IdentityState::Live | IdentityState::Reserved => Ok(()),
            IdentityState::Free | IdentityState::Retired => Err(UiError::StaleNode),
        }
    }

    pub(super) fn node(&self, id: NodeId) -> Result<&Node, UiError> {
        self.check_node_owner(id)?;
        if let Some(Some(node)) = self.arena.nodes.get(id.slot)
            && node.id == id
        {
            return Ok(node);
        }
        Err(Self::missing_node(&self.arena.identities, id))
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, UiError> {
        self.check_node_owner(id)?;
        if let Some(Some(node)) = self.arena.nodes.get_mut(id.slot)
            && node.id == id
        {
            return Ok(node);
        }
        Err(Self::missing_node(&self.arena.identities, id))
    }

    pub(super) fn missing_node(identities: &RefCell<Identities>, id: NodeId) -> UiError {
        let Ok(identities) = identities.try_borrow() else {
            return UiError::ReservationBusy;
        };
        match identities.state(id) {
            Ok(IdentityState::Reserved) => UiError::NotYetCreated,
            Ok(_) => UiError::StaleNode,
            Err(error) => error,
        }
    }

    pub(super) fn lifetime_owner(&self, id: NodeId) -> Result<oxiview_reactive::Owner, UiError> {
        self.node(id)?
            .scopes
            .first()
            .map(oxiview_reactive::Scope::owner)
            .ok_or_else(|| UiError::View("node lifetime scope is missing".into()))
    }

    pub(super) fn outer_scope_owner(&self, id: NodeId) -> Result<oxiview_reactive::Owner, UiError> {
        self.node(id)?
            .scopes
            .last()
            .map(oxiview_reactive::Scope::owner)
            .ok_or_else(|| UiError::View("node ownership scope is missing".into()))
    }

    pub(super) fn ancestors(&self, id: NodeId) -> impl Iterator<Item = Result<&Node, UiError>> {
        let mut next = Some(id);
        let mut depth = 0;
        std::iter::from_fn(move || {
            let id = next.take()?;
            if depth == MAX_DEPTH {
                return Some(Err(UiError::DepthLimit));
            }
            let node = self.node(id);
            if let Ok(node) = node {
                next = node.parent;
                depth += 1;
            }
            Some(node)
        })
    }

    pub(super) fn depth(&self, id: NodeId) -> Result<usize, UiError> {
        self.ancestors(id)
            .try_fold(0, |depth, node| node.map(|_| depth + 1))
    }

    pub(super) fn path(&self, id: NodeId) -> Result<Vec<NodeId>, UiError> {
        let mut path = Vec::new();
        for node in self.ancestors(id) {
            path.push(node?.id);
        }
        path.reverse();
        Ok(path)
    }

    pub(super) fn suppressed(&self, id: NodeId) -> Result<bool, UiError> {
        for node in self.ancestors(id) {
            let node = node?;
            if node.hidden || node.style.layout.display == Display::None {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn descendant(&self, id: NodeId, ancestor: NodeId) -> Result<bool, UiError> {
        for node in self.ancestors(id) {
            if node?.id == ancestor {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn validate_remove(&self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        if id == self.arena.root {
            return Err(UiError::RootOperation);
        }
        Ok(())
    }

    pub(super) fn validate_reparent(
        &self,
        id: NodeId,
        parent: NodeId,
        index: usize,
    ) -> Result<(NodeId, usize), UiError> {
        self.validate_remove(id)?;
        let node = self.node(id)?;
        let old_parent = node.parent.ok_or(UiError::RootOperation)?;
        let len = self
            .node(parent)?
            .children
            .len()
            .saturating_sub(usize::from(old_parent == parent));
        if index > len {
            return Err(UiError::ChildIndex { index, len });
        }
        let mut parent_depth = 0;
        for ancestor in self.ancestors(parent) {
            if ancestor?.id == id {
                return Err(UiError::Cycle);
            }
            parent_depth += 1;
        }
        if !self.spatial.overlays.nodes.is_empty() {
            for &ov in &self.spatial.overlays.nodes {
                if let Some(entry) = self.spatial.overlays.entries.get(ov.slot)
                    && entry.id == ov
                    && let super::OverlayPlacement::Anchored(anc) = entry.config.placement
                    && self.contains(anc.anchor)
                    && self.descendant(anc.anchor, id)?
                    && self.descendant(parent, ov)?
                {
                    return Err(UiError::Cycle);
                }
            }
        }
        if old_parent != parent && !self.visual.subtree_references.is_empty() {
            self.validate_reference_reparent(id, parent)?;
        }
        if old_parent != parent && parent_depth > self.depth(old_parent)? {
            let mut stack = vec![(id, parent_depth + 1)];
            while let Some((current, depth)) = stack.pop() {
                if depth > MAX_DEPTH {
                    return Err(UiError::DepthLimit);
                }
                for child in &self.node(current)?.children {
                    stack.push((*child, depth + 1));
                }
            }
        }
        let old_index = self
            .node(old_parent)?
            .children
            .iter()
            .position(|child| *child == id)
            .ok_or(UiError::StaleNode)?;
        if old_parent != parent {
            self.outer_scope_owner(id)?
                .can_adopt(self.lifetime_owner(parent)?)
                .map_err(reactive_error)?;
        }
        Ok((old_parent, old_index))
    }

    pub(super) fn postorder(&self, id: NodeId) -> Result<Vec<NodeId>, UiError> {
        let mut result = Vec::new();
        let mut stack = vec![(id, false)];
        while let Some((current, visited)) = stack.pop() {
            if visited {
                result.push(current);
            } else {
                stack.push((current, true));
                for child in self.node(current)?.children.iter().rev() {
                    stack.push((*child, false));
                }
            }
        }
        Ok(result)
    }

    pub(super) fn remove_raw(&mut self, id: NodeId) -> Result<(), UiError> {
        self.lose_interaction(FocusScope::Subtree(id))?;
        let order = self.postorder(id)?;
        let parent = self.node(id)?.parent.ok_or(UiError::RootOperation)?;
        self.node_mut(parent)?.children.retain(|child| *child != id);
        self.invalidate_focus_order();
        self.dirty_layout(parent, false, true)?;
        // Release the cache's drawing resources before disposing the nodes.
        self.visual.paint_cache = None;
        for current in order {
            self.forget_layout_motion(current)?;
            self.interaction
                .pointer
                .hover
                .retain(|hovered| *hovered != current);
            if self.interaction.pointer.capture == Some(current) {
                self.interaction.pointer.capture = None;
            }
            self.untrack_node_styles(current)?;
            self.forget_repeating_rotation(current);
            self.forget_animation_driver(current);
            self.forget_subtree_references_targeting(current);
            let has_activation = self
                .interaction
                .node_interactions
                .get(current.slot)
                .is_some_and(|interaction| interaction.activation.is_some());
            let (has_scroll, has_auto_scroll) = self
                .spatial
                .viewports
                .get(current.slot)
                .map_or((false, false), |vp| (true, vp.is_auto()));
            let node = self
                .arena
                .nodes
                .get_mut(current.slot)
                .and_then(Option::take);
            if node.as_ref().is_some_and(|node| node.disabled) {
                self.interaction.disabled_nodes -= 1;
            }
            if has_activation {
                self.interaction.activation_nodes -= 1;
            }
            if has_scroll {
                self.spatial.scroll_input.viewports -= 1;
            }
            if has_auto_scroll {
                self.spatial.scroll_input.auto_viewports -= 1;
            }
            self.purge_node_columns(current.slot);
            self.arena
                .identities
                .try_borrow_mut()
                .map_err(|_| UiError::ReservationBusy)?
                .release(current, false);
            if self.spatial.engine.contains_cached_node(current) {
                self.spatial
                    .layout_changes
                    .insert(current, LayoutChange::Remove);
            } else {
                // A creation removed before its first layout has no cached state to retire.
                self.spatial.layout_changes.remove(&current);
            }
            drop(node);
        }
        Ok(())
    }

    pub(super) fn purge_node_columns(&mut self, slot: usize) {
        self.visual.native_views.remove(slot);
        self.arena.measures.remove(slot);
        self.arena.semantics.remove(slot);
        self.arena.texts.remove(slot);
        self.visual.node_styles.remove(slot);
        self.visual.composites.remove(slot);
        self.visual.alpha_masks.remove(slot);
        self.unlink_subtree_reference(slot);
        self.visual.reference_counts.remove(slot);
        self.visual.layers.remove(slot);
        self.visual.external.remove(slot);
        if self
            .visual
            .underlay
            .as_ref()
            .is_some_and(|m| m.id.slot == slot)
        {
            self.visual.underlay = None;
        }
        self.spatial.layout_observers.remove(&slot);
        self.spatial.viewports.remove(slot);
        match self.spatial.scroll_signals.try_borrow_mut() {
            Ok(mut signals) => {
                signals.remove(slot);
            }
            Err(_) => {
                tracing::error!(slot, "scroll signal column is busy during node purge");
            }
        }
        self.spatial.scroll_listeners.remove(slot);
        self.interaction.handlers.remove(slot);
        self.interaction.node_interactions.remove(slot);
        match self.interaction.interaction_signals.try_borrow_mut() {
            Ok(mut signals) => {
                signals.remove(slot);
            }
            Err(_) => {
                tracing::error!(slot, "interaction signal column is busy during node purge");
            }
        }
        self.interaction.editors.remove(slot);
        self.arena.attachments.remove(slot);
        self.arena.debug_names.remove(slot);
        if let Some(removed) = self.spatial.overlays.entries.remove(slot) {
            self.spatial.overlays.nodes.retain(|&id| id != removed.id);
        }
        self.spatial.overlays.dismiss_handlers.remove(slot);
    }
}
