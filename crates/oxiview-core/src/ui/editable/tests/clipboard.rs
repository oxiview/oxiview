//! Headless tests for editor clipboard shortcuts, stale reply validation,
//! IME preedit policy, read-only and secure modes, cross-platform keymaps,
//! and semantic EditAction routing.

use super::super::keys::install_for_platform;
use super::*;
use crate::{NodeSemantics, SemanticRole, UiDispatchResult};
use oxiview_platform::{
    ClipboardRequest, ClipboardResponse, EditAction, EditMenuState, KeyCode, KeyModifiers,
    LogicalKey, PlatformCommand, RequestId, ShortcutPlatform, TextCommitKind, TextEditingCommand,
    TextInputEdit, TextInputEvent, WindowEvent,
};
use oxiview_text::{EditMode, MASK_CHAR, Selection};

fn primary(platform: ShortcutPlatform) -> KeyModifiers {
    platform.primary_modifier()
}

fn send_key(
    tree: &mut UiTree,
    code: KeyCode,
    logical: LogicalKey,
    modifiers: KeyModifiers,
    timestamp_ms: u64,
) -> UiDispatchResult {
    let down = tree
        .dispatch(
            &WindowEvent::Key {
                code,
                logical: logical.clone(),
                modifiers,
                pressed: true,
                repeat: false,
                timestamp: Duration::from_millis(timestamp_ms),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    tree.dispatch(
        &WindowEvent::Key {
            code,
            logical,
            modifiers,
            pressed: false,
            repeat: false,
            timestamp: Duration::from_millis(timestamp_ms + 10),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    down
}

fn send_char_shortcut(
    tree: &mut UiTree,
    code: KeyCode,
    letter: &str,
    modifiers: KeyModifiers,
    timestamp_ms: u64,
) -> UiDispatchResult {
    send_key(
        tree,
        code,
        LogicalKey::Character(letter.into()),
        modifiers,
        timestamp_ms,
    )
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

fn mount_editor(
    tree: &mut UiTree,
    control: Editable,
    y: f64,
) -> (NodeId, Rc<RefCell<Vec<String>>>) {
    let (_, style) = fixture();
    let commits = Rc::new(RefCell::new(Vec::new()));
    let log = commits.clone();
    let view = editable_text(control, style)
        .style(field(10.0, y, 260.0, 44.0))
        .semantics(NodeSemantics::new(SemanticRole::TextBox, "Input"))
        .on_editor_commit(move |text, _, _| log.borrow_mut().push(text.to_owned()));
    let id = tree.mount(tree.root(), view).unwrap();
    (id, commits)
}

fn setup_tree() -> UiTree {
    let (system, _) = fixture();
    let mut tree = UiTree::new().unwrap();
    tree.set_text_system(system);
    tree
}

#[test]
fn editor_copy_selected_text_queues_write_and_empty_selection_is_consumed_noop() {
    let mut tree = setup_tree();
    let control = Editable::new("hello world", EditMode::SingleLine);
    let (id, _) = mount_editor(&mut tree, control, 10.0);
    tree.focus(id).unwrap();
    let mods = primary(ShortcutPlatform::current());

    // Empty selection at caret 0: consumed as no-op, no clipboard request queued.
    let empty_copy = send_char_shortcut(&mut tree, KeyCode::KeyC, "c", mods, 10);
    assert!(empty_copy.key_handled);
    assert!(drain_clipboard(&mut tree).is_empty());

    // Select all then copy: produces ClipboardRequest::Write with full text.
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 30).key_handled);
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyC, "c", mods, 50).key_handled);
    let requests = drain_clipboard(&mut tree);
    assert_eq!(requests.len(), 1);
    assert!(matches!(
        &requests[0],
        ClipboardRequest::Write { text, .. } if text == "hello world"
    ));

    // Replying to framework Write marks clipboard_handled = true.
    let reply = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: requests[0].id(),
                result: Ok(ClipboardResponse::Written),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(reply.clipboard_handled);
}

#[test]
fn editor_paste_updates_source_and_commits_in_one_undo_step() {
    let mut tree = setup_tree();
    let control = Editable::new("hello", EditMode::SingleLine);
    let (id, commits) = mount_editor(&mut tree, control.clone(), 10.0);
    tree.focus(id).unwrap();
    let mods = primary(ShortcutPlatform::current());

    assert!(send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 10).key_handled);
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 30).key_handled);
    let requests = drain_clipboard(&mut tree);
    assert_eq!(requests.len(), 1);
    let ClipboardRequest::Read { id: req_id } = requests[0] else {
        panic!("expected ClipboardRequest::Read");
    };

    let result = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: req_id,
                result: Ok(ClipboardResponse::Read(Some("abc".into()))),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(result.clipboard_handled);
    assert_eq!(control.editor().borrow().source(), "abc");
    assert_eq!(commits.borrow().as_slice(), ["abc"]);
    assert_eq!(tree.semantics(id).unwrap().unwrap().value, "abc");

    // One Undo restores the original text completely.
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyZ, "z", mods, 60).key_handled);
    assert_eq!(control.editor().borrow().source(), "hello");
}

#[test]
fn editor_cut_deletes_only_after_written_reply_and_is_undoable() {
    let mut tree = setup_tree();
    let control = Editable::new("alpha beta", EditMode::SingleLine);
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    tree.focus(id).unwrap();
    let mods = primary(ShortcutPlatform::current());

    assert!(send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 10).key_handled);
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyX, "x", mods, 30).key_handled);
    let requests = drain_clipboard(&mut tree);
    assert_eq!(requests.len(), 1);
    assert!(matches!(
        &requests[0],
        ClipboardRequest::Write { text, .. } if text == "alpha beta"
    ));

    // Failed write preserves source and leaves undo stack empty.
    let failed = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: requests[0].id(),
                result: Err("denied".into()),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(failed.clipboard_handled);
    assert_eq!(control.editor().borrow().source(), "alpha beta");
    assert!(!control.editor().borrow().can_undo());

    // Retry Cut and confirm Written: deletes text and single Undo restores it.
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyX, "x", mods, 60).key_handled);
    let retry = drain_clipboard(&mut tree);
    assert_eq!(retry.len(), 1);
    let written = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: retry[0].id(),
                result: Ok(ClipboardResponse::Written),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(written.clipboard_handled);
    assert_eq!(control.editor().borrow().source(), "");
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyZ, "z", mods, 90).key_handled);
    assert_eq!(control.editor().borrow().source(), "alpha beta");
}

#[test]
fn single_line_paste_replaces_line_breaks_with_spaces() {
    let mut tree = setup_tree();
    let control = Editable::new("", EditMode::SingleLine);
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    tree.focus(id).unwrap();
    let mods = primary(ShortcutPlatform::current());

    assert!(send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 10).key_handled);
    let requests = drain_clipboard(&mut tree);
    assert_eq!(requests.len(), 1);
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: requests[0].id(),
            result: Ok(ClipboardResponse::Read(Some(
                "line1\r\nline2\nline3\u{2028}line4".into(),
            ))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(
        control.editor().borrow().source(),
        "line1 line2 line3 line4"
    );
}

#[test]
fn stale_paste_and_cut_replies_are_discarded_after_focus_revision_or_selection_changes() {
    let mut tree = setup_tree();
    let first = Editable::new("first", EditMode::SingleLine);
    let second = Editable::new("second", EditMode::SingleLine);
    let (id1, _) = mount_editor(&mut tree, first.clone(), 10.0);
    let (id2, _) = mount_editor(&mut tree, second.clone(), 70.0);
    let mods = primary(ShortcutPlatform::current());

    // 1. Focus switch invalidates pending Paste.
    tree.focus(id1).unwrap();
    send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 10);
    let req = drain_clipboard(&mut tree).pop().unwrap();
    tree.focus(id2).unwrap();
    let reply = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: req.id(),
                result: Ok(ClipboardResponse::Read(Some("stale".into()))),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(reply.clipboard_handled);
    assert_eq!(first.editor().borrow().source(), "first");
    assert_eq!(second.editor().borrow().source(), "second");

    // 2. Typing (revision bump) invalidates pending Paste.
    send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 40);
    let req = drain_clipboard(&mut tree).pop().unwrap();
    second
        .editor()
        .borrow_mut()
        .insert("!", Duration::from_millis(50))
        .unwrap();
    tree.refresh_editor(id2).unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: req.id(),
            result: Ok(ClipboardResponse::Read(Some("stale".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(second.editor().borrow().source(), "!second");

    // 3. Selection change invalidates pending Cut.
    send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 70);
    send_char_shortcut(&mut tree, KeyCode::KeyX, "x", mods, 90);
    let cut = drain_clipboard(&mut tree).pop().unwrap();
    second
        .editor()
        .borrow_mut()
        .set_selection(Selection::caret(1))
        .unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: cut.id(),
            result: Ok(ClipboardResponse::Written),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(second.editor().borrow().source(), "!second");
}

#[test]
fn ime_preedit_ignores_copy_cut_and_paste_uniformly() {
    let mut tree = setup_tree();
    let control = Editable::new("base", EditMode::SingleLine);
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    tree.focus(id).unwrap();
    let snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    tree.apply_text_input_event(
        TextInputEvent {
            session: snap.session,
            revision: snap.revision,
            sequence: 1,
            timestamp: Duration::from_millis(10),
            edit: TextInputEdit::SetMarked {
                range: 0..0,
                text: "nihao".into(),
                selection: 0..5,
            },
        },
        viewport(),
    )
    .unwrap();
    assert!(control.editor().borrow().presentation().marked.is_some());

    let mods = primary(ShortcutPlatform::current());
    for (index, (code, letter)) in [
        (KeyCode::KeyC, "c"),
        (KeyCode::KeyX, "x"),
        (KeyCode::KeyV, "v"),
    ]
    .into_iter()
    .enumerate()
    {
        let res = send_char_shortcut(&mut tree, code, letter, mods, 30 + (index as u64) * 30);
        assert!(res.key_handled);
        assert!(drain_clipboard(&mut tree).is_empty());
        assert_eq!(control.editor().borrow().presentation().text, "nihaobase");
        assert!(control.editor().borrow().presentation().marked.is_some());
    }
}

#[test]
fn read_only_editor_allows_selection_and_copy_degrades_cut_and_blocks_mutations() {
    let mut tree = setup_tree();
    let control = Editable::new("readonly", EditMode::MultiLine).read_only(true);
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    assert!(tree.is_editor_read_only(id).unwrap());
    assert!(tree.semantics(id).unwrap().unwrap().read_only);

    tree.focus(id).unwrap();
    assert_eq!(tree.focused_node(), Some(id));
    let mods = primary(ShortcutPlatform::current());

    // Select all and Copy succeed.
    send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 10);
    assert_eq!(control.editor().borrow().selection().range(), 0..8);
    send_char_shortcut(&mut tree, KeyCode::KeyC, "c", mods, 30);
    let copy = drain_clipboard(&mut tree);
    assert_eq!(copy.len(), 1);
    assert!(matches!(
        &copy[0],
        ClipboardRequest::Write { text, .. } if text == "readonly"
    ));

    // Cut degrades to Copy: writes clipboard, does NOT delete text on Written reply.
    send_char_shortcut(&mut tree, KeyCode::KeyX, "x", mods, 50);
    let cut = drain_clipboard(&mut tree);
    assert_eq!(cut.len(), 1);
    assert!(matches!(
        &cut[0],
        ClipboardRequest::Write { text, .. } if text == "readonly"
    ));
    let reply = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: cut[0].id(),
                result: Ok(ClipboardResponse::Written),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(reply.clipboard_handled);
    assert_eq!(control.editor().borrow().source(), "readonly");

    // Paste, Backspace, Enter, Undo, Redo, and TextInput Commit/SetMarked do not modify content.
    send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 70);
    assert!(drain_clipboard(&mut tree).is_empty());
    send_key(
        &mut tree,
        KeyCode::Backspace,
        LogicalKey::Named(KeyCode::Backspace),
        KeyModifiers::default(),
        90,
    );
    send_key(
        &mut tree,
        KeyCode::Enter,
        LogicalKey::Named(KeyCode::Enter),
        KeyModifiers::default(),
        110,
    );
    let snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    assert!(snap.read_only);
    let committed = tree
        .apply_text_input_event(
            TextInputEvent {
                session: snap.session,
                revision: snap.revision,
                sequence: 1,
                timestamp: Duration::from_millis(130),
                edit: TextInputEdit::Commit {
                    range: 0..8,
                    text: "hacked".into(),
                    kind: TextCommitKind::Typing,
                },
            },
            viewport(),
        )
        .unwrap();
    assert!(!committed);
    assert_eq!(control.editor().borrow().source(), "readonly");
}

#[test]
fn secure_editor_blocks_copy_cut_redacts_semantics_and_snapshot_and_allows_paste() {
    let mut tree = setup_tree();
    let control = Editable::new("s3cr3t", EditMode::SingleLine).secure(true);
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    assert!(tree.is_editor_secure(id).unwrap());
    assert!(tree.semantics(id).unwrap().unwrap().value.is_empty());

    tree.focus(id).unwrap();
    let snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    assert!(snap.secure);
    assert_eq!(snap.text, MASK_CHAR.to_string().repeat(6));
    assert!(!snap.text.contains("s3cr3t"));
    assert!(snap.is_valid());

    // Caret and selection align with masked bullets; Copy and Cut are blocked.
    let mods = primary(ShortcutPlatform::current());
    send_char_shortcut(&mut tree, KeyCode::KeyA, "a", mods, 10);
    let selected_snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    assert_eq!(selected_snap.selection, 0..snap.text.len());
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyC, "c", mods, 30).key_handled);
    assert!(drain_clipboard(&mut tree).is_empty());
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyX, "x", mods, 50).key_handled);
    assert!(drain_clipboard(&mut tree).is_empty());
    assert_eq!(control.editor().borrow().source(), "s3cr3t");

    // Paste is allowed in secure mode and still redacts semantics & snapshot.
    assert!(send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 70).key_handled);
    let req = drain_clipboard(&mut tree).pop().unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: req.id(),
            result: Ok(ClipboardResponse::Read(Some("p@ss".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(control.editor().borrow().source(), "p@ss");
    assert!(tree.semantics(id).unwrap().unwrap().value.is_empty());
    let pasted_snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    assert_eq!(pasted_snap.text, MASK_CHAR.to_string().repeat(4));
    assert!(pasted_snap.is_valid());

    // Native typing maps masked ranges back to real offsets and paints cleanly.
    tree.apply_text_input_event(
        TextInputEvent {
            session: pasted_snap.session,
            revision: pasted_snap.revision,
            sequence: 1,
            timestamp: Duration::from_millis(90),
            edit: TextInputEdit::Commit {
                range: pasted_snap.selection,
                text: "!".into(),
                kind: TextCommitKind::Typing,
            },
        },
        viewport(),
    )
    .unwrap();
    assert_eq!(control.editor().borrow().source(), "p@ss!");
    tree.paint(viewport(), 1.0).unwrap();

    // Toggling secure off restores plaintext in semantics and snapshot.
    assert!(tree.set_editor_secure(id, false).unwrap());
    assert_eq!(tree.semantics(id).unwrap().unwrap().value, "p@ss!");
    let revealed_snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    assert!(!revealed_snap.secure);
    assert_eq!(revealed_snap.text, "p@ss!");
}

fn assert_platform_clipboard_bindings(platform: ShortcutPlatform) {
    let mut tree = setup_tree();
    let control = Editable::new("hello", EditMode::SingleLine);
    let (id, _) = mount_editor(&mut tree, control, 10.0);
    install_for_platform(&mut tree, id, EditMode::SingleLine, platform).unwrap();
    tree.focus(id).unwrap();

    let ctrl = KeyModifiers {
        control: true,
        ..Default::default()
    };
    let meta = KeyModifiers {
        meta: true,
        ..Default::default()
    };
    let shift = KeyModifiers {
        shift: true,
        ..Default::default()
    };

    assert!(send_char_shortcut(&mut tree, KeyCode::KeyA, "a", ctrl, 10).key_handled);
    assert!(!send_char_shortcut(&mut tree, KeyCode::KeyC, "c", meta, 30).key_handled);
    assert!(drain_clipboard(&mut tree).is_empty());

    for (code, logical, mods, ms) in [
        (KeyCode::KeyC, LogicalKey::Character("c".into()), ctrl, 50),
        (
            KeyCode::Insert,
            LogicalKey::Named(KeyCode::Insert),
            ctrl,
            70,
        ),
        (KeyCode::KeyX, LogicalKey::Character("x".into()), ctrl, 130),
        (
            KeyCode::Delete,
            LogicalKey::Named(KeyCode::Delete),
            shift,
            150,
        ),
    ] {
        assert!(send_key(&mut tree, code, logical, mods, ms).key_handled);
        assert!(matches!(
            drain_clipboard(&mut tree).as_slice(),
            [ClipboardRequest::Write { text, .. }] if text == "hello"
        ));
    }

    for (code, logical, mods, ms) in [
        (KeyCode::KeyV, LogicalKey::Character("v".into()), ctrl, 90),
        (
            KeyCode::Insert,
            LogicalKey::Named(KeyCode::Insert),
            shift,
            110,
        ),
    ] {
        assert!(send_key(&mut tree, code, logical, mods, ms).key_handled);
        assert!(matches!(
            drain_clipboard(&mut tree).as_slice(),
            [ClipboardRequest::Read { .. }]
        ));
    }
}

#[test]
fn cross_platform_keymap_binds_ctrl_and_cua_shortcuts_on_windows_and_linux() {
    assert_platform_clipboard_bindings(ShortcutPlatform::Windows);
    assert_platform_clipboard_bindings(ShortcutPlatform::Linux);
}

fn dispatch_edit_action(tree: &mut UiTree, action: EditAction, ms: u64) -> UiDispatchResult {
    tree.dispatch(
        &WindowEvent::EditAction {
            action,
            timestamp: Duration::from_millis(ms),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap()
}

#[test]
fn semantic_edit_action_routes_to_editor_and_static_selectable_text() {
    let mut tree = setup_tree();
    let (_, style) = fixture();
    let static_id = tree
        .mount(
            tree.root(),
            crate::text("static copy", style)
                .selectable(true)
                .style(field(10.0, 10.0, 260.0, 32.0)),
        )
        .unwrap();
    let control = Editable::new("editable", EditMode::SingleLine);
    let (editor_id, _) = mount_editor(&mut tree, control.clone(), 60.0);

    assert_eq!(tree.edit_menu_state(), EditMenuState::default());

    tree.focus(static_id).unwrap();
    assert_eq!(
        tree.edit_menu_state(),
        EditMenuState {
            can_copy: false,
            can_select_all: true,
        }
    );
    assert!(dispatch_edit_action(&mut tree, EditAction::SelectAll, 10).key_handled);
    assert_eq!(
        tree.edit_menu_state(),
        EditMenuState {
            can_copy: true,
            can_select_all: true,
        }
    );
    dispatch_edit_action(&mut tree, EditAction::Copy, 20);
    assert!(matches!(
        drain_clipboard(&mut tree).as_slice(),
        [ClipboardRequest::Write { text, .. }] if text == "static copy"
    ));

    tree.focus(editor_id).unwrap();
    assert_eq!(tree.edit_menu_state(), EditMenuState::default());
    dispatch_edit_action(&mut tree, EditAction::SelectAll, 30);
    dispatch_edit_action(&mut tree, EditAction::Paste, 40);
    let req = drain_clipboard(&mut tree).pop().unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: req.id(),
            result: Ok(ClipboardResponse::Read(Some("replaced".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(control.editor().borrow().source(), "replaced");
    dispatch_edit_action(&mut tree, EditAction::Undo, 50);
    assert_eq!(control.editor().borrow().source(), "editable");
    dispatch_edit_action(&mut tree, EditAction::Redo, 60);
    assert_eq!(control.editor().borrow().source(), "replaced");

    let host_reply = tree
        .dispatch(
            &WindowEvent::Clipboard {
                id: RequestId(7),
                result: Ok(ClipboardResponse::Written),
            },
            viewport(),
            |_, _, _| {},
        )
        .unwrap();
    assert!(!host_reply.clipboard_handled);
}

#[test]
fn editor_max_chars_truncates_oversized_paste_in_one_undo_step() {
    let mut tree = setup_tree();
    let control = Editable::new("hi", EditMode::MultiLine).max_chars(Some(5));
    let (id, _) = mount_editor(&mut tree, control.clone(), 10.0);
    tree.focus(id).unwrap();
    control
        .editor()
        .borrow_mut()
        .set_selection(Selection::caret(2))
        .unwrap();
    let mods = primary(ShortcutPlatform::current());
    send_char_shortcut(&mut tree, KeyCode::KeyV, "v", mods, 10);
    let req = drain_clipboard(&mut tree).pop().unwrap();
    tree.dispatch(
        &WindowEvent::Clipboard {
            id: req.id(),
            result: Ok(ClipboardResponse::Read(Some("123456789".into()))),
        },
        viewport(),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(control.editor().borrow().source(), "hi123");

    // Single Undo restores "hi", never the untruncated string.
    send_char_shortcut(&mut tree, KeyCode::KeyZ, "z", mods, 30);
    assert_eq!(control.editor().borrow().source(), "hi");
    assert!(!control.editor().borrow().can_undo());

    // Delete-backward in read-only is blocked via TextEditingCommand as well.
    tree.set_editor_read_only(id, true).unwrap();
    let snap = tree
        .focused_text_input_snapshot(viewport())
        .unwrap()
        .unwrap();
    let deleted = tree
        .apply_text_input_event(
            TextInputEvent {
                session: snap.session,
                revision: snap.revision,
                sequence: 1,
                timestamp: Duration::from_millis(50),
                edit: TextInputEdit::Command(TextEditingCommand::DeleteBackward),
            },
            viewport(),
        )
        .unwrap();
    assert!(!deleted);
    assert_eq!(control.editor().borrow().source(), "hi");
}
