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
    Leaves(Slots<Node>),
    Branches(Slots<Page>),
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
        if id.0 >> self.shift > MASK {
            return None;
        }
        let mut page = self.root.as_ref();
        let mut shift = self.shift;
        loop {
            let index = ((id.0 >> shift) & MASK) as usize;
            match page {
                Page::Leaves(nodes) => return nodes.get(index)?.as_deref(),
                Page::Branches(branches) => {
                    page = branches.get(index)?.as_deref()?;
                    shift -= BITS;
                }
            }
        }
    }

    pub(super) fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.get(id)?;
        let slot = self.slot_mut(id);
        slot.as_mut().map(Arc::make_mut)
    }

    // A shared node can retain its edges without copying its old draw payload.
    pub(super) fn replace_kind(&mut self, id: NodeId, kind: NodeKind) -> Result<bool, Error> {
        if id.0 >> self.shift > MASK {
            return Err(Error::MissingNode(id));
        }
        let slot = self.slot_mut(id).as_mut().ok_or(Error::MissingNode(id))?;
        let was_reference = matches!(slot.kind, NodeKind::Reference(..));
        if let Some(node) = Arc::get_mut(slot) {
            node.kind = kind;
        } else {
            *slot = Arc::new(Node {
                kind,
                parent: slot.parent,
                children: slot.children.clone(),
            });
        }
        Ok(was_reference)
    }

    pub(super) fn insert(&mut self, id: NodeId, node: Node) {
        while id.0 >> self.shift > MASK {
            let mut branches = Slots::default();
            branches[0] = Some(Arc::clone(&self.root));
            self.root = Arc::new(Page::Branches(branches));
            self.shift += BITS;
        }
        *self.slot_mut(id) = Some(Arc::new(node));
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

    fn slot_mut(&mut self, id: NodeId) -> &mut Option<Arc<Node>> {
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
