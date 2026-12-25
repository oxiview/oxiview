//! Slot-indexed columns for sparse node capabilities and open typed attachments.
//!
//! Empty columns allocate no heap storage. Lookup is the node slot, so built-in
//! capabilities and extensions do not hash a [`super::NodeId`].

use std::any::{Any, TypeId};

/// Dense-by-slot storage that keeps absent entries unallocated until first insertion.
pub(super) struct SparseColumn<T> {
    entries: Vec<Option<T>>,
    len: usize,
}

impl<T> Default for SparseColumn<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> SparseColumn<T> {
    /// Creates an empty column with no heap allocation.
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::new(),
            len: 0,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(super) fn contains(&self, slot: usize) -> bool {
        self.entries.get(slot).is_some_and(Option::is_some)
    }

    pub(super) fn get(&self, slot: usize) -> Option<&T> {
        self.entries.get(slot).and_then(Option::as_ref)
    }

    pub(super) fn get_mut(&mut self, slot: usize) -> Option<&mut T> {
        self.entries.get_mut(slot).and_then(Option::as_mut)
    }

    pub(super) fn get_or_insert_with(
        &mut self,
        slot: usize,
        f: impl FnOnce() -> T,
    ) -> Result<&mut T, super::UiError> {
        if slot >= self.entries.len() {
            self.entries.resize_with(slot + 1, || None);
        }
        let entry = self
            .entries
            .get_mut(slot)
            .ok_or(super::UiError::StaleNode)?;
        if entry.is_none() {
            self.len = self.len.saturating_add(1);
        }
        Ok(entry.get_or_insert_with(f))
    }

    pub(super) fn insert(&mut self, slot: usize, value: T) -> Option<T> {
        if slot >= self.entries.len() {
            self.entries.resize_with(slot, || None);
            self.entries.push(Some(value));
            self.len = self.len.saturating_add(1);
            return None;
        }
        if let Some(entry) = self.entries.get_mut(slot) {
            let previous = entry.replace(value);
            if previous.is_none() {
                self.len = self.len.saturating_add(1);
            }
            return previous;
        }
        None
    }

    pub(super) fn remove(&mut self, slot: usize) -> Option<T> {
        let removed = self.entries.get_mut(slot).and_then(Option::take);
        if removed.is_some() {
            self.len = self.len.saturating_sub(1);
        }
        removed
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| entry.as_ref().map(|value| (slot, value)))
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(usize, &T) -> bool) -> bool {
        let mut removed = false;
        for (slot, entry) in self.entries.iter_mut().enumerate() {
            if let Some(value) = entry.as_ref()
                && !keep(slot, value)
            {
                *entry = None;
                self.len = self.len.saturating_sub(1);
                removed = true;
            }
        }
        removed
    }
}

#[cfg(test)]
impl<T> SparseColumn<T> {
    fn clear(&mut self) {
        self.entries.clear();
        self.len = 0;
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = (usize, &mut T)> {
        self.entries
            .iter_mut()
            .enumerate()
            .filter_map(|(slot, entry)| entry.as_mut().map(|value| (slot, value)))
    }
}

/// Open typed values stored on one node. Most nodes carry zero or two entries.
#[derive(Default)]
pub(super) struct NodeAttachments {
    entries: Vec<(TypeId, Box<dyn Any>)>,
}

impl NodeAttachments {
    pub(super) fn insert<T: 'static>(&mut self, value: T) -> Option<T> {
        let type_id = TypeId::of::<T>();
        if let Some(index) = self.entries.iter().position(|(id, _)| *id == type_id) {
            let Some(existing) = self.entries.get_mut(index).map(|(_, existing)| existing) else {
                self.entries.push((type_id, Box::new(value)));
                return None;
            };
            let old = std::mem::replace(existing, Box::new(value));
            return match old.downcast::<T>() {
                Ok(boxed) => Some(*boxed),
                Err(original) => {
                    if let Some((_, existing)) = self.entries.get_mut(index) {
                        let discarded = std::mem::replace(existing, original);
                        drop(discarded);
                    }
                    None
                }
            };
        }
        self.entries.push((type_id, Box::new(value)));
        None
    }

    pub(super) fn get<T: 'static>(&self) -> Option<&T> {
        let type_id = TypeId::of::<T>();
        self.entries
            .iter()
            .find(|(id, _)| *id == type_id)
            .and_then(|(_, value)| value.downcast_ref())
    }

    pub(super) fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        let type_id = TypeId::of::<T>();
        self.entries
            .iter_mut()
            .find(|(id, _)| *id == type_id)
            .and_then(|(_, value)| value.downcast_mut())
    }

    pub(super) fn remove<T: 'static>(&mut self) -> Option<T> {
        let type_id = TypeId::of::<T>();
        let index = self.entries.iter().position(|(id, _)| *id == type_id)?;
        if index >= self.entries.len() {
            return None;
        }
        let (_, value) = self.entries.swap_remove(index);
        match value.downcast::<T>() {
            Ok(boxed) => Some(*boxed),
            Err(original) => {
                self.entries.push((type_id, original));
                None
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
#[path = "sparse_tests.rs"]
mod tests;
