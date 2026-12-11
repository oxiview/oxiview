//! Regression tests for Editor::max_chars truncation, undo history safety,
//! partial-mark commit carets, and SingleLine + max_chars input rebasing.

use oxiview_text::{Affinity, Caret, EditMode, Editor, NativeEdit, Selection};
use std::time::Duration;

#[test]
fn set_max_chars_truncating_existing_source_clears_history_without_panicking() {
    let mut editor = Editor::new("hello", EditMode::MultiLine);
    editor
        .replace(5..5, " world", Duration::from_millis(10))
        .unwrap();
    assert_eq!(editor.source(), "hello world");
    assert!(editor.can_undo());

    assert!(editor.set_max_chars(Some(5)).unwrap());
    assert_eq!(editor.source(), "hello");
    assert!(!editor.can_undo());
    assert!(!editor.can_redo());
    assert!(!editor.undo().unwrap());
    assert!(!editor.redo().unwrap());
}

#[test]
fn native_partial_mark_commit_keeps_caret_at_committed_subrange_end() {
    let mut editor = Editor::new("base", EditMode::MultiLine);
    editor.begin_session(1).unwrap();
    let rev = editor.input_revision();
    editor
        .apply_native(
            1,
            rev,
            1,
            NativeEdit::Mark {
                text: "abcdef".into(),
                replacement: Some(0..0),
                selection: 2..2,
            },
            Duration::from_millis(10),
        )
        .unwrap();
    // Commit only the leading subrange `0..2` inside the marked span `0..6`.
    editor
        .apply_native(
            1,
            rev,
            2,
            NativeEdit::Commit {
                text: "Z".into(),
                replacement: Some(0..2),
            },
            Duration::from_millis(20),
        )
        .unwrap();
    assert_eq!(editor.source(), "Zcdefbase");
    assert_eq!(editor.selection().active.offset, 1);
}

#[test]
fn single_line_at_max_chars_with_line_break_rebases_input_revision() {
    let mut editor = Editor::new("abcd", EditMode::SingleLine);
    editor.set_max_chars(Some(4)).unwrap();
    editor
        .set_selection(Selection::at(Caret::with_affinity(4, Affinity::Upstream)))
        .unwrap();
    editor.begin_session(7).unwrap();
    let before = editor.input_revision();

    let changed = editor
        .apply_native(
            7,
            before,
            1,
            NativeEdit::Typing {
                text: "x\ny".into(),
                replacement: Some(4..4),
            },
            Duration::from_millis(10),
        )
        .unwrap();
    assert!(!changed);
    assert_eq!(editor.source(), "abcd");
    assert_eq!(editor.input_revision(), before + 1);
}
