//! Input replay independent of a real HWND, keyboard layout, IME or wall clock.

use super::{
    coordinates,
    keys::physical,
    point,
    state::{Capture, Queue},
    wheel_distance,
};
use oxiview_base::{Point, Rect};
use oxiview_platform::{
    KeyCode, TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession, TextInputSnapshot,
    WindowEvent,
};
use std::time::Duration;

const NOW: Duration = Duration::from_millis(17);

fn snapshot(text: &str) -> TextInputSnapshot {
    TextInputSnapshot {
        session: TextInputSession(4),
        revision: 6,
        acknowledged: 0,
        text: text.into(),
        selection: 0..text.len(),
        marked: None,
        caret: Rect::new(20., 20., 21., 36.),
        geometry: Vec::new(),
        read_only: false,
        secure: false,
        can_undo: false,
        can_redo: false,
    }
}

fn edit(queue: &mut Queue) -> Option<TextInputEvent> {
    match queue.take()? {
        WindowEvent::TextInput(event) => Some(event),
        _ => None,
    }
}

#[test]
fn pointer_negative_client_coordinates_and_fractional_wheels_preserve_precision() {
    let (x, y) = coordinates(0xffe2_fff1);
    assert_eq!((x, y), (-15, -30));
    assert_eq!(point(x, y, 1.5), Point::new(-10., -20.));
    assert_eq!(point(5, 10, 1.25), Point::new(4., 8.));
    assert_eq!(wheel_distance(30, 48.), 12.);
    assert_eq!(wheel_distance(-1, 48.), -0.4);
}

#[test]
fn keyboard_scan_codes_distinguish_keypad_and_extended_positions() {
    assert_eq!(physical(0x2e, false), KeyCode::KeyC);
    assert_eq!(physical(0x4b, false), KeyCode::Numpad4);
    assert_eq!(physical(0x4b, true), KeyCode::ArrowLeft);
    assert_eq!(physical(0x1c, true), KeyCode::Enter);
    assert_eq!(physical(0xff, true), KeyCode::Unidentified);
}

#[test]
fn ime_replacement_uses_acknowledged_mark_and_commits_once() {
    let mut queue = Queue::default();
    let old = snapshot("replace");
    queue.publish(Some(old.clone()));
    assert_eq!(queue.caret(), Some(old.caret));
    queue.push(Capture::Begin, NOW);
    queue.push(Capture::Mark("你🙂a".into(), 3), NOW);
    queue.push(Capture::Result("你好".into()), NOW);
    queue.push(Capture::End, NOW);
    assert_eq!(
        edit(&mut queue),
        Some(TextInputEvent {
            session: old.session,
            revision: 6,
            sequence: 1,
            timestamp: NOW,
            edit: TextInputEdit::SetMarked {
                range: 0..7,
                text: "你🙂a".into(),
                selection: 7..7,
            },
        })
    );
    assert_eq!(queue.take(), None);
    let mut next = snapshot("你🙂a");
    next.marked = Some(0..8);
    next.selection = 7..7;
    next.acknowledged = 1;
    queue.publish(Some(next));
    queue.publish(Some(old));
    queue.complete();
    assert_eq!(
        edit(&mut queue),
        Some(TextInputEvent {
            session: TextInputSession(4),
            revision: 6,
            sequence: 2,
            timestamp: NOW,
            edit: TextInputEdit::Commit {
                range: 0..8,
                text: "你好".into(),
                kind: TextCommitKind::Composition,
            },
        })
    );
    queue.complete();
    assert_eq!(queue.take(), None);
}

#[test]
fn ime_cancel_restores_the_original_target_and_drops_a_stale_result() {
    let mut queue = Queue::default();
    let mut old = snapshot("中");
    old.marked = Some(0..3);
    queue.publish(Some(old.clone()));
    queue.push(Capture::Begin, NOW);
    queue.push(Capture::End, NOW);
    assert_eq!(
        edit(&mut queue).map(|e| e.edit),
        Some(TextInputEdit::Cancel)
    );
    queue.complete();
    queue.push(Capture::Begin, NOW);
    assert_eq!(queue.take(), None);
    old.session = TextInputSession(5);
    assert!(queue.publish(Some(old)));
    queue.push(Capture::Result("旧".into()), NOW);
    queue.push(Capture::End, NOW);
    assert_eq!(queue.take(), None);
}

#[test]
fn typing_utf16_pairs_cannot_cross_sessions_or_deliver_shortcut_controls() {
    let mut queue = Queue::default();
    queue.publish(Some(snapshot("")));
    queue.push(Capture::Unit(0xd83d), NOW);
    assert_eq!(queue.take(), None);
    let mut next = snapshot("");
    next.session = TextInputSession(5);
    queue.publish(Some(next));
    for unit in [0xde42, 3, 13, 8, 9, 0xd83d, 0xde42] {
        queue.push(Capture::Unit(unit), NOW);
    }
    assert_eq!(
        edit(&mut queue).map(|e| e.edit),
        Some(TextInputEdit::Commit {
            range: 0..0,
            text: "🙂".into(),
            kind: TextCommitKind::Typing,
        })
    );
    queue.push(Capture::Unit(0xd83d), NOW);
    queue.blur(NOW);
    queue.push(Capture::Unit(0xde42), NOW);
    queue.complete();
    assert_eq!(queue.take(), None);
}

#[test]
fn typing_after_click_waits_for_focus_even_on_an_empty_flush() {
    let mut queue = Queue::default();
    let click = WindowEvent::PointerButton {
        button: oxiview_platform::PointerButton::Primary,
        position: Point::default(),
        pressed: true,
        timestamp: NOW,
    };
    queue.push(Capture::Event(click.clone()), NOW);
    queue.push(Capture::Character('a'), NOW);
    assert_eq!(queue.take(), Some(click));
    assert_eq!(queue.take(), None);
    queue.publish(Some(snapshot("")));
    queue.complete();
    assert_eq!(
        edit(&mut queue).map(|e| e.session),
        Some(TextInputSession(4))
    );
    queue.complete();
    let mut readonly = snapshot("");
    readonly.read_only = true;
    queue.publish(Some(readonly));
    queue.push(Capture::Character('b'), NOW);
    assert_eq!(queue.take(), None);
}

#[test]
fn ime_queued_before_focus_switch_cannot_commit_to_the_new_field() {
    let mut queue = Queue::default();
    queue.publish(Some(snapshot("first")));
    queue.push(
        Capture::Event(WindowEvent::PointerLeft { timestamp: NOW }),
        NOW,
    );
    queue.push(Capture::Begin, NOW);
    queue.push(Capture::Result("中文".into()), NOW);
    queue.push(Capture::End, NOW);
    assert!(matches!(
        queue.take(),
        Some(WindowEvent::PointerLeft { .. })
    ));
    let mut next = snapshot("second");
    next.session = TextInputSession(8);
    queue.publish(Some(next));
    queue.complete();
    assert_eq!(queue.take(), None);
}

#[test]
fn ime_invalid_caret_and_revision_change_stay_on_valid_boundaries() {
    let mut queue = Queue::default();
    queue.publish(Some(snapshot("")));
    queue.push(Capture::Mark("x🙂".into(), 2), NOW);
    assert!(matches!(
        edit(&mut queue).map(|e| e.edit),
        Some(TextInputEdit::SetMarked { selection, .. }) if selection == (1..1)
    ));
    let mut changed = snapshot("override");
    changed.revision += 1;
    assert!(queue.publish(Some(changed)));
    queue.push(Capture::Result("stale".into()), NOW);
    queue.push(Capture::End, NOW);
    queue.push(Capture::Character('x'), NOW);
    queue.complete();
    assert!(matches!(
        edit(&mut queue),
        Some(TextInputEvent { sequence: 2, revision: 7, edit: TextInputEdit::Commit { text, range, .. }, .. })
        if text == "x" && range == (0..8)
    ));
}

#[test]
fn typing_and_confirmed_composition_precede_deactivation_and_close() {
    let mut queue = Queue::default();
    queue.publish(Some(snapshot("")));
    let key = WindowEvent::Key {
        code: KeyCode::KeyA,
        logical: KeyCode::KeyA.us_logical_key(),
        modifiers: Default::default(),
        pressed: true,
        repeat: false,
        timestamp: NOW,
    };
    let inactive = WindowEvent::ActivationChanged {
        active: false,
        timestamp: NOW,
    };
    queue.push(Capture::Event(key.clone()), NOW);
    queue.push(Capture::Unit(u16::from(b'a')), NOW);
    queue.push(Capture::Begin, NOW);
    queue.push(Capture::Result("好".into()), NOW);
    queue.push(Capture::Event(inactive.clone()), NOW);
    queue.blur(NOW);
    queue.push(Capture::Event(WindowEvent::CloseRequested), NOW);
    assert_eq!(queue.take(), Some(key));
    assert_eq!(queue.take(), None);
    queue.complete();
    assert!(
        matches!(edit(&mut queue).map(|e|e.edit), Some(TextInputEdit::Commit{text, ..}) if text=="a")
    );
    assert_eq!(queue.take(), None);
    let mut next = snapshot("a");
    next.selection = 1..1;
    next.acknowledged = 1;
    queue.publish(Some(next));
    queue.complete();
    assert!(
        matches!(edit(&mut queue).map(|e|e.edit), Some(TextInputEdit::Commit{text, range, ..}) if text=="好" && range == (1..1))
    );
    assert_eq!(queue.take(), Some(inactive));
    queue.complete();
    queue.publish(None);
    queue.complete();
    assert_eq!(queue.take(), Some(WindowEvent::CloseRequested));
    assert_eq!(queue.take(), None);
}
