//! Per-overlay shrink-to-fit Taffy layout pass and base-tree cache boundary helpers.

use super::placement::{OverlayPlacement, resolve_placement};
use crate::ui::{NodeId, UiError, UiTree};
use oxiview_base::{Rect, Size};
use oxiview_layout::{
    AvailableSpace, Dimensions, Edges, LayoutBox, LayoutChange, LayoutInput, LayoutTree, Length,
    Position,
};
use std::collections::HashMap;

struct OverlayLayout<'a> {
    tree: &'a UiTree,
    overlay_id: NodeId,
    avail: Size,
    matched_width: Option<f64>,
    children_map: HashMap<Option<NodeId>, Vec<Option<NodeId>>>,
    output: &'a mut Vec<(NodeId, LayoutBox)>,
}

impl LayoutTree for OverlayLayout<'_> {
    type NodeId = Option<NodeId>;

    fn children(&self, node: Option<NodeId>) -> &[Option<NodeId>] {
        self.children_map.get(&node).map_or(&[], Vec::as_slice)
    }

    fn layout_input(&self, node: Option<NodeId>) -> LayoutInput {
        let Some(id) = node else {
            return LayoutInput {
                display: oxiview_layout::Display::Block,
                width: Length::Points(self.avail.width()),
                height: Length::Points(self.avail.height()),
                ..LayoutInput::default()
            };
        };
        if id != self.overlay_id && self.tree.is_overlay_node(id) {
            return LayoutInput {
                display: oxiview_layout::Display::None,
                ..LayoutInput::default()
            };
        }
        let mut input = self.tree.node(id).map_or_else(
            |_| LayoutInput::default(),
            |retained| {
                let mut input = crate::ui_projection::project_style(&retained.style.layout);
                if retained.hidden {
                    input.display = oxiview_layout::Display::None;
                }
                input
            },
        );
        if id == self.overlay_id {
            input.position = Position::Absolute;
            input.inset = Edges {
                left: Length::Points(0.0),
                top: Length::Points(0.0),
                right: Length::Auto,
                bottom: Length::Auto,
            };
            if let Some(width) = self.matched_width
                && input.width == Length::Auto
            {
                input.width = Length::Points(width);
            }
        }
        input
    }

    fn set_layout(&mut self, node: Option<NodeId>, layout: LayoutBox) {
        if let Some(id) = node {
            self.output.push((id, layout));
        }
    }

    fn contains_node(&self, node: Option<NodeId>) -> bool {
        node.is_none_or(|id| self.tree.contains(id))
    }

    fn content_revision(&self, node: Option<NodeId>) -> u64 {
        node.map_or(0, |id| self.tree.node(id).map_or(0, |n| n.content_revision))
    }

    fn first_baseline(&mut self, node: Option<NodeId>, content_width: f64) -> Option<f64> {
        let id = node?;
        self.tree.node(id).ok()?;
        self.tree
            .arena
            .measures
            .get(id.slot)?
            .first_baseline(content_width)
    }

    fn measure(
        &mut self,
        node: Option<NodeId>,
        known: Dimensions<Option<f64>>,
        available: Dimensions<AvailableSpace>,
    ) -> Dimensions<f64> {
        let Some(id) = node else {
            return Dimensions {
                width: known.width.unwrap_or(0.0),
                height: known.height.unwrap_or(0.0),
            };
        };
        let retained = self.tree.node(id).ok();
        if retained.is_some()
            && let Some(measure) = self.tree.arena.measures.get(id.slot)
        {
            return measure.measure(known, available);
        }
        let intrinsic = retained.map_or(Size::default(), |n| n.intrinsic);
        Dimensions {
            width: known.width.unwrap_or(intrinsic.width()),
            height: known.height.unwrap_or(intrinsic.height()),
        }
    }
}

impl UiTree {
    /// Whether `id` has at least one proper ancestor (`ancestor != id`) that is an overlay node.
    pub(in crate::ui) fn has_overlay_ancestor(&self, id: NodeId) -> Result<bool, UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(false);
        }
        for ancestor in self.ancestors(id).skip(1) {
            if self.is_overlay_node(ancestor?.id) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Removes all proper descendants of `id` from the base incremental layout cache/journal.
    pub(in crate::ui) fn retire_descendants_from_base_layout(
        &mut self,
        id: NodeId,
    ) -> Result<(), UiError> {
        for desc in self.postorder(id)? {
            if desc == id {
                continue;
            }
            if self.spatial.engine.contains_cached_node(desc) {
                self.spatial
                    .layout_changes
                    .insert(desc, LayoutChange::Remove);
            } else {
                self.spatial.layout_changes.remove(&desc);
            }
        }
        Ok(())
    }

    /// Marks `id` and all nodes in `id`'s base-visible subtree as `LayoutChange::Update`.
    pub(in crate::ui) fn restore_subtree_to_base_layout(
        &mut self,
        id: NodeId,
    ) -> Result<(), UiError> {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            let parent = self.node(current)?.parent;
            self.spatial.layout_changes.insert(
                current,
                LayoutChange::Update {
                    parent,
                    style: true,
                    children: true,
                },
            );
            if !self.is_overlay_node(current) {
                for &child in &self.node(current)?.children {
                    stack.push(child);
                }
            }
        }
        self.spatial.layout_dirty = true;
        self.invalidate_paint_geometry();
        Ok(())
    }

    /// Retires `id` and its previously base-visible subtree from the base layout cache/journal.
    pub(in crate::ui) fn retire_subtree_from_base_layout(
        &mut self,
        id: NodeId,
    ) -> Result<(), UiError> {
        for node_id in self.postorder(id)? {
            if self.spatial.engine.contains_cached_node(node_id) {
                self.spatial
                    .layout_changes
                    .insert(node_id, LayoutChange::Remove);
            } else {
                self.spatial.layout_changes.remove(&node_id);
            }
        }
        Ok(())
    }

    fn anchor_bounds_for(&self, placement: OverlayPlacement) -> Result<Rect, UiError> {
        if let OverlayPlacement::Anchored(anc) = placement
            && self.contains(anc.anchor)
            && !self.suppressed(anc.anchor)?
        {
            return self.bounds(anc.anchor);
        }
        Ok(Rect::default())
    }

    fn collect_overlay_children_map(
        &self,
        overlay_id: NodeId,
    ) -> Result<HashMap<Option<NodeId>, Vec<Option<NodeId>>>, UiError> {
        let mut map = HashMap::new();
        map.insert(None, vec![Some(overlay_id)]);
        let mut stack = vec![overlay_id];
        while let Some(current) = stack.pop() {
            if current != overlay_id && self.is_overlay_node(current) {
                map.insert(Some(current), Vec::new());
                continue;
            }
            let children: Vec<Option<NodeId>> = self
                .node(current)?
                .children
                .iter()
                .copied()
                .map(Some)
                .collect();
            for &child in self.node(current)?.children.iter().rev() {
                stack.push(child);
            }
            map.insert(Some(current), children);
        }
        Ok(map)
    }

    /// Runs per-overlay shrink-to-fit layout and collision resolution in bottom-to-top order.
    pub(in crate::ui) fn layout_active_overlays(&mut self, viewport: Size) -> Result<(), UiError> {
        let _span = tracing::debug_span!("ui.overlay_place").entered();
        let active = self.active_overlays();
        for overlay_id in active {
            let Some(placement) = self
                .spatial
                .overlays
                .entries
                .get(overlay_id.slot)
                .filter(|entry| entry.id == overlay_id)
                .map(|entry| entry.config.placement)
            else {
                continue;
            };
            let anchor_rect = self.anchor_bounds_for(placement)?;
            let matched_width = match placement {
                OverlayPlacement::Anchored(anc)
                    if anc.match_anchor_width && self.contains(anc.anchor) =>
                {
                    Some(anchor_rect.size().width().max(0.0))
                }
                _ => None,
            };
            let pad = placement.padding();
            let avail = Size::new(
                (viewport.width() - 2.0 * pad).max(0.0),
                (viewport.height() - 2.0 * pad).max(0.0),
            );
            let children_map = self.collect_overlay_children_map(overlay_id)?;
            let mut engine = self
                .spatial
                .overlays
                .entries
                .get_mut(overlay_id.slot)
                .map(|entry| std::mem::take(&mut entry.engine))
                .unwrap_or_default();
            let mut output = Vec::new();
            let compute_res = {
                let mut adapter = OverlayLayout {
                    tree: self,
                    overlay_id,
                    avail,
                    matched_width,
                    children_map,
                    output: &mut output,
                };
                engine.compute(&mut adapter, None, avail)
            };
            if let Some(entry) = self.spatial.overlays.entries.get_mut(overlay_id.slot)
                && entry.id == overlay_id
            {
                entry.engine = engine;
            }
            let stats = compute_res.map_err(|error| UiError::Layout(error.to_string()))?;
            if self.spatial.scroll_input.viewports != 0 && !output.is_empty() {
                self.spatial.scroll_input.hover_pending = true;
            }
            for (nid, layout) in output {
                self.commit_scroll_layout(nid, layout)?;
            }
            let overlay_size = self.node(overlay_id)?.layout.size;
            let (origin, resolved) =
                resolve_placement(placement, viewport, overlay_size, anchor_rect);
            self.node_mut(overlay_id)?.layout.location = origin;
            if let Some(entry) = self.spatial.overlays.entries.get_mut(overlay_id.slot)
                && entry.id == overlay_id
            {
                entry.resolved_placement = resolved;
            }
            self.commands.diagnostics.record_layout(stats);
        }
        self.spatial.overlays.dirty = false;
        Ok(())
    }

    /// Re-runs collision placement for active overlays using committed sizes when scroll changes.
    pub(in crate::ui) fn reposition_active_overlays(&mut self) -> Result<(), UiError> {
        if self.spatial.overlays.entries.is_empty() {
            return Ok(());
        }
        let viewport = self.spatial.viewport;
        let active = self.active_overlays();
        let mut any_moved = false;
        for overlay_id in active {
            let Some(placement) = self
                .spatial
                .overlays
                .entries
                .get(overlay_id.slot)
                .filter(|entry| entry.id == overlay_id)
                .map(|entry| entry.config.placement)
            else {
                continue;
            };
            let anchor_rect = self.anchor_bounds_for(placement)?;
            let overlay_size = self.node(overlay_id)?.layout.size;
            let (origin, resolved) =
                resolve_placement(placement, viewport, overlay_size, anchor_rect);
            let old_origin = self.node(overlay_id)?.layout.location;
            if old_origin != origin {
                self.node_mut(overlay_id)?.layout.location = origin;
                any_moved = true;
            }
            if let Some(entry) = self.spatial.overlays.entries.get_mut(overlay_id.slot)
                && entry.id == overlay_id
            {
                entry.resolved_placement = resolved;
            }
        }
        if any_moved {
            self.invalidate_paint_geometry();
        }
        Ok(())
    }
}
