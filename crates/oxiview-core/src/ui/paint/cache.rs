//! Retained Scene cache updates for paint-only edits.

use super::{CompositeGroup, NodeId, PaintCache, SceneNodeId, UiError, UiTree, composite_kind};
use crate::ui::Node;
use oxiview_scene::{NodeKind, Scene};
use oxiview_window::PaintedScene;
use std::collections::HashSet;

impl PaintCache {
    pub(super) fn snapshot(&self) -> PaintedScene {
        PaintedScene {
            scene: self.scene.clone(),
            root: self.root,
        }
    }

    pub(super) fn update(&mut self, tree: &UiTree) -> Result<(), UiError> {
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
                    tree.editor_viewport(id)?,
                    self.scale,
                    tree.linear_palette().text_muted,
                )?;
            }
            // A suppressed node has no draws in the retained Scene.
            if let Some(group) = self.groups.get_mut(id.slot) {
                let node = tree.node(id)?;
                if changes.box_shadow
                    && let Some(painting) = &node.painting
                {
                    let scope = group.draw_scope();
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
        Ok(())
    }

    fn update_composites(&mut self, tree: &UiTree) -> Result<(), UiError> {
        let mut reflow = HashSet::new();
        for id in self.composites.drain(..) {
            let Some(group) = self.groups.get_mut(id.slot) else {
                continue;
            };
            group.composite_dirty = false;
            let origin = group.origin;
            let placement = group.placement.node;
            let node = tree.node(id)?;
            let resolved = tree.composite(node);
            let kind = composite_kind(resolved, origin, node.style.blend_mode);
            if self.scene.content(placement)? != &kind {
                self.scene.replace(placement, kind)?;
            }
            group.update_filters(&mut self.scene, node, tree)?;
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
        let mut orders = Vec::with_capacity(reflow.len());
        for id in reflow {
            orders.push(self.reflow_context(tree, id)?);
        }
        // Moving a placement between contexts can change both child lists.
        // Publish each final order after all of these moves are complete.
        for (scope, order) in orders {
            self.scene.reorder_children(Some(scope), order)?;
        }
        Ok(())
    }

    fn reflow_context(
        &mut self,
        tree: &UiTree,
        id: NodeId,
    ) -> Result<(SceneNodeId, Vec<SceneNodeId>), UiError> {
        let group = self.groups.get(id.slot).ok_or(UiError::StaleNode)?;
        let scope = group.draw_scope();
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
        if (node.style.backdrop_blur > 0.0 || self.draws.backdrop.is_some())
            && let Some(painting) = &node.painting
        {
            let scope = self.draw_scope();
            let had_backdrop = usize::from(self.draws.backdrop.is_some());
            let backdrop = painting.backdrop(node.style.backdrop_blur, tree.backdrop_surface());
            self.draws.update_backdrop(scene, scope, backdrop)?;
            self.own_draws =
                self.own_draws - had_backdrop + usize::from(self.draws.backdrop.is_some());
        }
        Ok(())
    }
}
