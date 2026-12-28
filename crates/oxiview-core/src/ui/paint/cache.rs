//! Retained Scene cache updates for paint-only edits.

use super::{
    CompositeGroup, NodeId, PaintCache, SceneNodeId, UiError, UiTree, composite_kind,
    drawing::{compose_linear, linear_of},
};
use crate::ui::{
    Node,
    text::{IDENTITY_LINEAR, TextScale},
};
use oxiview_scene::{NodeKind, Scene};
use oxiview_window::PaintedScene;
use std::collections::HashSet;

impl PaintCache {
    pub(super) fn snapshot(&self) -> PaintedScene {
        PaintedScene {
            scene: self.scene.clone(),
            root: self.root,
            native_views: Default::default(),
            underlay: None,
        }
    }

    pub(super) fn update(&mut self, tree: &UiTree) -> Result<(), UiError> {
        if self.scroll_dirty {
            self.update_scroll_placements(tree)?;
            self.scroll_dirty = false;
        }
        if !self.composites.is_empty() {
            self.update_composites(tree)?;
        }
        for (id, changes) in self.changes.drain() {
            if changes.editor
                && let Some(draws) = self.editors.get_mut(&id)
                && let Some(editor) = tree.interaction.editors.get(id.slot)
            {
                draws.update(
                    &mut self.scene,
                    editor,
                    tree.editor_viewport_at(
                        id,
                        self.groups.get(id.slot).ok_or(UiError::StaleNode)?.origin,
                    )?,
                    TextScale::new(self.scale, tree.effective_linear(id)?),
                    tree.linear_palette().text_muted,
                )?;
            }
            if changes.reference
                && let Some(&(target_id, affine)) = tree.visual.subtree_references.get(id.slot)
                && let Some(ref_node) = self.groups.get(id.slot).and_then(|group| group.reference)
                && let Some(target_scene_node) = self
                    .groups
                    .get(target_id.slot)
                    .map(|group| group.placement.node)
            {
                let kind = NodeKind::Reference(target_scene_node, affine);
                if self.scene.content(ref_node)? != &kind {
                    self.scene.replace(ref_node, kind)?;
                }
            }
            // A suppressed node has no draws in the retained Scene.
            if let Some(group) = self.groups.get_mut(id.slot) {
                let node = tree.node(id)?;
                if changes.background && tree.visual.underlay.is_some() {
                    group.update_filters(&mut self.scene, node, tree)?;
                }
                if changes.box_shadow
                    && let Some(painting) = &node.painting
                {
                    let scope = group.draw_scope;
                    let previous = group.draws.shadow_layers;
                    let had_inset = usize::from(group.draws.inset_shadow.is_some());
                    let layers = painting.update_outer_shadow(
                        &mut self.scene,
                        scope,
                        previous,
                        &node.style.box_shadow,
                    )?;
                    group
                        .draws
                        .update_inset(&mut self.scene, scope, painting, &node.style)?;
                    let has_inset = usize::from(group.draws.inset_shadow.is_some());
                    group.own_draws = group.own_draws - previous - had_inset + layers + has_inset;
                    group.draws.shadow_layers = layers;
                }
                group.draws.replace(
                    &mut self.scene,
                    node,
                    group.ring.as_ref().map(|ring| ring.node),
                    tree.visual
                        .node_styles
                        .get(id.slot)
                        .and_then(|styles| styles.focus_ring),
                    changes,
                )?;
            }
        }
        if self.inspector_dirty {
            if let Some(old) = self.inspector_overlay.take() {
                self.scene.remove(old)?;
            }
            self.inspector_overlay =
                tree.paint_inspector_highlight(&mut self.scene, self.root, self.scale)?;
            self.inspector_dirty = false;
        }
        Ok(())
    }

    fn update_scroll_placements(&mut self, tree: &UiTree) -> Result<(), UiError> {
        for (_, group) in self.groups.iter() {
            for placement in std::iter::once(&group.placement).chain(group.ring.as_deref()) {
                for &(viewport, transform) in &placement.scrolls {
                    let next = tree.scroll_transform(viewport)?;
                    if self.scene.content(transform)? != &next {
                        self.scene.replace(transform, next)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn update_composites(&mut self, tree: &UiTree) -> Result<(), UiError> {
        let mut reflow = HashSet::new();
        let mut scaled_roots = Vec::new();
        for id in self.composites.drain(..) {
            let Some(group) = self.groups.get_mut(id.slot) else {
                continue;
            };
            group.composite_dirty = false;
            let origin = group.origin;
            let placement = group.placement.node;
            let node = tree.node(id)?;
            let resolved = tree.composite(node);
            let new_linear = linear_of(resolved.transform);
            if group.own_linear != new_linear {
                group.own_linear = new_linear;
                scaled_roots.push(id);
            }
            let kind = composite_kind(resolved, origin, node.style.blend_mode);
            if self.scene.content(placement)? != &kind {
                self.scene.replace(placement, kind)?;
            }
            group.update_filters(&mut self.scene, node, tree)?;
            if node.style.backdrop_blur > 0.0 {
                if !self.frosted.contains(&id) {
                    self.frosted.push(id);
                }
            } else if !self.frosted.is_empty() {
                self.frosted.retain(|frost| *frost != id);
            }
            // A non-identity sample is already a stacking context. Skip the
            // second column lookup and z-index walk on that hot path.
            let context = id == tree.arena.root
                || tree.is_overlay_node(id)
                || resolved.opacity < 1.0
                || resolved.transform != oxiview_base::Affine::IDENTITY
                || tree.stacking_context(node)?;
            if group.context != context {
                group.context = context;
                if let Some(parent) = tree.enclosing_context(id)? {
                    reflow.insert(parent);
                }
                if context {
                    reflow.insert(id);
                }
            }
        }
        // Moving a parent can change a descendant's backdrop treatment without dirtying
        // that descendant. Preserve the retained UI and revisit only the frosted nodes.
        if tree.visual.underlay.is_some() {
            for &id in &self.frosted {
                if let Some(group) = self.groups.get_mut(id.slot) {
                    group.update_filters(&mut self.scene, tree.node(id)?, tree)?;
                }
            }
        }
        let mut orders = Vec::with_capacity(reflow.len());
        for id in reflow {
            orders.push(self.reflow_context(tree, id)?);
        }
        // Moving a placement between contexts can change both child lists.
        // Publish each final order after all of these moves are complete.
        for (scope, order) in orders {
            self.scene.reorder_children(Some(scope), order)?;
        }
        if !scaled_roots.is_empty() {
            self.refresh_scaled_subtrees(tree, scaled_roots)?;
        }
        Ok(())
    }

    fn refresh_scaled_subtrees(
        &mut self,
        tree: &UiTree,
        roots: Vec<NodeId>,
    ) -> Result<(), UiError> {
        let mut visited = HashSet::new();
        let mut stack = Vec::new();
        for root in roots {
            if !visited.contains(&root) {
                stack.push((root, tree.parent_linear(root)?));
            }
            while let Some((id, inherited)) = stack.pop() {
                if !visited.insert(id) {
                    continue;
                }
                let Some(group) = self.groups.get_mut(id.slot) else {
                    continue;
                };
                let linear = compose_linear(group.own_linear, inherited);
                let text_scale = TextScale::new(self.scale, linear);
                let origin = group.origin;
                let node = tree.node(id)?;
                if let Some(text) = tree.arena.texts.get(id.slot)
                    && group.draws.content_root.is_some()
                {
                    let (target, _) = text_scale.transform_key();
                    if !group
                        .draws
                        .text_transform
                        .matches(target, group.draws.has_bitmap_glyphs)
                    {
                        let (glyphs, has_bitmaps) =
                            text.primitives(node.layout, origin, text_scale)?;
                        group
                            .draws
                            .update_text(&mut self.scene, glyphs, target, has_bitmaps)?;
                    }
                }
                if let Some(draws) = self.editors.get_mut(&id)
                    && let Some(editor) = tree.interaction.editors.get(id.slot)
                {
                    draws.update(
                        &mut self.scene,
                        editor,
                        tree.editor_viewport_at(id, origin)?,
                        text_scale,
                        tree.linear_palette().text_muted,
                    )?;
                }
                for &child in &node.children {
                    if !tree.is_overlay_node(child) {
                        stack.push((child, linear));
                    }
                }
            }
        }
        Ok(())
    }

    fn reflow_context(
        &mut self,
        tree: &UiTree,
        id: NodeId,
    ) -> Result<(SceneNodeId, Vec<SceneNodeId>), UiError> {
        let group = self.groups.get(id.slot).ok_or(UiError::StaleNode)?;
        let scope = group.draw_scope;
        let mut order: Vec<_> = self
            .scene
            .children(Some(scope))?
            .iter()
            .take(group.own_draws)
            .copied()
            .collect();
        let mut rings = Vec::new();
        if group.ring.is_some() {
            rings.push(id);
        }
        for item in tree.items(id)? {
            let group = self
                .groups
                .get_mut(item.id.slot)
                .ok_or(UiError::StaleNode)?;
            order.push(
                group
                    .placement
                    .move_to(tree, &mut self.scene, item.id, id, scope)?,
            );
            if !item.context && group.ring.is_some() {
                rings.push(item.id);
            }
        }
        for node in rings {
            if let Some(ring) = self
                .groups
                .get_mut(node.slot)
                .and_then(|group| group.ring.as_mut())
            {
                order.push(ring.move_to(tree, &mut self.scene, node, id, scope)?);
            }
        }
        Ok((scope, order))
    }
}

impl CompositeGroup {
    fn update_filters(
        &mut self,
        scene: &mut Scene,
        node: &Node,
        tree: &UiTree,
    ) -> Result<(), UiError> {
        if let Some(layer) = self.blur_layer {
            let kind = NodeKind::LayerBlur(node.style.blur);
            if scene.content(layer)? != &kind {
                scene.replace(layer, kind)?;
            }
        }
        if let Some(mask_layer) = self.alpha_mask_layer
            && let Some(mask) = tree.visual.alpha_masks.get(node.id.slot)
            && let Some(painting) = &node.painting
        {
            let radii = painting.background_radii.unwrap_or_default();
            let kind = NodeKind::AlphaMask {
                rect: painting.rect,
                radii,
                brush: super::background::gradient_brush(painting.rect, mask),
            };
            if scene.content(mask_layer)? != &kind {
                scene.replace(mask_layer, kind)?;
            }
        }
        if (node.style.backdrop_blur > 0.0 || self.draws.backdrop.is_some())
            && let Some(painting) = &node.painting
        {
            let scope = self.draw_scope;
            let had_backdrop = usize::from(self.draws.backdrop.is_some());
            let backdrop = painting.backdrop(tree.backdrop_treatment(node, tree.underlay_rect()?)?);
            self.draws.update_backdrop(scene, scope, backdrop)?;
            self.own_draws =
                self.own_draws - had_backdrop + usize::from(self.draws.backdrop.is_some());
        }
        Ok(())
    }
}

impl UiTree {
    fn effective_linear(&self, id: NodeId) -> Result<[f64; 4], UiError> {
        let mut linear = IDENTITY_LINEAR;
        for ancestor in self.ancestors(id) {
            let ancestor = ancestor?;
            linear = compose_linear(linear, linear_of(self.composite(ancestor).transform));
            if self.is_overlay_node(ancestor.id) {
                break;
            }
        }
        Ok(linear)
    }

    fn parent_linear(&self, id: NodeId) -> Result<[f64; 4], UiError> {
        if self.is_overlay_node(id) {
            return Ok(IDENTITY_LINEAR);
        }
        let mut linear = IDENTITY_LINEAR;
        for ancestor in self.ancestors(id).skip(1) {
            let ancestor = ancestor?;
            linear = compose_linear(linear, linear_of(self.composite(ancestor).transform));
            if self.is_overlay_node(ancestor.id) {
                break;
            }
        }
        Ok(linear)
    }
}
