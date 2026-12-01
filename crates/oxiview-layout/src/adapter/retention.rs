//! Retains solver constraints and commits successful pass updates to the layout cache.

use super::{Geometry, NodeCache, Retained, TaffyLayout, TaffyStyles, Updates};
use std::hash::Hash;

impl NodeCache {
    pub(super) fn get(&self, input: &taffy::LayoutInput) -> Option<taffy::LayoutOutput> {
        let entry = match input.run_mode {
            taffy::RunMode::PerformLayout => self.layout.as_ref().filter(|(key, _)| key == input),
            taffy::RunMode::ComputeSize => self.sizes.iter().find(|(key, _)| key == input),
            taffy::RunMode::PerformHiddenLayout => None,
        };
        entry.map(|(_, output)| output.clone())
    }

    pub(super) fn store(&mut self, input: taffy::LayoutInput, output: taffy::LayoutOutput) {
        match input.run_mode {
            taffy::RunMode::PerformLayout => self.layout = Some((input, output)),
            taffy::RunMode::ComputeSize => {
                const MAX_SIZES: usize = 9;
                if self.sizes.len() == MAX_SIZES {
                    self.sizes.pop_front();
                }
                self.sizes.push_back((input, output));
            }
            taffy::RunMode::PerformHiddenLayout => {}
        }
    }
}

impl<I: Copy + Eq + Hash> Updates<I> {
    pub(super) fn commit(self, layout: &mut TaffyLayout<I>, styles: &mut TaffyStyles) {
        for id in self.removed {
            if let Some(key) = layout.ids.remove(&id) {
                layout.nodes.remove(&key);
                styles.remove(&key);
            }
        }
        layout.ids.extend(self.added);
        styles.extend(self.styles);
        for (key, inputs) in self.inputs {
            if let Some(node) = layout.nodes.get_mut(&key) {
                node.inputs = inputs;
            } else {
                layout.nodes.insert(
                    key,
                    Retained {
                        inputs,
                        cache: NodeCache::default(),
                        geometry: Geometry::default(),
                    },
                );
            }
        }
        for key in self.dirty {
            if let Some(node) = layout.nodes.get_mut(&key) {
                node.cache = NodeCache::default();
            }
        }
        for (key, cache) in self.caches {
            if let Some(node) = layout.nodes.get_mut(&key) {
                node.cache = cache;
            }
        }
        for (key, geometry) in self.geometry {
            if let Some(node) = layout.nodes.get_mut(&key) {
                node.geometry = geometry;
            }
        }
        layout.next_identity = self.next_identity;
    }
}
