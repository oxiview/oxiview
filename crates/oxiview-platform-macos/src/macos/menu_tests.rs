use super::*;
use oxiview_base::Rect;
use oxiview_platform::TextInputSession;

fn editor_snapshot(
    selection: std::ops::Range<usize>,
    read_only: bool,
    secure: bool,
    can_undo: bool,
    can_redo: bool,
) -> TextInputSnapshot {
    TextInputSnapshot {
        session: TextInputSession(1),
        revision: 1,
        acknowledged: 0,
        text: "abcdef".into(),
        selection,
        marked: None,
        caret: Rect::new(0.0, 0.0, 1.0, 16.0),
        geometry: Vec::new(),
        read_only,
        secure,
        can_undo,
        can_redo,
    }
}

fn enabled_matrix(snapshot: Option<&TextInputSnapshot>, menu_state: EditMenuState) -> [bool; 6] {
    [
        edit_action_enabled(snapshot, menu_state, EditAction::Undo),
        edit_action_enabled(snapshot, menu_state, EditAction::Redo),
        edit_action_enabled(snapshot, menu_state, EditAction::Cut),
        edit_action_enabled(snapshot, menu_state, EditAction::Copy),
        edit_action_enabled(snapshot, menu_state, EditAction::Paste),
        edit_action_enabled(snapshot, menu_state, EditAction::SelectAll),
    ]
}

#[test]
fn edit_menu_validation_matrix_covers_unfocused_static_editable_read_only_and_secure() {
    // [Undo, Redo, Cut, Copy, Paste, SelectAll]
    // 1. Unfocused / non-selectable: all disabled.
    assert_eq!(
        enabled_matrix(None, EditMenuState::default()),
        [false, false, false, false, false, false]
    );

    // 2. Static selectable text: empty vs non-empty selection.
    assert_eq!(
        enabled_matrix(
            None,
            EditMenuState {
                can_copy: false,
                can_select_all: true,
            },
        ),
        [false, false, false, false, false, true]
    );
    assert_eq!(
        enabled_matrix(
            None,
            EditMenuState {
                can_copy: true,
                can_select_all: true,
            },
        ),
        [false, false, false, true, false, true]
    );

    // 3. Normal editor: empty selection, no history.
    let empty_editor = editor_snapshot(0..0, false, false, false, false);
    assert_eq!(
        enabled_matrix(Some(&empty_editor), EditMenuState::default()),
        [false, false, false, false, true, true]
    );

    // 4. Normal editor: non-empty selection + undo/redo available.
    let active_editor = editor_snapshot(1..4, false, false, true, true);
    assert_eq!(
        enabled_matrix(Some(&active_editor), EditMenuState::default()),
        [true, true, true, true, true, true]
    );

    // 5. Read-only editor: Copy & SelectAll enabled on selection; Cut, Paste, Undo, Redo disabled.
    let read_only = editor_snapshot(1..4, true, false, true, true);
    assert_eq!(
        enabled_matrix(Some(&read_only), EditMenuState::default()),
        [false, false, false, true, false, true]
    );

    // 6. Secure editor: Copy & Cut disabled even with selection; Paste, SelectAll, Undo, Redo enabled.
    let secure = editor_snapshot(1..4, false, true, true, true);
    assert_eq!(
        enabled_matrix(Some(&secure), EditMenuState::default()),
        [true, true, false, false, true, true]
    );

    // 7. Read-only + secure editor: only SelectAll enabled.
    let read_only_secure = editor_snapshot(1..4, true, true, true, true);
    assert_eq!(
        enabled_matrix(Some(&read_only_secure), EditMenuState::default()),
        [false, false, false, false, false, true]
    );
}

#[test]
fn edit_selector_mapping_recognizes_standard_edit_selectors_only() {
    assert_eq!(
        edit_action_for_selector(sel!(undo:)),
        Some(EditAction::Undo)
    );
    assert_eq!(
        edit_action_for_selector(sel!(redo:)),
        Some(EditAction::Redo)
    );
    assert_eq!(edit_action_for_selector(sel!(cut:)), Some(EditAction::Cut));
    assert_eq!(
        edit_action_for_selector(sel!(copy:)),
        Some(EditAction::Copy)
    );
    assert_eq!(
        edit_action_for_selector(sel!(paste:)),
        Some(EditAction::Paste)
    );
    assert_eq!(
        edit_action_for_selector(sel!(selectAll:)),
        Some(EditAction::SelectAll)
    );
    assert_eq!(edit_action_for_selector(sel!(hide:)), None);
    assert_eq!(edit_action_for_selector(sel!(quitFramework:)), None);
}

#[test]
fn fallback_edit_menu_spec_matches_standard_selectors_keys_and_autoenable_policy() {
    const {
        assert!(EDIT_MENU_AUTOENABLES_ITEMS);
        assert!(!CUSTOM_MENU_AUTOENABLES_ITEMS);
    }
    assert_eq!(EDIT_MENU_SPEC.len(), 8);
    assert_eq!(EDIT_MENU_SPEC[2], EditMenuEntry::Separator);
    assert_eq!(EDIT_MENU_SPEC[6], EditMenuEntry::Separator);

    let expected = [
        (0, "Undo", EditAction::Undo, sel!(undo:), "z", false),
        (1, "Redo", EditAction::Redo, sel!(redo:), "z", true),
        (3, "Cut", EditAction::Cut, sel!(cut:), "x", false),
        (4, "Copy", EditAction::Copy, sel!(copy:), "c", false),
        (5, "Paste", EditAction::Paste, sel!(paste:), "v", false),
        (
            7,
            "Select All",
            EditAction::SelectAll,
            sel!(selectAll:),
            "a",
            false,
        ),
    ];
    for (index, title, action, selector, key, shift) in expected {
        assert_eq!(
            EDIT_MENU_SPEC[index],
            EditMenuEntry::Item {
                title,
                action,
                key,
                shift,
            }
        );
        assert_eq!(selector_for_edit_action(action), Some(selector));
        assert_eq!(edit_action_for_selector(selector), Some(action));
    }
}
