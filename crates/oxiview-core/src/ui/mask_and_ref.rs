//! Node-level alpha masks and zero-copy retained subtree references.

use super::{NodeId, UiCommandSender, UiCommands, UiError, UiTree, commands::Command};
use oxiview_base::Affine;
use oxiview_style::BackgroundGradient;
use std::collections::HashSet;

impl UiTree {
    /// Reads the gradient alpha mask attached to a live node, if any.
    pub fn alpha_mask(&self, id: NodeId) -> Result<Option<&BackgroundGradient>, UiError> {
        self.node(id)?;
        Ok(self.visual.alpha_masks.get(id.slot))
    }

    /// Installs or clears a gradient alpha mask on a live node.
    ///
    /// The mask tracks the node's layout border-box rectangle and corner radii
    /// automatically, isolating the node's draw scope in a Scene `AlphaMask`.
    /// Returns whether the mask changed.
    ///
    /// # Errors
    /// Returns an error if `id` is not live or `mask` fails gradient validation.
    pub fn set_alpha_mask(
        &mut self,
        id: NodeId,
        mask: Option<BackgroundGradient>,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        if let Some(gradient) = &mask {
            gradient
                .validate()
                .map_err(|error| UiError::Style(error.to_string()))?;
        }
        if self.visual.alpha_masks.get(id.slot) == mask.as_ref() {
            return Ok(false);
        }
        let had_mask = self.visual.alpha_masks.contains(id.slot);
        match mask {
            Some(gradient) => {
                self.visual.alpha_masks.insert(id.slot, gradient);
            }
            None => {
                self.visual.alpha_masks.remove(id.slot);
            }
        }
        let has_mask = self.visual.alpha_masks.contains(id.slot);
        if had_mask != has_mask {
            self.invalidate_paint_geometry();
        } else {
            self.dirty_composite(id);
        }
        Ok(true)
    }

    /// Reads the zero-copy subtree reference attached to a live node, if any.
    pub fn subtree_reference(&self, id: NodeId) -> Result<Option<(NodeId, Affine)>, UiError> {
        self.node(id)?;
        Ok(self.visual.subtree_references.get(id.slot).copied())
    }

    /// Installs or clears a zero-copy subtree reference on a live node.
    ///
    /// During painting, `id` mounts a retained `NodeKind::Reference` to `target`'s
    /// Scene subtree under `affine` without duplicating geometry or state. The affine maps
    /// logical window coordinates from the target into the referrer's paint scope.
    /// Returns whether the reference changed.
    ///
    /// # Errors
    /// Returns an error if `id` or `target` is not live, `affine` contains
    /// nonfinite coefficients, or the reference would introduce a self,
    /// ancestor/descendant, or transitive cycle.
    pub fn set_subtree_reference(
        &mut self,
        id: NodeId,
        target: Option<(NodeId, Affine)>,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        let Some((target_id, affine)) = target else {
            let removed = self.unlink_subtree_reference(id.slot);
            if removed {
                self.invalidate_paint_geometry();
            }
            return Ok(removed);
        };
        self.node(target_id)?;
        if !affine.coefficients().into_iter().all(f64::is_finite) {
            return Err(UiError::Style(
                "subtree reference transform coefficients must be finite".into(),
            ));
        }
        if let Some((old, transform)) = self.subtree_reference(id)?
            && old == target_id
        {
            if transform == affine {
                return Ok(false);
            }
            // Moving a lens changes no edges in the already validated graph.
            self.visual
                .subtree_references
                .insert(id.slot, (target_id, affine));
            if let Some(draws) = self.dirty_draws(id) {
                draws.reference = true;
            }
            return Ok(true);
        }
        if self.descendant(target_id, id)? {
            return Err(UiError::Cycle);
        }
        self.validate_reference_edge(id, target_id)?;
        let count = self
            .visual
            .reference_counts
            .get_or_insert_with(target_id.slot, || 0)?;
        *count += 1;
        self.unlink_subtree_reference(id.slot);
        self.visual
            .subtree_references
            .insert(id.slot, (target_id, affine));
        self.invalidate_paint_geometry();
        Ok(true)
    }

    pub(super) fn unlink_subtree_reference(&mut self, slot: usize) -> bool {
        let Some((target, _)) = self.visual.subtree_references.remove(slot) else {
            return false;
        };
        if let Some(count) = self.visual.reference_counts.get_mut(target.slot) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                self.visual.reference_counts.remove(target.slot);
            }
        }
        true
    }

    pub(super) fn forget_subtree_references_targeting(&mut self, target: NodeId) {
        if self.visual.reference_counts.remove(target.slot).is_some()
            && self
                .visual
                .subtree_references
                .retain(|_, &(ref_target, _)| ref_target != target)
        {
            self.invalidate_paint_geometry();
        }
    }

    pub(super) fn validate_reference_reparent(
        &self,
        id: NodeId,
        parent: NodeId,
    ) -> Result<(), UiError> {
        // A reference may not point into the owner's own subtree, even when
        // that edge alone would not close a cycle.
        for ancestor in self.ancestors(parent) {
            if let Some(&(target, _)) = self.visual.subtree_references.get(ancestor?.id.slot)
                && self.descendant(target, id)?
            {
                return Err(UiError::Cycle);
            }
        }
        self.validate_reference_edge(parent, id)
    }

    fn validate_reference_edge(&self, source: NodeId, target: NodeId) -> Result<(), UiError> {
        // Both reference installation and reparenting insert one directed edge.
        // The old incoming edge of a moved node cannot affect reachability from it.
        let mut visited = HashSet::new();
        let mut stack = vec![target];
        while let Some(current) = stack.pop() {
            if current == source {
                return Err(UiError::Cycle);
            }
            if visited.insert(current) {
                stack.extend(self.node(current)?.children.iter().copied());
                if let Some(&(next, _)) = self.visual.subtree_references.get(current.slot) {
                    stack.push(next);
                }
            }
        }
        Ok(())
    }
}

impl UiCommands {
    /// Queues installation or removal of a gradient alpha mask on a node.
    pub fn set_alpha_mask(&mut self, id: NodeId, mask: Option<BackgroundGradient>) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_alpha_mask(id, mask).map(|_| ())),
        ));
    }

    /// Queues installation or removal of a zero-copy subtree reference on a node.
    pub fn set_subtree_reference(&mut self, id: NodeId, target: Option<(NodeId, Affine)>) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_subtree_reference(id, target).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues installation or removal of a gradient alpha mask on a node.
    pub fn set_alpha_mask(
        &self,
        node: NodeId,
        mask: Option<BackgroundGradient>,
    ) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_alpha_mask(node, mask).map(|_| ())),
        )
    }

    /// Queues installation or removal of a zero-copy subtree reference on a node.
    pub fn set_subtree_reference(
        &self,
        node: NodeId,
        target: Option<(NodeId, Affine)>,
    ) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_subtree_reference(node, target).map(|_| ())),
        )
    }
}
