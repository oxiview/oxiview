use super::*;
use oxiview_platform::{TextInputGeometry, TextInputSession};

fn snapshot() -> TextInputSnapshot {
    TextInputSnapshot {
        session: TextInputSession(17),
        revision: 3,
        acknowledged: 0,
        text: "a😀旧\nline".into(),
        selection: 5..8,
        marked: None,
        caret: Rect::new(20.0, 12.0, 21.0, 30.0),
        geometry: vec![
            TextInputGeometry {
                range: 0..5,
                rect: Rect::new(2.0, 12.0, 14.0, 30.0),
            },
            TextInputGeometry {
                range: 5..8,
                rect: Rect::new(14.0, 12.0, 20.0, 30.0),
            },
            TextInputGeometry {
                range: 9..13,
                rect: Rect::new(2.0, 30.0, 28.0, 48.0),
            },
        ],
        read_only: false,
        secure: false,
        can_undo: false,
        can_redo: false,
    }
}

#[test]
fn utf16_ranges_reject_surrogate_splits_and_overflow() {
    let text = "a😀旧\0é";
    assert_eq!(native_range(text, 5..8), Some(NSRange::new(3, 1)));
    assert_eq!(byte_range(text, NSRange::new(1, 2), false), Some(1..5));
    assert_eq!(byte_range(text, NSRange::new(3, 50), true), Some(5..11));
    assert_eq!(byte_range(text, NSRange::new(6, 0), false), Some(11..11));
    for invalid in [
        MISSING,
        NSRange::new(2, 0),
        NSRange::new(1, 1),
        NSRange::new(2, 50),
        NSRange::new(20, 0),
        NSRange::new(3, usize::MAX),
    ] {
        assert_eq!(byte_range(text, invalid, false), None);
        assert_eq!(byte_range(text, invalid, true), None);
    }
    assert_eq!(native_range(text, 2..5), None);
}

#[test]
fn ascii_and_unicode_ranges_round_trip_at_every_scalar_boundary() {
    for text in ["", "abc", "👩🏽‍💻", "\u{301}aع\0\r\n𝓓漢字"] {
        let boundaries: Vec<_> = text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([text.len()])
            .collect();
        for (index, &start) in boundaries.iter().enumerate() {
            for &end in boundaries.iter().skip(index) {
                let native = native_range(text, start..end).expect("valid byte range");
                assert_eq!(byte_range(text, native, false), Some(start..end));
            }
        }
    }
}

#[test]
fn partial_mark_updates_remain_visible_and_cancel_restores_selection() {
    let baseline = snapshot();
    let mut state = TextState::new(baseline.clone());
    let marked = state
        .mark("nih".into(), NSRange::new(3, 0), MISSING, Duration::ZERO)
        .expect("started composition");
    assert_eq!(
        (marked.session, marked.revision, marked.sequence),
        (baseline.session, 3, 1)
    );
    assert_eq!(state.snapshot().text, "a😀nih\nline");
    assert_eq!(state.snapshot().marked, Some(5..8));

    let updated = state
        .mark(
            "ihao".into(),
            NSRange::new(4, 0),
            NSRange::new(1, 2),
            Duration::ZERO,
        )
        .expect("updated range relative to the mark");
    assert_eq!(
        updated.edit,
        TextInputEdit::SetMarked {
            range: 6..8,
            text: "ihao".into(),
            selection: 4..4
        }
    );
    assert_eq!(state.snapshot().text, "a😀nihao\nline");
    assert_eq!(state.snapshot().marked, Some(5..10));

    let mut accepted = baseline.clone();
    accepted.acknowledged = 1;
    accepted.text = "a😀nih\nline".into();
    accepted.marked = Some(5..8);
    accepted.selection = 8..8;
    state.set_snapshot(accepted);
    assert_eq!(state.snapshot().text, "a😀nihao\nline");
    assert!(
        state
            .commit("bad".into(), NSRange::new(2, 1), Duration::ZERO)
            .is_none()
    );
    assert!(
        state
            .commit("outside".into(), NSRange::new(0, 1), Duration::ZERO)
            .is_none()
    );
    assert_eq!(state.snapshot().text, "a😀nihao\nline");

    let cancel = state
        .mark(String::new(), NSRange::new(0, 0), MISSING, Duration::ZERO)
        .expect("clearing composition cancels");
    assert_eq!(cancel.sequence, 3);
    assert_eq!(cancel.edit, TextInputEdit::Cancel);
    assert_eq!(state.snapshot().text, baseline.text);
    assert_eq!(state.snapshot().selection, baseline.selection);
    assert_eq!(state.snapshot().marked, None);
}

#[test]
fn unmark_commits_and_new_revision_supersedes_projection() {
    let original = snapshot();
    let mut state = TextState::new(original.clone());
    state
        .mark("候補".into(), NSRange::new(2, 0), MISSING, Duration::ZERO)
        .expect("mark");
    let event = state.unmark(Duration::ZERO).expect("unmark commits");
    assert_eq!(
        event.edit,
        TextInputEdit::Commit {
            range: 5..11,
            text: "候補".into(),
            kind: TextCommitKind::Composition
        }
    );
    assert_eq!(state.snapshot().text, "a😀候補\nline");
    assert_eq!(state.snapshot().selection, 11..11);
    assert_eq!(state.snapshot().marked, None);

    state
        .mark("ni".into(), NSRange::new(2, 0), MISSING, Duration::ZERO)
        .expect("a new mark");
    let mut host = original.clone();
    host.revision = 4;
    host.selection = 0..0;
    let change = state.set_snapshot(host);
    assert!(change.discard_mark && change.invalidate_coordinates);

    state.set_snapshot(original);
    assert_eq!(state.snapshot().revision, 4);
    assert_eq!(state.snapshot().selection, 0..0);
    let current = state
        .commit("q".into(), MISSING, Duration::ZERO)
        .expect("type after rebase");
    assert_eq!((current.sequence, current.revision), (4, 4));
    assert_eq!(state.snapshot().text, "qa😀旧\nline");
}

#[test]
fn a_range_spanning_lines_returns_the_first_visual_fragment() {
    let snapshot = snapshot();
    assert_eq!(
        first_rect(&snapshot, 1..13),
        (1..8, Rect::new(2.0, 12.0, 20.0, 30.0))
    );
    assert_eq!(index_at_point(&snapshot, Point::new(15.0, 17.0)), Some(5));
    assert_eq!(index_at_point(&snapshot, Point::new(3.0, 31.0)), Some(9));
    assert_eq!(index_at_point(&snapshot, Point::new(3.0, 80.0)), None);
}

#[test]
fn read_only_text_state_rejects_speculative_mutations() {
    let mut base = snapshot();
    base.read_only = true;
    let mut state = TextState::new(base.clone());
    assert!(state.commit("x".into(), MISSING, Duration::ZERO).is_none());
    assert!(
        state
            .mark("ni".into(), NSRange::new(2, 0), MISSING, Duration::ZERO)
            .is_none()
    );
    assert_eq!(state.snapshot().text, base.text);
    assert_eq!(state.snapshot().selection, base.selection);
}

#[test]
fn secure_text_state_masks_speculative_commits_and_marks() {
    let mut base = snapshot();
    base.text = "•••".into();
    base.selection = 9..9;
    base.geometry.clear();
    base.secure = true;
    let mut state = TextState::new(base);
    let event = state
        .commit("ab".into(), MISSING, Duration::ZERO)
        .expect("commit emits real text to window thread");
    assert_eq!(
        event.edit,
        TextInputEdit::Commit {
            range: 9..9,
            text: "ab".into(),
            kind: TextCommitKind::Typing,
        }
    );
    assert_eq!(state.snapshot().text, "•••••");
    assert!(!state.snapshot().text.contains("ab"));
    assert_eq!(state.snapshot().selection, 15..15);
}

#[test]
fn secure_text_state_unmark_cancels_instead_of_committing_bullets() {
    let mut base = snapshot();
    base.text = "••".into();
    base.selection = 6..6;
    base.geometry.clear();
    base.secure = true;
    let mut state = TextState::new(base);
    state
        .mark("ni".into(), NSRange::new(2, 0), MISSING, Duration::ZERO)
        .expect("mark emits real text");
    assert_eq!(state.snapshot().text, "••••");
    assert_eq!(state.snapshot().marked, Some(6..12));

    let event = state
        .unmark(Duration::ZERO)
        .expect("unmark cancels instead of committing bullets");
    assert_eq!(event.edit, TextInputEdit::Cancel);
    assert_eq!(state.snapshot().text, "••");
    assert_eq!(state.snapshot().marked, None);
}
