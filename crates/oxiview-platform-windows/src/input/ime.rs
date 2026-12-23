//! IMM32 access stays on the window owner. Copy composition data before
//! releasing the context, and never retain a borrow of the input queue here.

use super::state::Capture;
use oxiview_base::Rect;
use std::ptr;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::Input::{Ime::*, KeyboardAndMouse::GetFocus},
};

pub(super) struct Context(HWND, HIMC);

impl Context {
    pub(super) fn acquire(hwnd: HWND) -> Option<Self> {
        // SAFETY: hwnd belongs to this window procedure. Drop returns the
        // acquired context on the same thread before the procedure returns.
        let context = unsafe { ImmGetContext(hwnd) };
        (!context.is_null()).then_some(Self(hwnd, context))
    }

    pub(super) fn cancel(&self) {
        // SAFETY: This scoped HIMC is still acquired on the owner thread.
        unsafe { ImmNotifyIME(self.1, NI_COMPOSITIONSTR, CPS_CANCEL, 0) };
    }

    pub(super) fn read(&self, flags: u32) -> [Option<Capture>; 2] {
        let result = if flags & GCS_RESULTSTR != 0 {
            self.text(GCS_RESULTSTR).map(Capture::Result)
        } else {
            None
        };
        let mark = if flags == 0 {
            Some(Capture::End)
        } else if flags & (GCS_COMPSTR | GCS_CURSORPOS) != 0 {
            self.text(GCS_COMPSTR).map(|text| {
                // SAFETY: GCS_CURSORPOS returns an offset, with no output buffer.
                let offset =
                    unsafe { ImmGetCompositionStringW(self.1, GCS_CURSORPOS, ptr::null_mut(), 0) };
                Capture::Mark(text, usize::try_from(offset).unwrap_or(usize::MAX))
            })
        } else {
            None
        };
        [result, mark]
    }

    fn text(&self, field: u32) -> Option<String> {
        // SAFETY: With a null buffer, the acquired context returns a byte count.
        let bytes = unsafe { ImmGetCompositionStringW(self.1, field, ptr::null_mut(), 0) };
        let length = usize::try_from(bytes).ok()?;
        if !length.is_multiple_of(2) {
            return None;
        }
        let mut units = Vec::new();
        units.try_reserve_exact(length / 2).ok()?;
        units.resize(length / 2, 0_u16);
        if length != 0 {
            // SAFETY: The initialized UTF-16 buffer is aligned and exactly
            // length bytes long. Reject changes between the query and copy.
            let copied = unsafe {
                ImmGetCompositionStringW(self.1, field, units.as_mut_ptr().cast(), bytes as u32)
            };
            if copied != bytes {
                return None;
            }
        }
        String::from_utf16(&units).ok()
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: The original HWND/HIMC pair is released once on the acquiring thread.
        unsafe { ImmReleaseContext(self.0, self.1) };
    }
}

pub(super) fn associate(hwnd: HWND, enabled: bool) -> bool {
    // Leave physical keys available to Keymaps outside editable content.
    let flags = if enabled { IACE_DEFAULT } else { 0 };
    // SAFETY: This is a window owned by the calling thread. Null detaches its
    // input context. IACE_DEFAULT restores the OS-owned default for this HWND.
    unsafe { ImmAssociateContextEx(hwnd, ptr::null_mut(), flags) != 0 }
}

pub(super) fn position(hwnd: HWND, caret: Rect, scale: f64) {
    // SAFETY: Query only the calling thread's focus. An inactive window can
    // share its default HIMC with the focused window and must leave it alone.
    if unsafe { GetFocus() } != hwnd {
        return;
    }
    let Some(context) = Context::acquire(hwnd) else {
        return;
    };
    let [left, top, right, bottom] = caret.edges().map(|v| (v * scale).round() as i32);
    let area = RECT {
        left,
        top,
        right: right.max(left.saturating_add(1)),
        bottom,
    };
    let composition = COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: POINT { x: left, y: top },
        rcArea: area,
    };
    let candidate = CANDIDATEFORM {
        dwIndex: 0,
        dwStyle: CFS_EXCLUDE,
        ptCurrentPos: POINT { x: left, y: bottom },
        rcArea: area,
    };
    // SAFETY: Both fully initialized records in physical client pixels remain
    // valid for these synchronous calls on the acquiring HWND thread.
    unsafe {
        ImmSetCompositionWindow(context.1, &composition);
        ImmSetCandidateWindow(context.1, &candidate);
    }
}
