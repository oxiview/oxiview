//! Open node attachments, deferred command outcomes, and column lifecycle.
#![allow(clippy::unwrap_used)]

use super::{Reservation, Style, UiCommands, UiError, UiTree, keyed_for, node};
use oxiview_base::Size;
use oxiview_platform::WindowEvent;
use oxiview_reactive::ReactiveError;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

fn as_reactive(error: ReactiveError) -> UiError {
    UiError::Reactive(error.to_string())
}

struct LabelDrop {
    label: &'static str,
    trace: Rc<RefCell<Vec<&'static str>>>,
}

impl Drop for LabelDrop {
    fn drop(&mut self) {
        self.trace.borrow_mut().push(self.label);
    }
}

fn label(trace: &Rc<RefCell<Vec<&'static str>>>, name: &'static str) -> LabelDrop {
    LabelDrop {
        label: name,
        trace: Rc::clone(trace),
    }
}

#[test]
fn one_node_keeps_distinct_attachment_types_until_the_map_is_empty() {
    let mut tree = UiTree::new().unwrap();
    let id = tree.append(tree.root(), Style::default()).unwrap();
    let cell = Rc::new(Cell::new(1_usize));

    assert_eq!(tree.set_attachment(id, 7_u32).unwrap(), None);
    assert_eq!(tree.set_attachment(id, 9_u32).unwrap(), Some(7));
    assert!(
        tree.set_attachment(id, "label".to_owned())
            .unwrap()
            .is_none()
    );
    assert!(tree.set_attachment(id, Rc::clone(&cell)).unwrap().is_none());
    assert_eq!(tree.attachment::<u32>(id).unwrap(), Some(&9));
    assert_eq!(
        tree.attachment::<String>(id).unwrap().map(String::as_str),
        Some("label")
    );
    assert!(tree.attachment::<bool>(id).unwrap().is_none());
    *tree.attachment_mut::<u32>(id).unwrap().unwrap() = 4;
    tree.attachment::<Rc<Cell<usize>>>(id)
        .unwrap()
        .unwrap()
        .set(6);
    assert_eq!(tree.attachment::<u32>(id).unwrap(), Some(&4));
    assert_eq!(cell.get(), 6);

    assert_eq!(
        tree.remove_attachment::<String>(id).unwrap().as_deref(),
        Some("label")
    );
    assert!(tree.arena.attachments.contains(id.slot));
    assert!(tree.attachment::<String>(id).unwrap().is_none());
    assert_eq!(tree.remove_attachment::<u32>(id).unwrap(), Some(4));
    assert!(
        tree.remove_attachment::<Rc<Cell<usize>>>(id)
            .unwrap()
            .is_some()
    );
    assert!(tree.remove_attachment::<u32>(id).unwrap().is_none());
    assert!(!tree.arena.attachments.contains(id.slot));
    assert!(tree.attachment::<u32>(id).unwrap().is_none());
}

#[test]
fn view_attachment_is_installed_when_the_description_mounts() {
    let mut tree = UiTree::new().unwrap();
    let cell = Rc::new(Cell::new(2_usize));
    let id = tree
        .mount(
            tree.root(),
            node()
                .attachment(11_u32)
                .attachment("mounted".to_owned())
                .attachment(Rc::clone(&cell)),
        )
        .unwrap();
    assert_eq!(tree.attachment::<u32>(id).unwrap(), Some(&11));
    assert_eq!(
        tree.attachment::<String>(id).unwrap().map(String::as_str),
        Some("mounted")
    );
    tree.attachment::<Rc<Cell<usize>>>(id)
        .unwrap()
        .unwrap()
        .set(5);
    assert_eq!(cell.get(), 5);
}

#[test]
fn deferred_attachment_commands_report_validation_in_submission_order() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let live = tree.append(root, Style::default()).unwrap();
    let removed = tree.append(root, Style::default()).unwrap();
    tree.remove(removed).unwrap();
    let foreign = UiTree::new().unwrap().root();
    let reservation = Reservation::new(&tree.arena.identities).unwrap();
    let reserved = reservation.id;

    assert_eq!(
        tree.set_attachment(reserved, 1_u32),
        Err(UiError::NotYetCreated)
    );
    assert_eq!(
        tree.attachment::<u32>(reserved),
        Err(UiError::NotYetCreated)
    );
    assert_eq!(tree.attachment_mut::<u32>(removed), Err(UiError::StaleNode));
    assert_eq!(
        tree.remove_attachment::<u32>(foreign),
        Err(UiError::ForeignNode)
    );

    let mut commands = UiCommands::new(&tree);
    commands.set_attachment(live, 1_u32).unwrap();
    commands.set_attachment(live, "row".to_owned()).unwrap();
    commands.set_attachment(live, 4_u32).unwrap();
    commands.remove_attachment::<u32>(live).unwrap();
    commands.set_attachment(removed, 9_u32).unwrap();
    commands.remove_attachment::<String>(removed).unwrap();
    commands.set_attachment(reserved, 3_u32).unwrap();
    commands.remove_attachment::<u32>(reserved).unwrap();
    commands.set_attachment(foreign, true).unwrap();
    tree.enqueue(commands).unwrap();

    let applied = tree
        .flush_updates(Size::new(120.0, 80.0), |_, _, _| {})
        .unwrap();
    let outcomes = &applied.reports[0].outcomes;
    assert_eq!(outcomes.len(), 9);
    assert!(
        outcomes[..4]
            .iter()
            .all(|outcome| outcome.result.is_ok() && outcome.node == Some(live))
    );
    assert_eq!(outcomes[4].node, Some(removed));
    assert_eq!(outcomes[4].result, Err(UiError::StaleNode));
    assert_eq!(outcomes[5].result, Err(UiError::StaleNode));
    assert_eq!(outcomes[6].node, Some(reserved));
    assert_eq!(outcomes[6].result, Err(UiError::NotYetCreated));
    assert_eq!(outcomes[7].result, Err(UiError::NotYetCreated));
    assert_eq!(outcomes[8].node, Some(foreign));
    assert_eq!(outcomes[8].result, Err(UiError::ForeignNode));
    assert_eq!(
        tree.attachment::<String>(live).unwrap().map(String::as_str),
        Some("row")
    );
    assert!(tree.attachment::<u32>(live).unwrap().is_none());
    assert!(tree.arena.attachments.contains(live.slot));
    assert!(!tree.arena.attachments.contains(removed.slot));
    assert!(!tree.arena.attachments.contains(reserved.slot));
}

#[test]
fn attachment_commands_reject_a_closed_queue_without_installing() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let trace = Rc::new(RefCell::new(Vec::new()));
    let mut commands = UiCommands::new(&tree);
    commands
        .set_attachment(root, label(&trace, "queued"))
        .unwrap();
    tree.enqueue(commands).unwrap();

    let result = tree
        .dispatch(&WindowEvent::Destroyed, Size::new(40.0, 40.0), |_, _, _| {})
        .unwrap();
    assert_eq!(result.reports[0].outcomes.len(), 1);
    assert_eq!(result.reports[0].outcomes[0].node, Some(root));
    assert_eq!(
        result.reports[0].outcomes[0].result,
        Err(UiError::QueueClosed)
    );
    assert_eq!(*trace.borrow(), ["queued"]);

    let mut commands = UiCommands::new(&tree);
    assert_eq!(
        commands.set_attachment(root, 1_u32),
        Err(UiError::QueueClosed)
    );
    assert_eq!(
        commands.remove_attachment::<u32>(root),
        Err(UiError::QueueClosed)
    );
    assert_eq!(tree.set_attachment(root, 1_u32), Err(UiError::Closed));
    assert_eq!(tree.attachment::<u32>(root), Err(UiError::Closed));
}

#[test]
fn attachments_survive_reparent_and_keyed_reordering() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let left = tree.append(root, Style::default()).unwrap();
    let right = tree.append(root, Style::default()).unwrap();
    let child = tree.append(left, Style::default()).unwrap();
    tree.set_attachment(child, 5_u32).unwrap();
    tree.reparent(child, right, 0).unwrap();
    assert_eq!(tree.parent(child).unwrap(), Some(right));
    assert_eq!(tree.attachment::<u32>(child).unwrap(), Some(&5));
    assert!(tree.arena.attachments.contains(child.slot));

    let scope = oxiview_reactive::Scope::new().unwrap();
    let rows = scope
        .run(|| oxiview_reactive::signal(vec!["a", "b"]))
        .unwrap();
    let mounted = Rc::new(RefCell::new(HashMap::<&'static str, super::NodeId>::new()));
    let recorded = Rc::clone(&mounted);
    let container = tree
        .mount(
            root,
            keyed_for(
                rows,
                |item| *item,
                move |item| {
                    let name = item.get().map_err(as_reactive)?;
                    let mounted = Rc::clone(&recorded);
                    Ok(node().attachment(name.to_owned()).on_mount(move |id| {
                        mounted.borrow_mut().insert(name, id);
                    }))
                },
            ),
        )
        .unwrap();
    let a = mounted.borrow()["a"];
    let b = mounted.borrow()["b"];
    rows.set(vec!["b", "a"]).unwrap();
    tree.flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    assert_eq!(tree.children(container).unwrap(), &[b, a]);
    assert_eq!(
        tree.attachment::<String>(a).unwrap().map(String::as_str),
        Some("a")
    );
    assert_eq!(
        tree.attachment::<String>(b).unwrap().map(String::as_str),
        Some("b")
    );
    assert_eq!(tree.attachment::<u32>(child).unwrap(), Some(&5));
}

#[test]
fn removing_a_subtree_drops_attachments_child_before_parent() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let parent = tree.append(root, Style::default()).unwrap();
    let left = tree.append(parent, Style::default()).unwrap();
    let right = tree.append(parent, Style::default()).unwrap();
    let leaf = tree.append(left, Style::default()).unwrap();
    let trace = Rc::new(RefCell::new(Vec::new()));
    tree.set_attachment(root, 7_u32).unwrap();
    tree.set_attachment(leaf, label(&trace, "S")).unwrap();
    tree.set_attachment(left, label(&trace, "Q")).unwrap();
    tree.set_attachment(right, label(&trace, "R")).unwrap();
    tree.set_attachment(parent, label(&trace, "P")).unwrap();

    tree.remove(parent).unwrap();
    assert_eq!(*trace.borrow(), ["S", "Q", "R", "P"]);
    assert_eq!(tree.attachment::<u32>(root).unwrap(), Some(&7));
    assert!(tree.arena.attachments.contains(root.slot));
    for id in [parent, left, right, leaf] {
        assert!(!tree.arena.attachments.contains(id.slot));
        assert!(matches!(
            tree.attachment::<LabelDrop>(id),
            Err(UiError::StaleNode)
        ));
    }
}

#[test]
fn clear_preserves_the_root_attachment_and_drops_descendants_first() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let child = tree.append(root, Style::default()).unwrap();
    let leaf = tree.append(child, Style::default()).unwrap();
    let trace = Rc::new(RefCell::new(Vec::new()));
    tree.set_attachment(root, 7_u32).unwrap();
    tree.set_attachment(leaf, label(&trace, "leaf")).unwrap();
    tree.set_attachment(child, label(&trace, "child")).unwrap();

    tree.clear(root).unwrap();
    assert_eq!(*trace.borrow(), ["leaf", "child"]);
    assert_eq!(tree.children(root).unwrap(), &[]);
    assert_eq!(tree.attachment::<u32>(root).unwrap(), Some(&7));
    assert!(tree.arena.attachments.contains(root.slot));
    assert!(!tree.arena.attachments.contains(child.slot));
    assert!(!tree.arena.attachments.contains(leaf.slot));
    assert_eq!(tree.root(), root);
}

#[test]
fn recycled_slots_do_not_inherit_attachments() {
    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let trace = Rc::new(RefCell::new(Vec::new()));
    let old = tree.append(root, Style::default()).unwrap();
    tree.set_attachment(old, 42_u32).unwrap();
    tree.set_attachment(old, "old".to_owned()).unwrap();
    tree.set_attachment(old, label(&trace, "old")).unwrap();
    tree.remove(old).unwrap();
    assert_eq!(*trace.borrow(), ["old"]);

    let new_id = tree.append(root, Style::default()).unwrap();
    assert_eq!(old.slot, new_id.slot);
    assert_ne!(old.generation, new_id.generation);
    assert!(tree.attachment::<u32>(new_id).unwrap().is_none());
    assert!(tree.attachment::<String>(new_id).unwrap().is_none());
    assert!(tree.attachment::<LabelDrop>(new_id).unwrap().is_none());
    assert!(!tree.arena.attachments.contains(new_id.slot));
    assert_eq!(tree.attachment::<u32>(old), Err(UiError::StaleNode));
    assert_eq!(*trace.borrow(), ["old"]);
}
