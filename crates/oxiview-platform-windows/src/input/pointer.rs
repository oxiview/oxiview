//! Client mouse capture and cursor routing on the window owner thread.

use super::{coordinates, point, wheel_distance};
use oxiview_base::PointerCursor;
use oxiview_platform::{PointerButton, WindowEvent};
use std::{cell::Cell, ptr, time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::ScreenToClient,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Default)]
pub(super) struct Pointer {
    buttons: Cell<u8>,
    tracking: Cell<bool>,
    cursor: Cell<PointerCursor>,
}

impl Pointer {
    pub(super) fn set_cursor(&self, hwnd: HWND, cursor: PointerCursor) {
        self.cursor.set(cursor);
        let mut p = POINT::default();
        let mut area = RECT::default();
        // SAFETY: hwnd belongs to this thread. Both output records are valid
        // and the native query functions do not retain pointers to them.
        let inside = unsafe {
            GetCursorPos(&mut p) != 0
                && WindowFromPoint(p) == hwnd
                && ScreenToClient(hwnd, &mut p) != 0
                && GetClientRect(hwnd, &mut area) != 0
                && (area.left..area.right).contains(&p.x)
                && (area.top..area.bottom).contains(&p.y)
        };
        if inside {
            apply(cursor);
        }
    }

    pub(super) fn event(
        &self,
        hwnd: HWND,
        msg: u32,
        (w, l): (usize, isize),
        scale: f64,
        timestamp: Duration,
    ) -> Option<WindowEvent> {
        let (x, y) = coordinates(l);
        let position = point(x, y, scale);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking.get() {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: This is a complete request record and the current HWND.
                    self.tracking
                        .set(unsafe { TrackMouseEvent(&mut track) } != 0);
                }
                Some(WindowEvent::PointerMoved {
                    position,
                    timestamp,
                })
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.cursor.set(PointerCursor::Default);
                Some(WindowEvent::PointerLeft { timestamp })
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x, y };
                // SAFETY: Wheel coordinates are signed screen pixels. The OS
                // writes the mapped client coordinates to this local point.
                if unsafe { ScreenToClient(hwnd, &mut p) } == 0 {
                    return None;
                }
                let vertical = msg == WM_MOUSEWHEEL;
                let delta = wheel_distance((w >> 16) as i16, scroll_step(hwnd, scale, vertical));
                Some(WindowEvent::Wheel {
                    position: point(p.x, p.y, scale),
                    delta_x: if vertical { 0.0 } else { delta },
                    delta_y: if vertical { -delta } else { 0.0 },
                    timestamp,
                })
            }
            WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS => {
                let interrupted = self.buttons.replace(0) != 0;
                if interrupted && msg != WM_CAPTURECHANGED {
                    release(hwnd);
                }
                interrupted.then_some(WindowEvent::PointerInterrupted { timestamp })
            }
            _ => {
                let (button, mask, pressed) = button(msg)?;
                if pressed {
                    if self.buttons.replace(self.buttons.get() | mask) == 0 {
                        // SAFETY: Only the current thread captures to its own window.
                        unsafe { SetCapture(hwnd) };
                    }
                } else {
                    self.buttons.set(self.buttons.get() & !mask);
                    if self.buttons.get() == 0 {
                        release(hwnd);
                    }
                }
                Some(WindowEvent::PointerButton {
                    button,
                    pressed,
                    position,
                    timestamp,
                })
            }
        }
    }

    pub(super) fn apply_cursor(&self) {
        apply(self.cursor.get());
    }
}

fn release(hwnd: HWND) {
    // SAFETY: Clear only this window's capture. The button state is already
    // reset, so a reentrant WM_CAPTURECHANGED cannot interrupt a normal release.
    unsafe {
        if GetCapture() == hwnd {
            ReleaseCapture();
        }
    }
}

fn button(msg: u32) -> Option<(PointerButton, u8, bool)> {
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => Some((PointerButton::Primary, 1, true)),
        WM_LBUTTONUP => Some((PointerButton::Primary, 1, false)),
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => Some((PointerButton::Secondary, 2, true)),
        WM_RBUTTONUP => Some((PointerButton::Secondary, 2, false)),
        WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => Some((PointerButton::Middle, 4, true)),
        WM_MBUTTONUP => Some((PointerButton::Middle, 4, false)),
        _ => None,
    }
}

fn scroll_step(hwnd: HWND, scale: f64, vertical: bool) -> f64 {
    let (query, logical) = if vertical {
        (SPI_GETWHEELSCROLLLINES, 16.0)
    } else {
        (SPI_GETWHEELSCROLLCHARS, 8.0)
    };
    let mut count = 3_u32;
    // SAFETY: Both read-only wheel queries write a UINT to the provided storage.
    unsafe { SystemParametersInfoW(query, 0, (&raw mut count).cast(), 0) };
    if count != u32::MAX {
        return f64::from(count) * logical;
    }
    let mut area = RECT::default();
    // SAFETY: The window owner provides a writable RECT for the live HWND.
    unsafe { GetClientRect(hwnd, &mut area) };
    f64::from(if vertical { area.bottom } else { area.right }) / scale
}

fn apply(cursor: PointerCursor) {
    let name = match cursor {
        PointerCursor::Text => IDC_IBEAM,
        PointerCursor::Hand | PointerCursor::Grab => IDC_HAND,
        PointerCursor::Grabbing => IDC_SIZEALL,
        PointerCursor::ColResize => IDC_SIZEWE,
        PointerCursor::RowResize => IDC_SIZENS,
        PointerCursor::NotAllowed => IDC_NO,
        PointerCursor::Crosshair => IDC_CROSS,
        _ => IDC_ARROW,
    };
    // SAFETY: A null module selects a predefined system cursor. The handle is
    // shared by Windows and remains valid without DestroyCursor.
    unsafe {
        let handle = LoadCursorW(ptr::null_mut(), name);
        if !handle.is_null() {
            SetCursor(handle);
        }
    }
}
