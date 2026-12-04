//! Propagates edits through ownership and reverse reference edges across retained snapshots.

use crate::{Error, NodeId, NodeKind, Scene};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// Reserve disjoint ranges so the common sibling paint loop needs no shared atomic.
#[derive(Debug, Default)]
pub(super) struct Clock {
    value: u64,
    end: u64,
}

impl Clone for Clock {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Clock {
    pub(super) fn next(&mut self) -> u64 {
        if self.value == self.end {
            const BLOCK: u64 = 65536;
            static NEXT: AtomicU64 = AtomicU64::new(1);
            self.value = NEXT.fetch_add(BLOCK, Ordering::Relaxed);
            self.end = self.value + BLOCK;
        }
        let revision = self.value;
        self.value += 1;
        revision
    }
}

/// Consecutive replacements under one parent share an ancestor walk. Mark that
/// path once, resolve its live version on reads, and materialize it when switching paths.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SiblingEdits {
    parent: Option<NodeId>,
    marker: u64,
    latest: u64,
}

impl SiblingEdits {
    pub(super) fn resolve(&self, stored: u64) -> u64 {
        if stored == self.marker {
            self.latest
        } else {
            stored
        }
    }
}

impl Scene {
    pub(super) fn finish_siblings(&mut self) -> Result<(), Error> {
        let edits = std::mem::take(&mut self.edits);
        if edits.latest != edits.marker {
            let mut parent = edits.parent;
            while let Some(id) = parent {
                let node = self.nodes.entry_mut(id).ok_or(Error::MissingNode(id))?;
                if node.subtree_revision == edits.marker {
                    node.subtree_revision = edits.latest;
                }
                parent = node.node.parent;
            }
        }
        Ok(())
    }

    pub(super) fn touch_siblings(
        &mut self,
        parent: Option<NodeId>,
        revision: u64,
    ) -> Result<(), Error> {
        if self.edits.parent != parent {
            self.finish_siblings()?;
            let marker = self.clock.next();
            self.touch(parent, marker)?;
            self.edits = SiblingEdits {
                parent,
                marker,
                latest: revision,
            };
        } else {
            self.edits.latest = revision;
        }
        Ok(())
    }

    pub(super) fn link_reference(&mut self, id: NodeId, kind: &NodeKind) {
        if let NodeKind::Reference(target, _) = kind {
            Arc::make_mut(self.referrers.get_or_insert_with(Default::default))
                .entry(*target)
                .or_default()
                .insert(id);
        }
    }

    pub(super) fn unlink_reference(&mut self, id: NodeId) -> Result<(), Error> {
        if let NodeKind::Reference(target, _) = self.node(id)?.kind {
            let Some(referrers) = &mut self.referrers else {
                return Ok(());
            };
            let map = Arc::make_mut(referrers);
            if let Some(refs) = map.get_mut(&target) {
                refs.remove(&id);
                if refs.is_empty() {
                    map.remove(&target);
                    if map.is_empty() {
                        self.referrers = None;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn touch_dependents(
        &mut self,
        id: NodeId,
        parent: Option<NodeId>,
        revision: u64,
    ) -> Result<(), Error> {
        if let Some(referrers) = self
            .referrers
            .as_ref()
            .and_then(|map| map.get(&id))
            .cloned()
        {
            for placement in referrers {
                self.touch(Some(placement), revision)?;
            }
        }
        self.touch(parent, revision)
    }

    pub(super) fn touch(&mut self, mut id: Option<NodeId>, revision: u64) -> Result<(), Error> {
        let mut pending = Vec::new();
        while let Some(current) = id.or_else(|| pending.pop()) {
            let node = self
                .nodes
                .entry_mut(current)
                .ok_or(Error::MissingNode(current))?;
            id = None;
            if node.subtree_revision != revision {
                node.subtree_revision = revision;
                id = node.node.parent;
                if let Some(refs) = self.referrers.as_ref().and_then(|map| map.get(&current)) {
                    pending.extend(refs);
                }
            }
        }
        Ok(())
    }
}
