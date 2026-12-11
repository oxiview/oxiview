//! Headless tests for TextField and TextArea clipboard, max_chars undo, read-only, and secure modes.

use oxiview_base::Size;
use oxiview_core::{TextStyle, TextSystem, UiTree};
use oxiview_platform::{
    ClipboardRequest, ClipboardResponse, KeyCode, LogicalKey, PlatformCommand, ShortcutPlatform,
    WindowEvent,
};
use oxiview_reactive::{Scope, signal};
use oxiview_widgets::{TextArea, TextField};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[expect(
    clippy::unwrap_used,
    reason = "fixture font and tree initialization panic on failure in integration tests"
)]
fn setup_tree() -> UiTree {
    let mut system = TextSystem::without_system_fonts();
    system
        .register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())
        .unwrap();
    let mut tree = UiTree::new().unwrap();
    tree.set_text_system(Rc::new(RefCell::new(system)));
    tree
}

fn viewport() -> Size {
    Size::new(360.0, 240.0)
}

#[expect(
    clippy::unwrap_used,
    reason = "fixture shortcut dispatch panics on error in integration tests"
)]
fn shortcut(tree: &mut UiTree, code: KeyCode, letter: &str, ms: u64) {
    let modifiers = ShortcutPlatform::current().primary_modifier();
    for (pressed, offset) in [(true, 0), (false, 10)] {
        tree.dispatch(
            &WindowEvent::Key {
                code,
                logical: LogicalKey::Character(letter.into()),
                modifiers,
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(ms + offset),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    }
}

fn drain_clipboard(tree: &mut UiTree) -> Vec<ClipboardRequest> {
    let mut commands = Vec::new();
    tree.drain_text_clipboard_commands(&mut commands);
    commands
        .into_iter()
        .filter_map(|command| match command {
            PlatformCommand::Clipboard(request) => Some(request),
            _ => None,
        })
        .collect()
}

#[test]
fn text_field_bound_view_copy_paste_updates_signal_and_undoes_in_one_step() {
    let scope = Scope::new().unwrap();
    let value = scope.run(|| signal("hello".to_owned())).unwrap();
    let mut tree = setup_tree();
    let field = TextField::new("");
    let view = field.bound_view("Name", TextStyle::default(), value);
    tree.mount(tree.root(), view).unwrap();
    let editor_id = field.node().unwrap();
    tree.focus(editor_id).unwrap();

    shortcut(&mut tree, KeyCode::KeyA, "a", 10);
    shortcut(&mut tree, KeyCode::KeyC, "c", 30);
    let writes = drain_clipboard(&mut tree);
    assert!(matches!(
        writes.as_slice(),
        [ClipboardRequest::Write { text, .. }] if text == "hello"
    ));

    shortcut(&mut tree, KeyCode::KeyV, "v", 50);
    let read = drain_clipboard(&mut tree).pop().unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: read.id(),
            result: Ok(ClipboardResponse::Read(Some("world".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(field.editor().borrow().source(), "world");
    assert_eq!(value.get().unwrap(), "world");

    shortcut(&mut tree, KeyCode::KeyZ, "z", 70);
    assert_eq!(field.editor().borrow().source(), "hello");
    assert_eq!(value.get().unwrap(), "hello");
}

#[test]
fn text_area_max_chars_truncates_paste_in_single_undo_step_and_syncs_signal() {
    let scope = Scope::new().unwrap();
    let value = scope.run(|| signal("ab".to_owned())).unwrap();
    let mut tree = setup_tree();
    let area = TextArea::new("ab")
        .max_chars(Some(6))
        .show_character_count(true);
    let view = area.bound_view("Bio", TextStyle::default(), value);
    tree.mount(tree.root(), view).unwrap();
    let editor_id = area.node().unwrap();
    tree.focus(editor_id).unwrap();

    shortcut(&mut tree, KeyCode::KeyA, "a", 10);
    shortcut(&mut tree, KeyCode::KeyV, "v", 30);
    let read = drain_clipboard(&mut tree).pop().unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: read.id(),
            result: Ok(ClipboardResponse::Read(Some("0123456789".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(area.editor().borrow().source(), "012345");
    assert_eq!(value.get().unwrap(), "012345");

    // One single Undo restores "ab" directly (not an untruncated intermediate entry).
    shortcut(&mut tree, KeyCode::KeyZ, "z", 50);
    assert_eq!(area.editor().borrow().source(), "ab");
    assert_eq!(value.get().unwrap(), "ab");
    assert!(!area.editor().borrow().can_undo());
}

#[test]
fn text_field_secure_reveal_action_and_read_only_work_across_controls() {
    let mut tree = setup_tree();
    let password = TextField::new("hunter2").secure(true);
    tree.mount(tree.root(), password.view("Password", TextStyle::default()))
        .unwrap();
    let id = password.node().unwrap();
    tree.focus(id).unwrap();

    // sync_value redacts plaintext while secure.
    password.sync_value(&mut tree).unwrap();
    assert!(tree.semantics(id).unwrap().unwrap().value.is_empty());

    // Copy is blocked while secure.
    shortcut(&mut tree, KeyCode::KeyA, "a", 10);
    shortcut(&mut tree, KeyCode::KeyC, "c", 30);
    assert!(drain_clipboard(&mut tree).is_empty());

    // Reveal action toggles masking while preserving focus and selection.
    assert!(
        tree.invoke_action(id, TextField::TOGGLE_REVEAL_ACTION)
            .unwrap()
    );
    assert!(!password.is_secure());
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(tree.semantics(id).unwrap().unwrap().value, "hunter2");

    // Read-only TextArea allows copy and blocks paste.
    let area = TextArea::new("notes").read_only(true);
    tree.mount(tree.root(), area.view("Notes", TextStyle::default()))
        .unwrap();
    let area_id = area.node().unwrap();
    assert!(area.is_read_only());
    tree.focus(area_id).unwrap();
    shortcut(&mut tree, KeyCode::KeyA, "a", 50);
    shortcut(&mut tree, KeyCode::KeyC, "c", 70);
    assert!(matches!(
        drain_clipboard(&mut tree).as_slice(),
        [ClipboardRequest::Write { text, .. }] if text == "notes"
    ));
    shortcut(&mut tree, KeyCode::KeyV, "v", 90);
    assert!(drain_clipboard(&mut tree).is_empty());
}
