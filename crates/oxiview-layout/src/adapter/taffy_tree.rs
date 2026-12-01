//! Implements Taffy’s tree and cache protocols over the staged layout pass.

use super::{Adapter, Geometry, NodeCache};
use crate::{LayoutError, LayoutTree};
use taffy::{CacheTree, NodeId};

pub(super) struct ChildIter<'a, T: LayoutTree> {
    children: std::slice::Iter<'a, T::NodeId>,
    adapter: &'a Adapter<'a, T>,
}

impl<T: LayoutTree> Iterator for ChildIter<'_, T> {
    type Item = NodeId;
    fn next(&mut self) -> Option<Self::Item> {
        self.children.next().map(|&id| {
            self.adapter
                .key(id)
                .unwrap_or_else(|| NodeId::from(usize::MAX))
        })
    }
}

impl<T: LayoutTree> taffy::TraversePartialTree for Adapter<'_, T> {
    type ChildIter<'a>
        = ChildIter<'a, T>
    where
        Self: 'a;

    fn child_ids(&self, id: NodeId) -> Self::ChildIter<'_> {
        let children = self.node(id).map_or(&[][..], |id| self.tree.children(id));
        ChildIter {
            children: children.iter(),
            adapter: self,
        }
    }

    fn child_count(&self, id: NodeId) -> usize {
        self.node(id).map_or(0, |id| self.tree.children(id).len())
    }

    fn get_child_id(&self, id: NodeId, index: usize) -> NodeId {
        self.node(id)
            .and_then(|id| self.tree.children(id).get(index))
            .and_then(|id| self.key(*id))
            .unwrap_or_else(|| NodeId::from(usize::MAX))
    }
}

impl<T: LayoutTree> taffy::TraverseTree for Adapter<'_, T> {}

impl<T: LayoutTree> taffy::LayoutPartialTree for Adapter<'_, T> {
    type CustomIdent = String;
    type CoreContainerStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;

    fn get_core_container_style(&self, id: NodeId) -> Self::CoreContainerStyle<'_> {
        self.style(id)
    }

    fn set_unrounded_layout(&mut self, id: NodeId, layout: &taffy::Layout) {
        if self.speculative_cache.is_some() {
            return;
        }
        if self.inputs(id).is_none() {
            self.error.get_or_insert(LayoutError::InvalidTree);
            return;
        }
        self.updates.geometry.insert(
            id,
            Geometry {
                raw: *layout,
                ..Geometry::default()
            },
        );
    }

    fn resolve_calc_value(&self, _value: *const (), _basis: f32) -> f32 {
        0.0
    }

    fn compute_child_layout(
        &mut self,
        id: NodeId,
        inputs: taffy::LayoutInput,
    ) -> taffy::LayoutOutput {
        self.stats.layout_visits += 1;
        if let Some(align_items) = self
            .grid_baselines
            .as_ref()
            .and_then(|pass| (pass.depth == self.depth).then_some(pass.align_items))
            && inputs.run_mode == taffy::RunMode::PerformLayout
            && self.participates_in_baseline(id, align_items)
        {
            return self.grid_baseline_child(id, inputs);
        }
        self.compute_node(id, inputs)
    }
}

impl<T: LayoutTree> CacheTree for Adapter<'_, T> {
    fn cache_get(&mut self, id: NodeId, input: &taffy::LayoutInput) -> Option<taffy::LayoutOutput> {
        let staged = self.updates.caches.get(&id);
        let cache = if staged.is_some() || self.updates.dirty.contains(&id) {
            staged
        } else {
            self.retained.nodes.get(&id).map(|node| &node.cache)
        };
        let result = self
            .speculative_cache
            .as_ref()
            .and_then(|scratch| scratch.get(&id))
            .and_then(|cache| cache.get(input))
            .or_else(|| cache.and_then(|cache| cache.get(input)));
        if result.is_some() {
            self.stats.cache_hits += 1;
        }
        result
    }

    fn cache_store(&mut self, id: NodeId, input: &taffy::LayoutInput, output: taffy::LayoutOutput) {
        if let Some(cache) = &mut self.speculative_cache {
            cache.entry(id).or_default().store(*input, output);
            return;
        }
        let cache = self.updates.caches.entry(id).or_insert_with(|| {
            if self.updates.dirty.contains(&id) {
                NodeCache::default()
            } else {
                self.retained
                    .nodes
                    .get(&id)
                    .map_or_else(NodeCache::default, |node| node.cache.clone())
            }
        });
        cache.store(*input, output);
    }

    fn cache_clear(&mut self, id: NodeId) {
        if let Some(cache) = &mut self.speculative_cache {
            cache.remove(&id);
            return;
        }
        self.updates.caches.insert(id, NodeCache::default());
    }
}

impl<T: LayoutTree> taffy::LayoutContainingBlock for Adapter<'_, T> {
    type OofItemStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;

    fn get_oof_item_style(&self, id: NodeId) -> Self::OofItemStyle<'_> {
        self.style(id)
    }

    fn clear_hoisted_children(&mut self, _id: NodeId) {
        // Each raw layout write resets its owner. Record the new owner when
        // Taffy places that box; cached descendants retain their previous one.
    }

    fn add_hoisted_children(&mut self, id: NodeId, hoisted: &[NodeId]) {
        if self.speculative_cache.is_some() {
            return;
        }
        for child in hoisted {
            if let Some(geometry) = self.updates.geometry.get_mut(child) {
                geometry.hoisted_by = Some(id);
            } else {
                self.error.get_or_insert(LayoutError::InvalidTree);
            }
        }
    }
}

impl<T: LayoutTree> taffy::LayoutFlexboxContainer for Adapter<'_, T> {
    type FlexboxContainerStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;
    type FlexboxItemStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;

    fn get_flexbox_container_style(&self, id: NodeId) -> Self::FlexboxContainerStyle<'_> {
        self.style(id)
    }

    fn get_flexbox_child_style(&self, id: NodeId) -> Self::FlexboxItemStyle<'_> {
        self.style(id)
    }
}

impl<T: LayoutTree> taffy::LayoutGridContainer for Adapter<'_, T> {
    type GridContainerStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;
    type GridItemStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;

    fn get_grid_container_style(&self, id: NodeId) -> Self::GridContainerStyle<'_> {
        self.style(id)
    }

    fn get_grid_child_style(&self, id: NodeId) -> Self::GridItemStyle<'_> {
        self.style(id)
    }
}

impl<T: LayoutTree> taffy::LayoutBlockContainer for Adapter<'_, T> {
    type BlockContainerStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;
    type BlockItemStyle<'a>
        = &'a taffy::Style
    where
        Self: 'a;

    fn get_block_container_style(&self, id: NodeId) -> Self::BlockContainerStyle<'_> {
        self.style(id)
    }

    fn get_block_child_style(&self, id: NodeId) -> Self::BlockItemStyle<'_> {
        self.style(id)
    }
}
