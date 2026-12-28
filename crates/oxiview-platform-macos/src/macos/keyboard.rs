//! Translates AppKit keyboard events on the main thread. Physical identities use
//! hardware positions while logical identities use the active keyboard layout.

use objc2_app_kit as appkit;
use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, WindowEvent};

use super::seconds;

pub(super) fn transition(event: &NSEvent, pressed: bool) -> WindowEvent {
    let flags = event.modifierFlags();
    let logical =
        event
            .charactersIgnoringModifiers()
            .map_or(LogicalKey::Unidentified, |characters| {
                logical_key(
                    &characters
                        .precomposedStringWithCanonicalMapping()
                        .to_string(),
                )
            });
    WindowEvent::Key {
        code: physical_key(event.keyCode()),
        logical,
        modifiers: KeyModifiers {
            shift: flags.contains(NSEventModifierFlags::Shift),
            control: flags.contains(NSEventModifierFlags::Control),
            alt: flags.contains(NSEventModifierFlags::Option),
            meta: flags.contains(NSEventModifierFlags::Command),
        },
        pressed,
        repeat: pressed && event.isARepeat(),
        timestamp: seconds(event.timestamp()),
    }
}

pub(super) fn shift_transition(event: &NSEvent) -> Option<WindowEvent> {
    if !matches!(event.keyCode(), 0x38 | 0x3C) {
        return None;
    }
    let flags = event.modifierFlags();
    let pressed = flags.contains(NSEventModifierFlags::Shift);
    Some(WindowEvent::Key {
        code: KeyCode::Shift,
        logical: LogicalKey::Named(KeyCode::Shift),
        modifiers: KeyModifiers {
            shift: pressed,
            control: flags.contains(NSEventModifierFlags::Control),
            alt: flags.contains(NSEventModifierFlags::Option),
            meta: flags.contains(NSEventModifierFlags::Command),
        },
        pressed,
        repeat: false,
        timestamp: seconds(event.timestamp()),
    })
}

fn physical_key(code: u16) -> KeyCode {
    // HIToolbox/Events.h defines these virtual positions independently of the
    // active input source. Keep the existing Return and keypad Enter identity.
    match code {
        0x00 => KeyCode::KeyA,
        0x01 => KeyCode::KeyS,
        0x02 => KeyCode::KeyD,
        0x03 => KeyCode::KeyF,
        0x04 => KeyCode::KeyH,
        0x05 => KeyCode::KeyG,
        0x06 => KeyCode::KeyZ,
        0x07 => KeyCode::KeyX,
        0x08 => KeyCode::KeyC,
        0x09 => KeyCode::KeyV,
        0x0a => KeyCode::IntlBackslash,
        0x0b => KeyCode::KeyB,
        0x0c => KeyCode::KeyQ,
        0x0d => KeyCode::KeyW,
        0x0e => KeyCode::KeyE,
        0x0f => KeyCode::KeyR,
        0x10 => KeyCode::KeyY,
        0x11 => KeyCode::KeyT,
        0x12 => KeyCode::Digit1,
        0x13 => KeyCode::Digit2,
        0x14 => KeyCode::Digit3,
        0x15 => KeyCode::Digit4,
        0x16 => KeyCode::Digit6,
        0x17 => KeyCode::Digit5,
        0x18 => KeyCode::Equal,
        0x19 => KeyCode::Digit9,
        0x1a => KeyCode::Digit7,
        0x1b => KeyCode::Minus,
        0x1c => KeyCode::Digit8,
        0x1d => KeyCode::Digit0,
        0x1e => KeyCode::BracketRight,
        0x1f => KeyCode::KeyO,
        0x20 => KeyCode::KeyU,
        0x21 => KeyCode::BracketLeft,
        0x22 => KeyCode::KeyI,
        0x23 => KeyCode::KeyP,
        0x24 | 0x4c => KeyCode::Enter,
        0x25 => KeyCode::KeyL,
        0x26 => KeyCode::KeyJ,
        0x27 => KeyCode::Quote,
        0x28 => KeyCode::KeyK,
        0x29 => KeyCode::Semicolon,
        0x2a => KeyCode::Backslash,
        0x2b => KeyCode::Comma,
        0x2c => KeyCode::Slash,
        0x2d => KeyCode::KeyN,
        0x2e => KeyCode::KeyM,
        0x2f => KeyCode::Period,
        0x30 => KeyCode::Tab,
        0x31 => KeyCode::Space,
        0x32 => KeyCode::Backquote,
        0x33 => KeyCode::Backspace,
        0x35 => KeyCode::Escape,
        0x40 => KeyCode::F17,
        0x41 => KeyCode::NumpadDecimal,
        0x43 => KeyCode::NumpadMultiply,
        0x45 => KeyCode::NumpadAdd,
        0x47 => KeyCode::Clear,
        0x4b => KeyCode::NumpadDivide,
        0x4e => KeyCode::NumpadSubtract,
        0x4f => KeyCode::F18,
        0x50 => KeyCode::F19,
        0x51 => KeyCode::NumpadEqual,
        0x52 => KeyCode::Numpad0,
        0x53 => KeyCode::Numpad1,
        0x54 => KeyCode::Numpad2,
        0x55 => KeyCode::Numpad3,
        0x56 => KeyCode::Numpad4,
        0x57 => KeyCode::Numpad5,
        0x58 => KeyCode::Numpad6,
        0x59 => KeyCode::Numpad7,
        0x5a => KeyCode::F20,
        0x5b => KeyCode::Numpad8,
        0x5c => KeyCode::Numpad9,
        0x5d => KeyCode::IntlYen,
        0x5e => KeyCode::IntlRo,
        0x5f => KeyCode::NumpadComma,
        _ => function_or_navigation_key(code),
    }
}

fn function_or_navigation_key(code: u16) -> KeyCode {
    match code {
        0x60 => KeyCode::F5,
        0x61 => KeyCode::F6,
        0x62 => KeyCode::F7,
        0x63 => KeyCode::F3,
        0x64 => KeyCode::F8,
        0x65 => KeyCode::F9,
        0x67 => KeyCode::F11,
        0x69 => KeyCode::F13,
        0x6a => KeyCode::F16,
        0x6b => KeyCode::F14,
        0x6d => KeyCode::F10,
        0x6f => KeyCode::F12,
        0x71 => KeyCode::F15,
        0x72 => KeyCode::Help,
        0x73 => KeyCode::Home,
        0x74 => KeyCode::PageUp,
        0x75 => KeyCode::Delete,
        0x76 => KeyCode::F4,
        0x77 => KeyCode::End,
        0x78 => KeyCode::F2,
        0x79 => KeyCode::PageDown,
        0x7a => KeyCode::F1,
        0x7b => KeyCode::ArrowLeft,
        0x7c => KeyCode::ArrowRight,
        0x7d => KeyCode::ArrowDown,
        0x7e => KeyCode::ArrowUp,
        _ => KeyCode::Unidentified,
    }
}

fn logical_key(characters: &str) -> LogicalKey {
    let mut chars = characters.chars();
    let Some(first) = chars.next() else {
        return LogicalKey::Unidentified;
    };
    if chars.as_str().is_empty()
        && let Some(code) = named_key(first)
    {
        return LogicalKey::Named(code);
    }
    // AppKit reserves this private-use range for function key symbols.
    if characters
        .chars()
        .any(|ch| ch.is_control() || ('\u{f700}'..='\u{f8ff}').contains(&ch))
    {
        return LogicalKey::Unidentified;
    }
    LogicalKey::Character(characters.to_lowercase())
}

fn named_key(character: char) -> Option<KeyCode> {
    Some(match u32::from(character) {
        // Cocoa text-system characters include a separate backtab and keypad
        // Enter. Both take the same named identity as their unmodified control.
        0x09 | 0x19 => KeyCode::Tab,
        0x03 | 0x0a | 0x0d => KeyCode::Enter,
        0x08 | 0x7f => KeyCode::Backspace,
        0x1b => KeyCode::Escape,
        0x20 => KeyCode::Space,
        appkit::NSUpArrowFunctionKey => KeyCode::ArrowUp,
        appkit::NSDownArrowFunctionKey => KeyCode::ArrowDown,
        appkit::NSLeftArrowFunctionKey => KeyCode::ArrowLeft,
        appkit::NSRightArrowFunctionKey => KeyCode::ArrowRight,
        appkit::NSF1FunctionKey => KeyCode::F1,
        appkit::NSF2FunctionKey => KeyCode::F2,
        appkit::NSF3FunctionKey => KeyCode::F3,
        appkit::NSF4FunctionKey => KeyCode::F4,
        appkit::NSF5FunctionKey => KeyCode::F5,
        appkit::NSF6FunctionKey => KeyCode::F6,
        appkit::NSF7FunctionKey => KeyCode::F7,
        appkit::NSF8FunctionKey => KeyCode::F8,
        appkit::NSF9FunctionKey => KeyCode::F9,
        appkit::NSF10FunctionKey => KeyCode::F10,
        appkit::NSF11FunctionKey => KeyCode::F11,
        appkit::NSF12FunctionKey => KeyCode::F12,
        appkit::NSF13FunctionKey => KeyCode::F13,
        appkit::NSF14FunctionKey => KeyCode::F14,
        appkit::NSF15FunctionKey => KeyCode::F15,
        appkit::NSF16FunctionKey => KeyCode::F16,
        appkit::NSF17FunctionKey => KeyCode::F17,
        appkit::NSF18FunctionKey => KeyCode::F18,
        appkit::NSF19FunctionKey => KeyCode::F19,
        appkit::NSF20FunctionKey => KeyCode::F20,
        appkit::NSInsertFunctionKey => KeyCode::Insert,
        appkit::NSDeleteFunctionKey => KeyCode::Delete,
        appkit::NSHomeFunctionKey => KeyCode::Home,
        appkit::NSEndFunctionKey => KeyCode::End,
        appkit::NSPageUpFunctionKey => KeyCode::PageUp,
        appkit::NSPageDownFunctionKey => KeyCode::PageDown,
        appkit::NSClearLineFunctionKey | appkit::NSClearDisplayFunctionKey => KeyCode::Clear,
        appkit::NSHelpFunctionKey => KeyCode::Help,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;
