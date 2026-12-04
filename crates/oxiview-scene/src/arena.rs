//! Stores retained scene nodes in copy-on-write pages so revisions can share unaffected
//! branches.

use crate::{Error, Node, NodeId, NodeKind};
use std::sync::Arc;

const BITS: u32 = 4;
const WIDTH: usize = 1 << BITS;
const MASK: u64 = WIDTH as u64 - 1;

type Slots<T> = [Option<Arc<T>>; WIDTH];

#[derive(Clone, Debug)]
enum Page {
    Leaves([Option<Entry>; WIDTH]),
    Branches(Slots<Page>),
}

/// Revision-only updates copy the page while keeping the exact same retained content allocation.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub(super) node: Arc<Node>,
    pub(super) subtree_revision: u64,
}

/// Copy-on-write pages keep snapshots cheap even when a scene is edited while
/// a renderer still owns its previous version.
#[derive(Clone, Debug)]
pub(super) struct Arena {
    root: Arc<Page>,
    shift: u32,
}

impl Default for Arena {
    fn default() -> Self {
        Self {
            root: Arc::new(Page::Leaves(Default::default())),
            shift: 0,
        }
    }
}

impl Arena {
    pub(super) fn get(&self, id: NodeId) -> Option<&Node> {
        self.entry(id).map(|entry| entry.node.as_ref())
    }

    pub(super) fn entry(&self, id: NodeId) -> Option<&Entry> {
        if id.0 >> self.shift > MASK {
            return None;
        }
        let mut page = self.root.as_ref();
        let mut shift = self.shift;
        loop {
            let index = ((id.0 >> shift) & MASK) as usize;
            match page {
                Page::Leaves(nodes) => return nodes.get(index)?.as_ref(),
                Page::Branches(branches) => {
                    page = branches.get(index)?.as_deref()?;
                    shift -= BITS;
                }
            }
        }
    }

    pub(super) fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        Some(Arc::make_mut(&mut self.entry_mut(id)?.node))
    }

    pub(super) fn entry_mut(&mut self, id: NodeId) -> Option<&mut Entry> {
        self.get(id)?;
        self.slot_mut(id).as_mut()
    }

    // A shared node can retain its edges without copying its old draw payload.
    #[inline]
    pub(super) fn replace_kind(
        &mut self,
        id: NodeId,
        kind: NodeKind,
        revision: u64,
    ) -> Result<Option<NodeId>, Error> {
        if id.0 >> self.shift > MASK {
            return Err(Error::MissingNode(id));
        }
        let slot = self.slot_mut(id).as_mut().ok_or(Error::MissingNode(id))?;
        slot.subtree_revision = revision;
        if let Some(node) = Arc::get_mut(&mut slot.node) {
            node.kind = kind;
        } else {
            slot.node = Arc::new(Node {
                kind,
                parent: slot.node.parent,
                children: slot.node.children.clone(),
            });
        }
        Ok(slot.node.parent)
    }

    pub(super) fn insert(&mut self, id: NodeId, node: Node, revision: u64) {
        while id.0 >> self.shift > MASK {
            let mut branches = Slots::default();
            branches[0] = Some(Arc::clone(&self.root));
            self.root = Arc::new(Page::Branches(branches));
            self.shift += BITS;
        }
        *self.slot_mut(id) = Some(Entry {
            node: Arc::new(node),
            subtree_revision: revision,
        });
    }

    pub(super) fn remove(&mut self, id: NodeId) {
        Self::remove_at(&mut self.root, id, self.shift);
    }

    fn remove_at(page: &mut Arc<Page>, id: NodeId, shift: u32) -> bool {
        let index = ((id.0 >> shift) & MASK) as usize;
        match Arc::make_mut(page) {
            Page::Leaves(nodes) => {
                nodes[index] = None;
                nodes.iter().all(Option::is_none)
            }
            Page::Branches(branches) => {
                let slot = &mut branches[index];
                if let Some(branch) = slot
                    && Self::remove_at(branch, id, shift - BITS)
                {
                    *slot = None;
                }
                branches.iter().all(Option::is_none)
            }
        }
    }

    fn slot_mut(&mut self, id: NodeId) -> &mut Option<Entry> {
        let mut page = &mut self.root;
        let mut shift = self.shift;
        loop {
            let index = ((id.0 >> shift) & MASK) as usize;
            match Arc::make_mut(page) {
                Page::Leaves(nodes) => return &mut nodes[index],
                Page::Branches(branches) => {
                    shift -= BITS;
                    page = branches[index].get_or_insert_with(|| {
                        Arc::new(if shift == 0 {
                            Page::Leaves(Default::default())
                        } else {
                            Page::Branches(Default::default())
                        })
                    });
                }
            }
        }
    }
}
