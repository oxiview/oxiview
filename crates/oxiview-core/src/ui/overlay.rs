//! Window-level overlay surfaces, stacking order, modal inertness, and dismissal.

mod layout;
mod placement;

pub use placement::{
    AnchorPlacement, AnchoredPlacement, DismissReason, OverlayLayer, OverlayOptions,
    OverlayPlacement, PointPlacement, ViewportAlign, ViewportPlacement,
};

use super::{
    FocusPolicy, NodeId, PointerEventKind, UiCommands, UiError, UiTree, View,
    commands::{Command, Work},
    focus::FocusScope,
    pointer::{Handler, PointerDelivery},
    sparse::SparseColumn,
};
use oxiview_base::{Color, Point};
use oxiview_layout::TaffyLayout;
use oxiview_reactive::ReactiveError;
use std::{cell::RefCell, rc::Rc};

pub(in crate::ui) type DismissHandler = dyn FnMut(DismissReason, &UiTree, &mut UiCommands);

pub(in crate::ui) struct OverlayEntry {
    pub(in crate::ui) id: NodeId,
    pub(in crate::ui) config: OverlayOptions,
    pub(in crate::ui) open_seq: u64,
    pub(in crate::ui) active: bool,
    pub(in crate::ui) resolved_placement: Option<AnchorPlacement>,
    pub(in crate::ui) invoker_focus: Option<NodeId>,
    pub(in crate::ui) engine: TaffyLayout<Option<NodeId>>,
}

#[derive(Default)]
pub(in crate::ui) struct OverlayState {
    pub(in crate::ui) entries: SparseColumn<OverlayEntry>,
    pub(in crate::ui) dismiss_handlers: SparseColumn<Rc<RefCell<Box<DismissHandler>>>>,
    pub(in crate::ui) nodes: Vec<NodeId>,
    pub(in crate::ui) dirty: bool,
    pub(in crate::ui) next_open_seq: u64,
}

impl OverlayState {
    #[inline]
    pub(in crate::ui) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn allocate_seq(&mut self) -> u64 {
        self.next_open_seq = self.next_open_seq.saturating_add(1);
        self.next_open_seq
    }
}

impl View {
    /// Configures this node as a window-level overlay surface.
    ///
    /// Applied during mount after children and `on_setup` callbacks have run so
    /// child focus policies exist when `auto_focus` executes.
    pub fn overlay(mut self, config: OverlayOptions) -> Self {
        self.overlay = Some(config);
        self
    }

    /// Registers a callback invoked when the overlay is dismissed via `Escape` or outside press.
    pub fn on_dismiss(
        mut self,
        handler: impl FnMut(DismissReason, &UiTree, &mut UiCommands) + 'static,
    ) -> Self {
        self.dismiss_handler = Some(Box::new(handler));
        self
    }
}

impl UiCommands {
    /// Queues installing, updating, or removing an overlay configuration on `id`.
    pub fn set_overlay(&mut self, id: NodeId, config: Option<OverlayOptions>) {
        self.push(Command::SetOverlay(id, config));
    }

    /// Queues installing or replacing the dismissal handler for `id`.
    pub fn set_dismiss_handler(
        &mut self,
        id: NodeId,
        handler: impl FnMut(DismissReason, &UiTree, &mut UiCommands) + 'static,
    ) {
        self.push(Command::DismissHandler(id, Some(Box::new(handler))));
    }

    /// Queues removing any dismissal handler on `id`.
    pub fn clear_dismiss_handler(&mut self, id: NodeId) {
        self.push(Command::DismissHandler(id, None));
    }
}

impl UiTree {
    /// Installs, updates, or clears window-level overlay behavior on a live non-root node.
    pub fn set_overlay(
        &mut self,
        id: NodeId,
        config: Option<OverlayOptions>,
    ) -> Result<(), UiError> {
        self.direct_command(Command::SetOverlay(id, config))
    }

    /// Reads the retained overlay configuration on `id`, if configured.
    pub fn overlay(&self, id: NodeId) -> Result<Option<&OverlayOptions>, UiError> {
        self.node(id)?;
        Ok(self
            .spatial
            .overlays
            .entries
            .get(id.slot)
            .filter(|entry| entry.id == id)
            .map(|entry| &entry.config))
    }

    /// Installs or replaces the dismissal callback for `id`.
    pub fn set_dismiss_handler(
        &mut self,
        id: NodeId,
        handler: impl FnMut(DismissReason, &UiTree, &mut UiCommands) + 'static,
    ) -> Result<(), UiError> {
        self.node(id)?;
        self.spatial
            .overlays
            .dismiss_handlers
            .insert(id.slot, Rc::new(RefCell::new(Box::new(handler))));
        Ok(())
    }

    /// Removes any dismissal callback registered on `id`.
    pub fn clear_dismiss_handler(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        self.spatial.overlays.dismiss_handlers.remove(id.slot);
        Ok(())
    }

    /// Returns active, unsuppressed overlay roots in bottom-to-top painting order.
    pub fn active_overlays(&self) -> Vec<NodeId> {
        if self.spatial.overlays.entries.is_empty() {
            return Vec::new();
        }
        self.active_overlays_excluding(None).unwrap_or_default()
    }

    /// Returns the effective `AnchorPlacement` chosen by the most recent layout or scroll pass.
    pub fn resolved_anchor_placement(
        &self,
        id: NodeId,
    ) -> Result<Option<AnchorPlacement>, UiError> {
        self.node(id)?;
        if self.suppressed(id)? {
            return Ok(None);
        }
        Ok(self
            .spatial
            .overlays
            .entries
            .get(id.slot)
            .filter(|entry| entry.id == id)
            .and_then(|entry| entry.resolved_placement))
    }

    #[inline]
    pub(in crate::ui) fn is_overlay_node(&self, id: NodeId) -> bool {
        !self.spatial.overlays.entries.is_empty()
            && self
                .spatial
                .overlays
                .entries
                .get(id.slot)
                .is_some_and(|entry| entry.id == id)
    }

    pub(in crate::ui) fn overlay_layer(&self, id: NodeId) -> Option<OverlayLayer> {
        self.spatial
            .overlays
            .entries
            .get(id.slot)
            .filter(|entry| entry.id == id)
            .map(|entry| entry.config.layer)
    }

    pub(in crate::ui) fn overlay_scrim(&self, id: NodeId) -> Option<Color> {
        self.spatial
            .overlays
            .entries
            .get(id.slot)
            .filter(|entry| entry.id == id)
            .and_then(|entry| entry.config.scrim)
    }

    /// Returns the enclosing surface root of `id` (nearest overlay ancestor or `self.arena.root`).
    pub(in crate::ui) fn surface_root(&self, id: NodeId) -> Result<NodeId, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            self.node(id)?;
            return Ok(self.arena.root);
        }
        for node in self.ancestors(id) {
            let node = node?;
            if self.is_overlay_node(node.id) {
                return Ok(node.id);
            }
        }
        Ok(self.arena.root)
    }

    /// Returns `[surface_root, ..., id]`, stopping inclusively at the nearest overlay ancestor.
    pub(in crate::ui) fn surface_path(&self, id: NodeId) -> Result<Vec<NodeId>, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return self.path(id);
        }
        let mut path = Vec::new();
        for node in self.ancestors(id) {
            let node = node?;
            path.push(node.id);
            if self.is_overlay_node(node.id) {
                break;
            }
        }
        path.reverse();
        Ok(path)
    }

    fn overlay_nesting_depth(&self, id: NodeId) -> Result<usize, UiError> {
        let mut depth = 0;
        for ancestor in self.ancestors(id).skip(1) {
            if self.is_overlay_node(ancestor?.id) {
                depth += 1;
            }
        }
        Ok(depth)
    }

    pub(in crate::ui) fn active_overlays_excluding(
        &self,
        departing: Option<FocusScope<'_>>,
    ) -> Result<Vec<NodeId>, UiError> {
        if self.spatial.overlays.nodes.is_empty() {
            return Ok(Vec::new());
        }
        let mut keyed = Vec::new();
        for &id in &self.spatial.overlays.nodes {
            let Some(entry) = self
                .spatial
                .overlays
                .entries
                .get(id.slot)
                .filter(|entry| entry.id == id)
            else {
                continue;
            };
            if !self.contains(id) || self.suppressed(id)? {
                continue;
            }
            if let Some(scope) = departing
                && scope.includes(self, id)?
            {
                continue;
            }
            let band = match entry.config.layer {
                OverlayLayer::Overlay | OverlayLayer::Modal => 0_u8,
                OverlayLayer::Toast => 1_u8,
            };
            let nesting = self.overlay_nesting_depth(id)?;
            keyed.push(((band, nesting, entry.open_seq), id));
        }
        keyed.sort_by_key(|&(key, _)| key);
        Ok(keyed.into_iter().map(|(_, id)| id).collect())
    }

    #[inline]
    pub(in crate::ui) fn top_active_modal(&self) -> Result<Option<NodeId>, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(None);
        }
        self.top_active_modal_excluding(None)
    }

    #[inline]
    pub(in crate::ui) fn top_active_modal_excluding(
        &self,
        departing: Option<FocusScope<'_>>,
    ) -> Result<Option<NodeId>, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(None);
        }
        let active = self.active_overlays_excluding(departing)?;
        Ok(active
            .into_iter()
            .rev()
            .find(|&id| self.overlay_layer(id) == Some(OverlayLayer::Modal)))
    }

    #[inline]
    pub(in crate::ui) fn is_inert_by_modal(
        &self,
        id: NodeId,
        departing: Option<FocusScope<'_>>,
    ) -> Result<bool, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(false);
        }
        self.is_inert_by_modal_slow(id, departing)
    }

    #[inline(never)]
    fn is_inert_by_modal_slow(
        &self,
        id: NodeId,
        departing: Option<FocusScope<'_>>,
    ) -> Result<bool, UiError> {
        let active = self.active_overlays_excluding(departing)?;
        let Some(modal_idx) = active
            .iter()
            .rposition(|&ov| self.overlay_layer(ov) == Some(OverlayLayer::Modal))
        else {
            return Ok(false);
        };
        let root = self.surface_root(id)?;
        Ok(!active.iter().skip(modal_idx).any(|&ov| ov == root))
    }

    fn validate_overlay_config(&self, id: NodeId, config: &OverlayOptions) -> Result<(), UiError> {
        if id == self.arena.root {
            return Err(UiError::RootOperation);
        }
        placement::validate_config_geometry(config)?;
        if let OverlayPlacement::Anchored(anc) = config.placement {
            self.check_live_or_reserved(anc.anchor)?;
            if self.contains(anc.anchor) && self.descendant(anc.anchor, id)? {
                return Err(UiError::Cycle);
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn set_overlay_inner(
        &mut self,
        id: NodeId,
        config: Option<OverlayOptions>,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.node(id)?;
        let Some(config) = config else {
            return self.clear_overlay_inner(id);
        };
        self.validate_overlay_config(id, &config)?;
        let was_overlay = self.is_overlay_node(id);
        let was_active = self
            .spatial
            .overlays
            .entries
            .get(id.slot)
            .filter(|entry| entry.id == id)
            .is_some_and(|entry| entry.active);
        let was_modal = self.overlay_layer(id) == Some(OverlayLayer::Modal);
        let now_active = !self.suppressed(id)?;

        if !was_overlay {
            self.retire_descendants_from_base_layout(id)?;
            self.spatial.overlays.nodes.push(id);
            let open_seq = if now_active {
                self.spatial.overlays.allocate_seq()
            } else {
                0
            };
            self.spatial.overlays.entries.insert(
                id.slot,
                OverlayEntry {
                    id,
                    config,
                    open_seq,
                    active: false,
                    resolved_placement: None,
                    invoker_focus: None,
                    engine: TaffyLayout::default(),
                },
            );
            if self.has_overlay_ancestor(id)? {
                self.spatial.layout_changes.remove(&id);
                self.spatial.overlays.dirty = true;
                self.invalidate_paint_geometry();
            } else {
                self.dirty_layout(id, true, true)?;
            }
        } else {
            if let Some(entry) = self.spatial.overlays.entries.get_mut(id.slot) {
                entry.config = config;
                entry.resolved_placement = None;
            }
            self.spatial.overlays.dirty = true;
            self.invalidate_paint_geometry();
        }
        self.invalidate_focus_order();
        self.spatial.scroll_input.hover_pending = true;

        if now_active && !was_active {
            let seq = if !was_overlay {
                self.spatial
                    .overlays
                    .entries
                    .get(id.slot)
                    .map_or(0, |entry| entry.open_seq)
            } else {
                self.spatial.overlays.allocate_seq()
            };
            self.activate_overlay_entry(id, seq, handler, work)?;
        } else if now_active
            && was_active
            && !was_modal
            && self.overlay_layer(id) == Some(OverlayLayer::Modal)
        {
            self.enforce_modal_activation(id, handler, work)?;
        }
        Ok(())
    }

    fn clear_overlay_inner(&mut self, id: NodeId) -> Result<(), UiError> {
        let Some(removed) = self.spatial.overlays.entries.remove(id.slot) else {
            return Ok(());
        };
        self.spatial.overlays.nodes.retain(|&ov| ov != id);
        self.invalidate_focus_order();
        self.spatial.scroll_input.hover_pending = true;
        if self.has_overlay_ancestor(id)? {
            self.spatial.overlays.dirty = true;
            self.invalidate_paint_geometry();
        } else {
            self.restore_subtree_to_base_layout(id)?;
        }
        if self.focused_node().is_none()
            && removed.config.restore_focus
            && let Some(invoker) = removed.invoker_focus
            && self.focus_eligible(invoker).unwrap_or(false)
        {
            self.transition_focus(Some(invoker), None)?;
        }
        Ok(())
    }

    /// Synchronizes active state across all registered overlays after visibility/display/reparent changes.
    pub(in crate::ui) fn sync_overlay_activations(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if self.spatial.overlays.nodes.is_empty() {
            return Ok(());
        }
        let nodes = self.spatial.overlays.nodes.clone();
        let mut newly_active = Vec::new();
        for id in nodes {
            if !self.contains(id) {
                continue;
            }
            let now_active = !self.suppressed(id)?;
            let was_active = self
                .spatial
                .overlays
                .entries
                .get(id.slot)
                .filter(|entry| entry.id == id)
                .is_some_and(|entry| entry.active);
            if was_active && !now_active {
                if let Some(entry) = self.spatial.overlays.entries.get_mut(id.slot)
                    && entry.id == id
                {
                    entry.active = false;
                    entry.resolved_placement = None;
                }
                self.spatial.overlays.dirty = true;
                self.invalidate_paint_geometry();
                self.invalidate_focus_order();
                self.spatial.scroll_input.hover_pending = true;
            } else if !was_active && now_active {
                let seq = self.spatial.overlays.allocate_seq();
                if let Some(entry) = self.spatial.overlays.entries.get_mut(id.slot)
                    && entry.id == id
                {
                    entry.open_seq = seq;
                }
                let nesting = self.overlay_nesting_depth(id)?;
                newly_active.push((nesting, seq, id));
            }
        }
        newly_active.sort_by_key(|&(nesting, seq, _)| (nesting, seq));
        for (_, seq, id) in newly_active {
            if self.contains(id) && !self.suppressed(id)? {
                self.activate_overlay_entry(id, seq, handler, work)?;
            }
        }
        Ok(())
    }

    fn activate_overlay_entry(
        &mut self,
        id: NodeId,
        open_seq: u64,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        let invoker = match self.focused_node() {
            Some(focused) if !self.descendant(focused, id)? => Some(focused),
            _ => None,
        };
        let (layer, auto_focus) = {
            let Some(entry) = self.spatial.overlays.entries.get_mut(id.slot) else {
                return Ok(());
            };
            entry.active = true;
            entry.open_seq = open_seq;
            if invoker.is_some() {
                entry.invoker_focus = invoker;
            }
            (entry.config.layer, entry.config.auto_focus)
        };
        self.spatial.overlays.dirty = true;
        self.invalidate_paint_geometry();
        self.invalidate_focus_order();
        self.spatial.scroll_input.hover_pending = true;

        if layer == OverlayLayer::Modal {
            self.interrupt_inert_pointer(handler, work)?;
        }
        let focus_is_inert = self
            .focused_node()
            .is_some_and(|f| self.is_inert_by_modal(f, None).unwrap_or(false));
        if auto_focus || (layer == OverlayLayer::Modal && focus_is_inert) {
            if let Some(target) = self.first_focusable_in_overlay(id)? {
                self.transition_focus(Some(target), None)?;
            } else if layer == OverlayLayer::Modal && focus_is_inert {
                self.transition_focus(None, None)?;
            }
        }
        Ok(())
    }

    fn enforce_modal_activation(
        &mut self,
        id: NodeId,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        self.interrupt_inert_pointer(handler, work)?;
        let focus_is_inert = self
            .focused_node()
            .is_some_and(|f| self.is_inert_by_modal(f, None).unwrap_or(false));
        if focus_is_inert {
            let target = self.first_focusable_in_overlay(id)?;
            self.transition_focus(target, None)?;
        }
        Ok(())
    }

    fn interrupt_inert_pointer(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<(), UiError> {
        if let Some(press) = &self.interaction.state.armed
            && self.is_inert_by_modal(press.target, None)?
        {
            self.set_armed(None)?;
        }
        let cancel_holder = match self.interaction.pointer.capture {
            Some(holder) if self.is_inert_by_modal(holder, None)? => Some(holder),
            _ => None,
        };
        let route = if let Some(holder) = cancel_holder {
            let mut route = self.surface_path(holder)?;
            route.reverse();
            route
        } else {
            Vec::new()
        };
        let next_hover: Vec<NodeId> = self
            .interaction
            .pointer
            .hover
            .iter()
            .copied()
            .take_while(|&node_id| !self.is_inert_by_modal(node_id, None).unwrap_or(true))
            .collect();
        let hover_changed = next_hover.len() != self.interaction.pointer.hover.len();
        if cancel_holder.is_some() || hover_changed {
            self.check_budget(work, route.len() + self.hover_cost(&next_hover))?;
            if let Some(holder) = cancel_holder {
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
            if hover_changed {
                self.reconcile(next_hover, handler, work)?;
            }
        }
        Ok(())
    }

    fn first_focusable_in_overlay(&self, overlay_id: NodeId) -> Result<Option<NodeId>, UiError> {
        let mut programmatic = None;
        let mut stack = vec![overlay_id];
        while let Some(current) = stack.pop() {
            let node = self.node(current)?;
            if node.blocks_interaction() {
                continue;
            }
            if current != overlay_id && self.is_overlay_node(current) {
                continue;
            }
            if self.focus_eligible(current)? {
                if node.focus_policy == FocusPolicy::Tab {
                    return Ok(Some(current));
                }
                if programmatic.is_none() {
                    programmatic = Some(current);
                }
            }
            for &child in node.children.iter().rev() {
                stack.push(child);
            }
        }
        Ok(programmatic)
    }

    pub(in crate::ui) fn dismiss_on_escape(&mut self) -> Result<bool, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(false);
        }
        for ov_id in self.active_overlays().into_iter().rev() {
            let Some(entry) = self
                .spatial
                .overlays
                .entries
                .get(ov_id.slot)
                .filter(|entry| entry.id == ov_id)
            else {
                continue;
            };
            if entry.config.layer == OverlayLayer::Toast {
                continue;
            }
            if entry.config.dismiss_on_escape {
                let _ = self.invoke_dismiss_handler(ov_id, DismissReason::Escape)?;
                return Ok(true);
            }
            if entry.config.layer == OverlayLayer::Modal {
                break;
            }
        }
        Ok(false)
    }

    pub(in crate::ui) fn dismiss_on_outside_press(
        &mut self,
        position: Point,
    ) -> Result<bool, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(false);
        }
        let hit = self.hit_test(position)?;
        if let Some(hit_id) = hit {
            let hit_root = self.surface_root(hit_id)?;
            if self.overlay_layer(hit_root) == Some(OverlayLayer::Toast) {
                return Ok(false);
            }
        }
        let band0: Vec<NodeId> = self
            .active_overlays()
            .into_iter()
            .filter(|&id| self.overlay_layer(id) != Some(OverlayLayer::Toast))
            .collect();
        for (rev_idx, &ov_id) in band0.iter().rev().enumerate() {
            let higher_start = band0.len().saturating_sub(rev_idx);
            let inside_protected = if let Some(hit_id) = hit {
                let in_self = self.descendant(hit_id, ov_id)?;
                let in_higher = band0
                    .iter()
                    .skip(higher_start)
                    .any(|&hi| self.descendant(hit_id, hi).unwrap_or(false));
                let in_anchor = self
                    .spatial
                    .overlays
                    .entries
                    .get(ov_id.slot)
                    .filter(|entry| entry.id == ov_id)
                    .and_then(|entry| match entry.config.placement {
                        OverlayPlacement::Anchored(anc) => Some(anc.anchor),
                        _ => None,
                    })
                    .filter(|&anchor| self.contains(anchor))
                    .is_some_and(|anchor| {
                        self.descendant(hit_id, anchor).unwrap_or(false)
                            && self.surface_root(hit_id).ok() == self.surface_root(anchor).ok()
                    });
                in_self || in_higher || in_anchor
            } else {
                false
            };
            if inside_protected {
                break;
            }
            let (dismiss_outside, layer) = match self
                .spatial
                .overlays
                .entries
                .get(ov_id.slot)
                .filter(|entry| entry.id == ov_id)
            {
                Some(entry) => (entry.config.dismiss_on_outside_press, entry.config.layer),
                None => continue,
            };
            if dismiss_outside && self.spatial.overlays.dismiss_handlers.contains(ov_id.slot) {
                self.invoke_dismiss_handler(ov_id, DismissReason::OutsidePress)?;
                return Ok(true);
            }
            if layer == OverlayLayer::Modal {
                break;
            }
        }
        Ok(false)
    }

    fn invoke_dismiss_handler(
        &mut self,
        ov_id: NodeId,
        reason: DismissReason,
    ) -> Result<bool, UiError> {
        self.node(ov_id)?;
        let Some(callback) = self
            .spatial
            .overlays
            .dismiss_handlers
            .get(ov_id.slot)
            .cloned()
        else {
            return Ok(false);
        };
        let mut callback = callback
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let owner = self.lifetime_owner(ov_id)?;
        let mut commands = UiCommands::new(self);
        {
            let _active = self.commands.mailbox.activate(&commands)?;
            let _span = tracing::trace_span!(
                "ui.dismiss_handler",
                target_slot = ov_id.slot,
                reason = reason as u8
            )
            .entered();
            match owner.run(|| {
                callback(reason, self, &mut commands);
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
