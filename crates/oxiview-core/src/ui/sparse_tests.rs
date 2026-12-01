//! Sparse column storage and slot reuse tests.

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
    assert_insert_with_only_creates_missing_slot(&mut column);
    assert_eq!(column.remove(1), None);
    assert_eq!(column.len(), 3);
    assert_eq!(column.remove(0), Some("a2"));
    assert_eq!(column.len(), 2);
    assert!(!column.contains(0));
    assert_mutable_iteration_updates_only_existing_slots(&mut column);

    column.clear();
    assert!(column.is_empty());
    assert_eq!(column.len(), 0);
    assert!(column.get(3).is_none());
}

fn assert_mutable_iteration_updates_only_existing_slots(column: &mut SparseColumn<&str>) {
    let mut slots: Vec<_> = column.iter().map(|(slot, value)| (slot, *value)).collect();
    assert_eq!(slots, vec![(3, "c2"), (5, "e")]);
    for (_, value) in column.iter_mut() {
        if *value == "e" {
            *value = "ee";
        }
    }
    slots = column.iter().map(|(slot, value)| (slot, *value)).collect();
    assert_eq!(slots, vec![(3, "c2"), (5, "ee")]);
}

fn assert_insert_with_only_creates_missing_slot(column: &mut SparseColumn<&str>) {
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
