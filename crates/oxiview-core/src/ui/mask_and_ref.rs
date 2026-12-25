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
    /// Scene subtree under `affine` without duplicating geometry or state.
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
            let removed = self.visual.subtree_references.remove(id.slot).is_some();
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
        self.validate_subtree_reference_acyclic(id, target_id)?;
        let previous = self.visual.subtree_references.get(id.slot).copied();
        if previous == Some((target_id, affine)) {
            return Ok(false);
        }
        self.visual
            .subtree_references
            .insert(id.slot, (target_id, affine));
        if previous.is_some_and(|(prev_target, _)| prev_target == target_id) {
            if let Some(draws) = self.dirty_draws(id) {
                draws.reference = true;
            }
        } else {
            self.invalidate_paint_geometry();
        }
        Ok(true)
    }

    pub(super) fn forget_subtree_references_targeting(&mut self, target: NodeId) {
        if self
            .visual
            .subtree_references
            .retain(|_, &(ref_target, _)| ref_target != target)
        {
            self.invalidate_paint_geometry();
        }
    }

    fn validate_subtree_reference_acyclic(
        &self,
        referrer: NodeId,
        target: NodeId,
    ) -> Result<(), UiError> {
        if referrer == target || self.descendant(target, referrer)? {
            return Err(UiError::Cycle);
        }
        let mut forbidden = HashSet::new();
        for ancestor in self.ancestors(referrer) {
            forbidden.insert(ancestor?.id);
        }
        let mut visited = HashSet::new();
        let mut stack = vec![target];
        while let Some(current) = stack.pop() {
            if forbidden.contains(&current) {
                return Err(UiError::Cycle);
            }
            if !visited.insert(current) {
                continue;
            }
            if let Ok(node) = self.node(current) {
                for &child in &node.children {
                    stack.push(child);
                }
            }
            if let Some(&(next_target, _)) = self.visual.subtree_references.get(current.slot) {
                stack.push(next_target);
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
