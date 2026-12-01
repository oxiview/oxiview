use super::*;
use objc2::rc::Retained;
use objc2_foundation::{NSPoint, NSString};
use std::time::Duration;

fn appkit_event(
    kind: appkit::NSEventType,
    code: u16,
    characters: &str,
    layout_characters: &str,
    flags: NSEventModifierFlags,
    repeat: bool,
) -> Retained<NSEvent> {
    NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::new(0.0, 0.0),
        flags,
        12.125,
        0,
        None,
        &NSString::from_str(characters),
        &NSString::from_str(layout_characters),
        repeat,
        code,
    )
    .expect("AppKit key event")
}

#[test]
fn all_us_letters_digits_and_punctuation_have_physical_positions() {
    for (code, label) in [
        (0x00, "a"),
        (0x0b, "b"),
        (0x08, "c"),
        (0x02, "d"),
        (0x0e, "e"),
        (0x03, "f"),
        (0x05, "g"),
        (0x04, "h"),
        (0x22, "i"),
        (0x26, "j"),
        (0x28, "k"),
        (0x25, "l"),
        (0x2e, "m"),
        (0x2d, "n"),
        (0x1f, "o"),
        (0x23, "p"),
        (0x0c, "q"),
        (0x0f, "r"),
        (0x01, "s"),
        (0x11, "t"),
        (0x20, "u"),
        (0x09, "v"),
        (0x0d, "w"),
        (0x07, "x"),
        (0x10, "y"),
        (0x06, "z"),
        (0x1d, "0"),
        (0x12, "1"),
        (0x13, "2"),
        (0x14, "3"),
        (0x15, "4"),
        (0x17, "5"),
        (0x16, "6"),
        (0x1a, "7"),
        (0x1c, "8"),
        (0x19, "9"),
        (0x32, "`"),
        (0x2a, "\\"),
        (0x21, "["),
        (0x1e, "]"),
        (0x2b, ","),
        (0x18, "="),
        (0x1b, "-"),
        (0x2f, "."),
        (0x27, "'"),
        (0x29, ";"),
        (0x2c, "/"),
    ] {
        assert_eq!(
            physical_key(code).us_logical_key(),
            LogicalKey::Character(label.into())
        );
    }
    assert_eq!(physical_key(0x52), KeyCode::Numpad0);
    assert_eq!(physical_key(0x45), KeyCode::NumpadAdd);
    assert_eq!(physical_key(0x5d), KeyCode::IntlYen);
}

#[test]
fn appkit_transitions_keep_layout_modifiers_repeat_and_capture_time() {
    let down = appkit_event(
        appkit::NSEventType::KeyDown,
        0x0c,
        "\u{1}",
        "A\u{300}",
        NSEventModifierFlags::Command
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Shift,
        true,
    );
    assert_eq!(
        transition(&down, true),
        WindowEvent::Key {
            code: KeyCode::KeyQ,
            logical: LogicalKey::Character("à".into()),
            modifiers: KeyModifiers {
                shift: true,
                control: true,
                alt: true,
                meta: true,
            },
            pressed: true,
            repeat: true,
            timestamp: Duration::from_millis(12_125),
        }
    );
    let up = appkit_event(
        appkit::NSEventType::KeyUp,
        0x0c,
        "à",
        "à",
        NSEventModifierFlags::empty(),
        false,
    );
    assert_eq!(
        transition(&up, false),
        WindowEvent::Key {
            code: KeyCode::KeyQ,
            logical: LogicalKey::Character("à".into()),
            modifiers: KeyModifiers::default(),
            pressed: false,
            repeat: false,
            timestamp: Duration::from_millis(12_125),
        }
    );
}

#[test]
fn normalizes_named_controls_including_backtab_and_keypad_enter() {
    for (code, character, flags, expected) in [
        (0x30, "\t", NSEventModifierFlags::empty(), KeyCode::Tab),
        (0x30, "\u{19}", NSEventModifierFlags::Shift, KeyCode::Tab),
        (0x24, "\r", NSEventModifierFlags::empty(), KeyCode::Enter),
        (
            0x4c,
            "\u{3}",
            NSEventModifierFlags::NumericPad,
            KeyCode::Enter,
        ),
        (0x31, " ", NSEventModifierFlags::empty(), KeyCode::Space),
        (
            0x33,
            "\u{7f}",
            NSEventModifierFlags::empty(),
            KeyCode::Backspace,
        ),
        (
            0x35,
            "\u{1b}",
            NSEventModifierFlags::empty(),
            KeyCode::Escape,
        ),
        (
            0x75,
            "\u{f728}",
            NSEventModifierFlags::Function,
            KeyCode::Delete,
        ),
        (
            0x7b,
            "\u{f702}",
            NSEventModifierFlags::NumericPad,
            KeyCode::ArrowLeft,
        ),
        (
            0x7c,
            "\u{f703}",
            NSEventModifierFlags::NumericPad,
            KeyCode::ArrowRight,
        ),
        (
            0x7d,
            "\u{f701}",
            NSEventModifierFlags::NumericPad,
            KeyCode::ArrowDown,
        ),
        (
            0x7e,
            "\u{f700}",
            NSEventModifierFlags::NumericPad,
            KeyCode::ArrowUp,
        ),
        (
            0x7a,
            "\u{f704}",
            NSEventModifierFlags::Function,
            KeyCode::F1,
        ),
    ] {
        let input = appkit_event(
            appkit::NSEventType::KeyDown,
            code,
            character,
            character,
            flags,
            false,
        );
        assert_eq!(
            transition(&input, true),
            WindowEvent::Key {
                code: expected,
                logical: LogicalKey::Named(expected),
                modifiers: KeyModifiers {
                    shift: flags.contains(NSEventModifierFlags::Shift),
                    ..KeyModifiers::default()
                },
                pressed: true,
                repeat: false,
                timestamp: Duration::from_millis(12_125),
            }
        );
    }
}

#[test]
fn logical_and_physical_keys_can_be_unidentified_independently() {
    let dead_key = appkit_event(
        appkit::NSEventType::KeyDown,
        0x0e,
        "",
        "",
        NSEventModifierFlags::Option,
        false,
    );
    assert!(matches!(
        transition(&dead_key, true),
        WindowEvent::Key {
            code: KeyCode::KeyE,
            logical: LogicalKey::Unidentified,
            ..
        }
    ));
    let unknown_position = appkit_event(
        appkit::NSEventType::KeyDown,
        0xff,
        "?",
        "?",
        NSEventModifierFlags::Shift,
        false,
    );
    assert!(matches!(
        transition(&unknown_position, true),
        WindowEvent::Key {
            code: KeyCode::Unidentified,
            logical: LogicalKey::Character(character),
            ..
        } if character == "?"
    ));
    assert_eq!(logical_key("\u{f747}"), LogicalKey::Unidentified);
}
