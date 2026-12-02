//! Retains the descendants whose nearest interaction group is hovered on this window.

use crate::ui::{NodeId, UiError, UiTree};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct HoveredGroups {
    roots: HashSet<NodeId>,
    members: HashSet<NodeId>,
}

impl UiTree {
    /// Sets whether descendants read their group hover state from this node.
    ///
    /// # Errors
    /// Returns a node identity error for an invalid ID, or an error settling interaction updates.
    pub fn set_interaction_group(&mut self, id: NodeId, marked: bool) -> Result<(), UiError> {
        self.direct_interaction(|tree| tree.change_interaction_group(id, marked))
    }

    pub(in crate::ui) fn change_interaction_group(
        &mut self,
        id: NodeId,
        marked: bool,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if self.is_interaction_group(id) == marked {
            return Ok(());
        }
        self.interaction_mut(id)?.interaction_group = marked;
        if !self.interaction.state.groups.roots.is_empty() || self.hover_path().contains(&id) {
            self.visual.theme.group_topology_pending = true;
        }
        Ok(())
    }

    fn is_interaction_group(&self, id: NodeId) -> bool {
        self.interaction
            .node_interactions
            .get(id.slot)
            .is_some_and(|interaction| interaction.interaction_group)
    }

    pub(super) fn group_hovered(&self, id: NodeId) -> Result<bool, UiError> {
        if self.visual.theme.group_topology_pending {
            // Mount and reparent callbacks may observe the new ancestry before styles settle.
            for ancestor in self.ancestors(id).skip(1) {
                let ancestor = ancestor?.id;
                if self.is_interaction_group(ancestor) {
                    return Ok(self.hover_path().contains(&ancestor));
                }
            }
            return Ok(false);
        }
        Ok(self.interaction.state.groups.members.contains(&id))
    }

    pub(super) fn collect_group_hover_change(
        &mut self,
        group: NodeId,
        changed: &mut Vec<NodeId>,
    ) -> Result<(), UiError> {
        if !self.is_interaction_group(group) || self.visual.theme.group_topology_pending {
            return Ok(());
        }
        let hovered = self.hover_path().contains(&group);
        let roots = &mut self.interaction.state.groups.roots;
        let toggled = if hovered {
            roots.insert(group)
        } else {
            roots.remove(&group)
        };
        if toggled {
            let start = changed.len();
            self.collect_group_members(group, changed)?;
            let members = &mut self.interaction.state.groups.members;
            for &id in &changed[start..] {
                if hovered {
                    members.insert(id);
                } else {
                    members.remove(&id);
                }
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn invalidate_group_topology(&mut self) {
        if !self.interaction.state.groups.roots.is_empty() {
            self.visual.theme.group_topology_pending = true;
        }
    }

    pub(in crate::ui) fn refresh_group_topology(&mut self) -> Result<(), UiError> {
        if !self.visual.theme.group_topology_pending {
            return Ok(());
        }
        let roots = self
            .hover_path()
            .iter()
            .copied()
            .filter(|id| self.is_interaction_group(*id));
        let mut next = HoveredGroups::default();
        let mut members = Vec::new();
        for root in roots {
            next.roots.insert(root);
            self.collect_group_members(root, &mut members)?;
        }
        next.members.extend(members);
        let previous = std::mem::replace(&mut self.interaction.state.groups, next);
        let changed: Vec<_> = previous
            .members
            .symmetric_difference(&self.interaction.state.groups.members)
            .copied()
            .filter(|&id| self.contains(id))
            .collect();
        self.visual.theme.group_topology_pending = false;
        self.publish_node_states(changed)
    }

    fn collect_group_members(
        &self,
        root: NodeId,
        members: &mut Vec<NodeId>,
    ) -> Result<(), UiError> {
        // A nested group still consumes the outer group's hover state itself.
        let mut cursor = members.len();
        members.extend_from_slice(&self.node(root)?.children);
        while let Some(&member) = members.get(cursor) {
            if !self.is_interaction_group(member) {
                members.extend_from_slice(&self.node(member)?.children);
            }
            cursor += 1;
        }
        Ok(())
    }
}
