//! Separates set-1 scan positions from active-layout shortcut identities.
//! The E0 prefix distinguishes the navigation cluster from keypad positions.

use oxiview_platform::KeyCode;
#[cfg(target_os = "windows")]
use oxiview_platform::{KeyModifiers, LogicalKey, WindowEvent};
#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub(super) fn physical(scan: u8, extended: bool) -> KeyCode {
    use KeyCode::*;
    if extended {
        return match scan {
            0x1c => Enter,
            0x35 => NumpadDivide,
            0x47 => Home,
            0x48 => ArrowUp,
            0x49 => PageUp,
            0x4b => ArrowLeft,
            0x4d => ArrowRight,
            0x4f => End,
            0x50 => ArrowDown,
            0x51 => PageDown,
            0x52 => Insert,
            0x53 => Delete,
            _ => Unidentified,
        };
    }
    match scan {
        0x01 => Escape,
        0x2a | 0x36 => Shift,
        0x02 => Digit1,
        0x03 => Digit2,
        0x04 => Digit3,
        0x05 => Digit4,
        0x06 => Digit5,
        0x07 => Digit6,
        0x08 => Digit7,
        0x09 => Digit8,
        0x0a => Digit9,
        0x0b => Digit0,
        0x0c => Minus,
        0x0d => Equal,
        0x0e => Backspace,
        0x0f => Tab,
        0x10 => KeyQ,
        0x11 => KeyW,
        0x12 => KeyE,
        0x13 => KeyR,
        0x14 => KeyT,
        0x15 => KeyY,
        0x16 => KeyU,
        0x17 => KeyI,
        0x18 => KeyO,
        0x19 => KeyP,
        0x1a => BracketLeft,
        0x1b => BracketRight,
        0x1c => Enter,
        0x1e => KeyA,
        0x1f => KeyS,
        0x20 => KeyD,
        0x21 => KeyF,
        0x22 => KeyG,
        0x23 => KeyH,
        0x24 => KeyJ,
        0x25 => KeyK,
        0x26 => KeyL,
        0x27 => Semicolon,
        0x28 => Quote,
        0x29 => Backquote,
        0x2b => Backslash,
        0x2c => KeyZ,
        0x2d => KeyX,
        0x2e => KeyC,
        0x2f => KeyV,
        0x30 => KeyB,
        0x31 => KeyN,
        0x32 => KeyM,
        0x33 => Comma,
        0x34 => Period,
        0x35 => Slash,
        0x37 => NumpadMultiply,
        0x39 => Space,
        _ => keypad_and_function(scan),
    }
}

fn keypad_and_function(scan: u8) -> KeyCode {
    use KeyCode::*;
    match scan {
        0x3b => F1,
        0x3c => F2,
        0x3d => F3,
        0x3e => F4,
        0x3f => F5,
        0x40 => F6,
        0x41 => F7,
        0x42 => F8,
        0x43 => F9,
        0x44 => F10,
        0x47 => Numpad7,
        0x48 => Numpad8,
        0x49 => Numpad9,
        0x4a => NumpadSubtract,
        0x4b => Numpad4,
        0x4c => Numpad5,
        0x4d => Numpad6,
        0x4e => NumpadAdd,
        0x4f => Numpad1,
        0x50 => Numpad2,
        0x51 => Numpad3,
        0x52 => Numpad0,
        0x53 => NumpadDecimal,
        0x56 => IntlBackslash,
        0x57 => F11,
        0x58 => F12,
        0x64 => F13,
        0x65 => F14,
        0x66 => F15,
        0x67 => F16,
        0x68 => F17,
        0x69 => F18,
        0x6a => F19,
        0x6b => F20,
        0x73 => IntlRo,
        0x7d => IntlYen,
        0x7e => NumpadComma,
        _ => Unidentified,
    }
}

#[cfg(target_os = "windows")]
pub(super) fn transition(
    vk: u16,
    bits: isize,
    pressed: bool,
    timestamp: std::time::Duration,
) -> Option<WindowEvent> {
    if vk == VK_PROCESSKEY || vk == VK_PACKET {
        return None;
    }
    let scan = (bits >> 16) as u8;
    let code = physical(scan, bits & (1 << 24) != 0);
    let held = |key: u16| {
        // SAFETY: The HWND thread queries scalar virtual-key state from its own queue.
        unsafe { GetKeyState(i32::from(key)) < 0 }
    };
    Some(WindowEvent::Key {
        code,
        logical: logical(vk, scan, code),
        modifiers: KeyModifiers {
            shift: held(VK_SHIFT),
            control: held(VK_CONTROL),
            alt: held(VK_MENU),
            meta: held(VK_LWIN) || held(VK_RWIN),
        },
        pressed,
        repeat: pressed && bits & (1 << 30) != 0,
        timestamp,
    })
}

#[cfg(target_os = "windows")]
fn logical(vk: u16, scan: u8, code: KeyCode) -> LogicalKey {
    use KeyCode::*;
    LogicalKey::Named(match vk {
        VK_ESCAPE => Escape,
        VK_RETURN => Enter,
        VK_TAB => Tab,
        VK_BACK => Backspace,
        VK_DELETE => Delete,
        VK_INSERT => Insert,
        VK_HOME => Home,
        VK_END => End,
        VK_PRIOR => PageUp,
        VK_NEXT => PageDown,
        VK_SPACE => Space,
        VK_HELP => Help,
        VK_CLEAR => Clear,
        VK_LEFT => ArrowLeft,
        VK_RIGHT => ArrowRight,
        VK_UP => ArrowUp,
        VK_DOWN => ArrowDown,
        VK_F1..=VK_F20 => code,
        VK_NUMPAD0..=VK_DIVIDE => return code.us_logical_key(),
        _ => return characters(vk, scan),
    })
}

#[cfg(target_os = "windows")]
fn characters(vk: u16, scan: u8) -> LogicalKey {
    let mut units = [0; 16];
    // SAFETY: ToUnicode reads 256 key-state bytes and writes at most the stated
    // number of UTF-16 units. An unmodified key state gives the shortcut base.
    // Flag 4 preserves pending dead keys for TranslateMessage (Windows 10 1607+).
    let count = unsafe {
        ToUnicode(
            u32::from(vk),
            u32::from(scan),
            [0; 256].as_ptr(),
            units.as_mut_ptr(),
            units.len() as i32,
            4,
        )
    };
    let Some(text) = units
        .get(..count.unsigned_abs() as usize)
        .and_then(|units| String::from_utf16(units).ok())
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
    else {
        return LogicalKey::Unidentified;
    };
    LogicalKey::Character(text.to_lowercase())
}
