//! Stages topology and input changes and computes the affected cache boundaries.

use super::{Adapter, Geometry, Inputs};
use crate::*;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use taffy::NodeId;

impl<T: LayoutTree> Adapter<'_, T> {
    pub(super) fn sync_tree(
        &mut self,
        root: T::NodeId,
        track_order: bool,
    ) -> Result<(), LayoutError> {
        let mut seen = HashSet::new();
        let mut stack = vec![(root, None, None, 1)];
        while let Some((id, parent, sibling_index, depth)) = stack.pop() {
            if depth > MAX_LAYOUT_DEPTH {
                return Err(LayoutError::ExcessiveDepth);
            }
            if !seen.insert(id) {
                return Err(LayoutError::InvalidTree);
            }
            self.sync_node(id, parent, sibling_index, true, false)?;
            self.full_order.push(id);
            stack.extend(
                self.tree
                    .children(id)
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(index, &child)| {
                        (child, Some(id), track_order.then_some(index), depth + 1)
                    }),
            );
        }
        self.updates
            .removed
            .extend(self.retained.ids.keys().filter(|id| !seen.contains(id)));
        Ok(())
    }

    pub(super) fn sync_changes(
        &mut self,
        changes: &HashMap<T::NodeId, LayoutChange<T::NodeId>>,
        root: T::NodeId,
        viewport_changed: bool,
    ) -> Result<(), LayoutError> {
        if !self.tree.contains_node(root) {
            return Err(LayoutError::InvalidTree);
        }
        for (&id, &change) in changes {
            match change {
                LayoutChange::Update {
                    parent,
                    style,
                    children,
                } => {
                    if (id == root) != parent.is_none() {
                        return Err(LayoutError::InvalidTree);
                    }
                    self.sync_node(
                        id,
                        parent,
                        None,
                        style || (viewport_changed && id == root),
                        children,
                    )?;
                }
                LayoutChange::Remove => {
                    self.updates.removed.insert(id);
                }
            }
        }
        if viewport_changed && !changes.contains_key(&root) {
            self.sync_node(root, None, None, true, false)?;
        }
        let mut attached = HashSet::new();
        let mut ancestors = Vec::new();
        for (&key, inputs) in &self.updates.inputs {
            let Some(parent) = inputs.parent else {
                continue;
            };
            let previous = self
                .retained
                .nodes
                .get(&key)
                .and_then(|node| node.inputs.parent);
            if previous == Some(parent) {
                continue;
            }
            if let Some(previous) = previous
                && !matches!(
                    changes.get(&previous),
                    Some(LayoutChange::Update { children: true, .. } | LayoutChange::Remove)
                )
            {
                return Err(LayoutError::InvalidTree);
            }
            // A disconnected cycle can have locally consistent child lists.
            ancestors.clear();
            ancestors.push(inputs.id);
            let mut ancestor = parent;
            while ancestor != root {
                if ancestors.contains(&ancestor) {
                    return Err(LayoutError::InvalidTree);
                }
                if ancestors.len() >= MAX_LAYOUT_DEPTH - 1 {
                    return Err(LayoutError::ExcessiveDepth);
                }
                ancestors.push(ancestor);
                ancestor = self
                    .key(ancestor)
                    .and_then(|key| self.inputs(key))
                    .and_then(|node| node.parent)
                    .ok_or(LayoutError::InvalidTree)?;
            }
            attached.insert(inputs.id);
        }
        for (&id, &change) in changes {
            if let LayoutChange::Update { children: true, .. } = change {
                let mut seen = HashSet::new();
                for &child in self.tree.children(id) {
                    let child_inputs = self.key(child).and_then(|key| self.inputs(key));
                    if !seen.insert(child)
                        || !self.tree.contains_node(child)
                        || child_inputs.is_none_or(|node| node.parent != Some(id))
                    {
                        return Err(LayoutError::InvalidTree);
                    }
                    attached.remove(&child);
                }
            }
        }
        if !attached.is_empty() {
            return Err(LayoutError::InvalidTree);
        }
        Ok(())
    }

    fn sync_node(
        &mut self,
        id: T::NodeId,
        parent: Option<T::NodeId>,
        sibling_index: Option<usize>,
        style_changed: bool,
        children_changed: bool,
    ) -> Result<(), LayoutError> {
        self.stats.visited_nodes += 1;
        if !self.tree.contains_node(id) {
            return Err(LayoutError::InvalidTree);
        }
        let old_key = self.retained.ids.get(&id).copied();
        let old = old_key
            .and_then(|key| self.retained.nodes.get(&key))
            .map(|node| &node.inputs);
        let input = if style_changed || old.is_none() {
            self.stats.resolved_styles += 1;
            let input = self.tree.layout_input(id);
            input.validate()?;
            Some(input)
        } else {
            None
        };
        let revision = self.tree.content_revision(id);
        if !children_changed
            && old.is_some_and(|old| {
                old.parent == parent
                    && old.sibling_index == sibling_index
                    && old.revision == revision
                    && input.as_ref().is_none_or(|input| *input == *old.style)
            })
        {
            return Ok(());
        }
        let style = match (input, old) {
            (Some(input), Some(old)) if input == *old.style => Arc::clone(&old.style),
            (Some(input), _) => Arc::new(input),
            (None, Some(old)) => Arc::clone(&old.style),
            (None, None) => return Err(LayoutError::InvalidTree),
        };
        let key = if let Some(key) = old_key {
            key
        } else {
            let next = self.updates.next_identity;
            self.updates.next_identity = next.checked_add(1).ok_or(LayoutError::CacheExhausted)?;
            let key = NodeId::from(next);
            self.updates.added.insert(id, key);
            key
        };
        self.updates.inputs.insert(
            key,
            Inputs {
                id,
                parent,
                sibling_index,
                style,
                revision,
            },
        );
        Ok(())
    }

    pub(super) fn viewport_boundary(
        &self,
        root: NodeId,
        changes: &HashMap<T::NodeId, LayoutChange<T::NodeId>>,
    ) -> Option<(NodeId, taffy::LayoutInput, Geometry)> {
        // Replay the final layout only when the journal leaves the boundary
        // and its incoming constraints unchanged.
        if changes.values().any(|change| {
            !matches!(
                change,
                LayoutChange::Update {
                    children: false,
                    ..
                }
            )
        }) {
            return None;
        }
        let mut boundary = None;
        for (&key, inputs) in &self.updates.inputs {
            let old = &self.retained.nodes.get(&key)?.inputs;
            if old.parent != inputs.parent
                || old.style.position != inputs.style.position
                || old.style.display != inputs.style.display
            {
                return None;
            }
            let mut current = inputs.parent;
            let mut found = None;
            for _ in 0..MAX_LAYOUT_DEPTH {
                let ancestor = self.key(current?)?;
                if ancestor == root || self.updates.inputs.contains_key(&ancestor) {
                    // A changed ancestor can affect the replay constraints.
                    return None;
                }
                let node = self.retained.nodes.get(&ancestor)?;
                if node.geometry.hidden {
                    return None;
                }
                if let Some((input, geometry)) = self.retained.viewport_boundary(root, node) {
                    found = Some((ancestor, input, geometry));
                    break;
                }
                current = node.inputs.parent;
            }
            let found = found?;
            if boundary.is_some_and(|(id, _, _)| id != found.0) {
                return None;
            }
            boundary = Some(found);
        }
        boundary
    }

    pub(super) fn invalidate(
        &mut self,
        root: NodeId,
        boundary: Option<NodeId>,
    ) -> Result<(), LayoutError> {
        let mut reset_subtrees = Vec::new();
        let mut paths = Vec::with_capacity(self.updates.inputs.len());
        for &id in &self.updates.removed {
            if let Some(parent) = self
                .retained
                .ids
                .get(&id)
                .and_then(|key| self.retained.nodes.get(key))
                .and_then(|old| old.inputs.parent)
                .and_then(|parent| self.key(parent))
            {
                paths.push(parent);
            }
        }
        for (&key, inputs) in &self.updates.inputs {
            if let Some(old) = self.retained.nodes.get(&key) {
                if old.inputs.sibling_index != inputs.sibling_index
                    && old.inputs.parent == inputs.parent
                    && old.inputs.revision == inputs.revision
                    && Arc::ptr_eq(&old.inputs.style, &inputs.style)
                {
                    // A reorder changes the parent's algorithm inputs only.
                    let parent = inputs.parent.and_then(|id| self.key(id));
                    paths.push(parent.ok_or(LayoutError::InvalidTree)?);
                    continue;
                }
                if old.inputs.parent != inputs.parent
                    || old.inputs.style.display != inputs.style.display
                    || old.inputs.style.position != inputs.style.position
                {
                    reset_subtrees.push(key);
                }
                if old.inputs.parent != inputs.parent
                    && let Some(old_parent) = old.inputs.parent.and_then(|id| self.key(id))
                {
                    paths.push(old_parent);
                }
            }
            paths.push(key);
        }
        for key in paths {
            let mut current = key;
            for depth in 1..=MAX_LAYOUT_DEPTH {
                if !self.updates.dirty.insert(current)
                    || current == root
                    || Some(current) == boundary
                {
                    break;
                }
                let inputs = self.inputs(current).ok_or(LayoutError::InvalidTree)?;
                let parent = inputs
                    .parent
                    .and_then(|id| self.key(id))
                    .ok_or(LayoutError::InvalidTree)?;
                // A still-suppressed box contributes nothing to its parent.
                if inputs.style.display == Display::None
                    && self.retained.nodes.get(&current).is_some_and(|old| {
                        old.is_suppressed_boundary() && old.inputs.parent == inputs.parent
                    })
                {
                    self.hidden_boundaries.insert(current);
                    break;
                }
                if depth == MAX_LAYOUT_DEPTH {
                    return Err(LayoutError::ExcessiveDepth);
                }
                current = parent;
            }
        }
        // Moves and display/position transitions can change the context for
        // descendants without changing their own inputs. Keep their styles.
        let mut reset = HashSet::new();
        while let Some(key) = reset_subtrees.pop() {
            if reset.insert(key) {
                self.updates.dirty.insert(key);
                let node = self
                    .node(key)
                    .filter(|&node| self.tree.contains_node(node))
                    .ok_or(LayoutError::InvalidTree)?;
                for id in self.tree.children(node) {
                    reset_subtrees.push(self.key(*id).ok_or(LayoutError::InvalidTree)?);
                }
            }
        }
        Ok(())
    }
}
