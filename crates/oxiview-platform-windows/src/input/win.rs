//! Captures keyboard, IMM32 and mouse messages without blocking the HWND thread.

use super::{
    ime, keys,
    pointer::Pointer,
    state::{Capture, Queue},
};
use oxiview_base::PointerCursor;
use oxiview_platform::{TextInputSnapshot, WindowEvent};
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::{Ime::*, KeyboardAndMouse::GetFocus},
        WindowsAndMessaging::*,
    },
};

#[derive(Default)]
pub(crate) struct Input {
    queue: RefCell<Queue>,
    pointer: Pointer,
    ime_enabled: Cell<Option<bool>>,
}

impl Input {
    #[expect(
        clippy::too_many_arguments,
        reason = "Win32 message tuple plus captured geometry, time and endpoint sink"
    )]
    pub(crate) fn handle(
        &self,
        hwnd: HWND,
        msg: u32,
        w: usize,
        l: isize,
        scale: f64,
        now: Duration,
        emit: impl FnMut(WindowEvent),
    ) -> Option<isize> {
        let mut handled = Some(0);
        match msg {
            WM_SETCURSOR if w == hwnd as usize && u32::from(l as u16) == HTCLIENT => {
                self.pointer.apply_cursor();
                return Some(1);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                let pressed = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
                if let Some(event) = keys::transition(w as u16, l, pressed, now) {
                    self.route(event, emit);
                }
                // DefWindowProc owns system shortcuts such as Alt+F4.
                return (!matches!(msg, WM_SYSKEYDOWN | WM_SYSKEYUP)).then_some(0);
            }
            WM_UNICHAR if w == UNICODE_NOCHAR as usize => return Some(1),
            WM_UNICHAR => {
                if let Some(ch) = u32::try_from(w).ok().and_then(char::from_u32) {
                    self.queue.borrow_mut().push(Capture::Character(ch), now);
                }
            }
            WM_CHAR => {
                let mut queue = self.queue.borrow_mut();
                for _ in 0..(l as u16).max(1) {
                    queue.push(Capture::Unit(w as u16), now);
                }
            }
            WM_IME_SETCONTEXT => {
                let flags = l & !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
                // SAFETY: Forward this message on its original HWND with the
                // default composition UI disabled. Inline preedit owns it.
                return Some(unsafe { DefWindowProcW(hwnd, msg, w, flags) });
            }
            WM_IME_STARTCOMPOSITION => {
                self.queue.borrow_mut().push(Capture::Begin, now);
                self.reposition(hwnd, scale);
            }
            WM_IME_COMPOSITION => {
                let captures = ime::Context::acquire(hwnd)?.read(l as u32);
                for capture in captures.into_iter().flatten() {
                    self.queue.borrow_mut().push(capture, now);
                }
            }
            WM_IME_ENDCOMPOSITION => self.queue.borrow_mut().push(Capture::End, now),
            // Result strings above own composition commits. Passing this message
            // to DefWindowProc would generate a duplicate WM_CHAR.
            WM_IME_CHAR => return Some(0),
            WM_IME_NOTIFY if w as u32 == IMN_OPENCANDIDATE => {
                self.reposition(hwnd, scale);
                return None;
            }
            WM_SETFOCUS => {
                self.sync_ime(hwnd, scale);
                return None;
            }
            _ => {
                if msg == WM_KILLFOCUS {
                    self.queue.borrow_mut().blur(now);
                }
                let event = self.pointer.event(hwnd, msg, (w, l), scale, now);
                if let Some(event) = event {
                    self.queue.borrow_mut().push(Capture::Event(event), now);
                } else if msg != WM_KILLFOCUS {
                    return None;
                }
                if matches!(msg, WM_CANCELMODE | WM_KILLFOCUS) {
                    handled = None;
                }
            }
        }
        self.drain(emit);
        handled
    }

    /// Close and activation must follow characters still waiting for a focus
    /// or selection snapshot. Events carry their own timestamp where applicable.
    pub(crate) fn route(&self, event: WindowEvent, emit: impl FnMut(WindowEvent)) {
        self.queue
            .borrow_mut()
            .push(Capture::Event(event), Duration::ZERO);
        self.drain(emit);
    }

    pub(crate) fn complete(&self, emit: impl FnMut(WindowEvent)) {
        self.queue.borrow_mut().complete();
        self.drain(emit);
    }

    fn drain(&self, mut emit: impl FnMut(WindowEvent)) {
        loop {
            let Some(event) = self.queue.borrow_mut().take() else {
                return;
            };
            emit(event);
        }
    }

    pub(crate) fn publish(&self, hwnd: HWND, snapshot: Option<TextInputSnapshot>, scale: f64) {
        let retire = self.queue.borrow_mut().publish(snapshot);
        // SAFETY: The calling HWND thread only cancels its focused composition.
        let focused = unsafe { GetFocus() } == hwnd;
        if retire
            && focused
            && let Some(context) = ime::Context::acquire(hwnd)
        {
            context.cancel();
        }
        self.sync_ime(hwnd, scale);
    }

    fn sync_ime(&self, hwnd: HWND, scale: f64) {
        let enabled = self.queue.borrow().caret().is_some();
        if self.ime_enabled.replace(Some(enabled)) != Some(enabled)
            && !ime::associate(hwnd, enabled)
        {
            self.ime_enabled.set(None);
        }
        self.reposition(hwnd, scale);
    }

    pub(crate) fn reposition(&self, hwnd: HWND, scale: f64) {
        let caret = self.queue.borrow().caret();
        if let Some(caret) = caret {
            ime::position(hwnd, caret, scale);
        }
    }

    pub(crate) fn cursor(&self, hwnd: HWND, cursor: PointerCursor) {
        self.pointer.set_cursor(hwnd, cursor);
    }
}
