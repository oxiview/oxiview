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
mod tests {
    use super::{NodeAttachments, SparseColumn};
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn column_starts_empty_without_heap_capacity() {
        let column = SparseColumn::<u32>::new();
        assert_eq!(column.len(), 0);
        assert!(column.is_empty());
        assert_eq!(column.entries.capacity(), 0);
        assert!(!column.contains(0));
        assert!(column.get(0).is_none());
        assert!(SparseColumn::<u32>::default().is_empty());
    }

    #[test]
    fn column_tracks_occupied_slots_across_insert_replace_and_remove() {
        let mut column = SparseColumn::new();
        assert!(column.insert(3, "c").is_none());
        assert_eq!(column.len(), 1);
        assert!(!column.is_empty());
        assert!(column.contains(3));
        assert!(!column.contains(0));
        assert!(!column.contains(2));
        assert_eq!(column.get(3), Some(&"c"));
        assert_eq!(column.insert(3, "c2"), Some("c"));
        assert_eq!(column.len(), 1);
        assert_eq!(column.insert(0, "a"), None);
        assert_eq!(column.len(), 2);
        if let Some(slot) = column.get_mut(0) {
            *slot = "a2";
        }
        assert_eq!(column.get(0), Some(&"a2"));
        let mut created = 0;
        assert_eq!(
            column
                .get_or_insert_with(5, || {
                    created += 1;
                    "e"
                })
                .copied(),
            Ok("e")
        );
        assert_eq!(created, 1);
        assert_eq!(column.len(), 3);
        assert_eq!(
            column
                .get_or_insert_with(5, || {
                    created += 1;
                    "other"
                })
                .copied(),
            Ok("e")
        );
        assert_eq!(created, 1);
        assert_eq!(column.remove(1), None);
        assert_eq!(column.len(), 3);
        assert_eq!(column.remove(0), Some("a2"));
        assert_eq!(column.len(), 2);
        assert!(!column.contains(0));
        let mut slots: Vec<_> = column.iter().map(|(slot, value)| (slot, *value)).collect();
        assert_eq!(slots, vec![(3, "c2"), (5, "e")]);
        for (_, value) in column.iter_mut() {
            if *value == "e" {
                *value = "ee";
            }
        }
        slots = column.iter().map(|(slot, value)| (slot, *value)).collect();
        assert_eq!(slots, vec![(3, "c2"), (5, "ee")]);
        column.clear();
        assert!(column.is_empty());
        assert_eq!(column.len(), 0);
        assert!(column.get(3).is_none());
    }

    #[test]
    fn attachments_keep_distinct_types_and_report_emptiness() {
        let mut attachments = NodeAttachments::default();
        assert!(attachments.is_empty());
        assert!(attachments.insert(7_u32).is_none());
        assert_eq!(attachments.insert(9_u32), Some(7));
        assert!(attachments.insert("label".to_owned()).is_none());
        let cell = Rc::new(Cell::new(1_usize));
        assert!(attachments.insert(Rc::clone(&cell)).is_none());
        assert!(!attachments.is_empty());
        assert_eq!(attachments.get::<u32>(), Some(&9));
        assert_eq!(
            attachments.get::<String>().map(String::as_str),
            Some("label")
        );
        if let Some(value) = attachments.get_mut::<u32>() {
            *value = 4;
        }
        assert_eq!(attachments.get::<u32>(), Some(&4));
        if let Some(stored) = attachments.get::<Rc<Cell<usize>>>() {
            stored.set(6);
        }
        assert_eq!(cell.get(), 6);
        assert_eq!(attachments.remove::<String>().as_deref(), Some("label"));
        assert!(attachments.get::<String>().is_none());
        assert!(attachments.get::<u32>().is_some());
        assert!(!attachments.is_empty());
        assert_eq!(attachments.remove::<u32>(), Some(4));
        assert!(attachments.remove::<Rc<Cell<usize>>>().is_some());
        assert!(attachments.remove::<u32>().is_none());
        assert!(attachments.is_empty());
    }
}
