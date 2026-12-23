//! The HWND thread owns each clipboard transaction. Allocate and validate all
//! data before emptying the clipboard and transfer ownership only on success.

use super::codec;
use std::{io, mem::size_of_val, ptr, slice};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
            OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

unsafe extern "C" {
    fn wcsnlen(text: *const u16, maximum: usize) -> usize;
}

pub(super) fn read(hwnd: HWND) -> Result<Option<String>, String> {
    let _open = Clipboard::open(hwnd)?;
    let format = u32::from(CF_UNICODETEXT);
    // SAFETY: The clipboard remains open on this thread until the copied text is owned.
    if unsafe { IsClipboardFormatAvailable(format) } == 0 {
        return Ok(None);
    }
    // SAFETY: CF_UNICODETEXT returns a system-owned HGLOBAL on success.
    let handle = unsafe { GetClipboardData(format) };
    if handle.is_null() {
        return Err(failure("read"));
    }
    // SAFETY: The system handle remains valid while we keep the clipboard open.
    let bytes = unsafe { GlobalSize(handle) };
    if bytes < 2 || bytes > isize::MAX as usize {
        return Err("invalid clipboard allocation size".into());
    }
    // SAFETY: The system owns this live handle. We balance this lock before closing.
    let locked = unsafe { GlobalLock(handle) };
    if locked.is_null() {
        return Err(failure("lock"));
    }
    let text = locked.cast::<u16>();
    // SAFETY: The CRT searches at most the locked allocation's complete wide
    // characters. Padding after the terminator need not be initialized.
    let len = unsafe { wcsnlen(text, bytes / 2) };
    let result = if len >= bytes / 2 {
        Err("unterminated clipboard text".into())
    } else {
        // SAFETY: The initialized string including its terminator fits in
        // the aligned HGLOBAL and this borrow ends before GlobalUnlock.
        codec::decode(unsafe { slice::from_raw_parts(text, len + 1) })
    };
    // SAFETY: Matched to the successful lock of this handle above.
    unsafe { GlobalUnlock(handle) };
    result.map(Some)
}

pub(super) fn write(hwnd: HWND, text: Option<&str>) -> Result<(), String> {
    let memory = text.map(Storage::new).transpose()?;
    let _open = Clipboard::open(hwnd)?;
    // SAFETY: The successful OpenClipboard supplied a valid owner HWND.
    if unsafe { EmptyClipboard() } == 0 {
        return Err(failure("clear"));
    }
    if let Some(memory) = memory {
        // SAFETY: The movable allocation is unlocked and holds a terminated
        // UTF-16 string. The system takes it only when SetClipboardData succeeds.
        let transferred = unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), memory.0) };
        if transferred.is_null() {
            return Err(failure("write"));
        }
        std::mem::forget(memory);
    }
    Ok(())
}

struct Clipboard;
impl Clipboard {
    fn open(hwnd: HWND) -> Result<Self, String> {
        // SAFETY: The window thread holds its live HWND throughout the operation.
        if unsafe { OpenClipboard(hwnd) } == 0 {
            return Err(failure("open"));
        }
        Ok(Self)
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: This nonescaping guard follows one successful open on this thread.
        unsafe { CloseClipboard() };
    }
}

struct Storage(HGLOBAL);
impl Storage {
    fn new(text: &str) -> Result<Self, String> {
        let units = codec::encode(text)?;
        // SAFETY: The slice size covers the encoded text including its terminator.
        let allocation =
            unsafe { GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size_of_val(units.as_slice())) };
        if allocation.is_null() {
            return Err(failure("allocate"));
        }
        let memory = Self(allocation);
        // SAFETY: The allocation is owned and not yet published.
        let locked = unsafe { GlobalLock(allocation) };
        if locked.is_null() {
            return Err(failure("lock"));
        }
        // SAFETY: The lock provides an exclusive aligned allocation of at least
        // units.len() UTF-16 units distinct from the source. No access survives unlock.
        unsafe {
            ptr::copy_nonoverlapping(units.as_ptr(), locked.cast::<u16>(), units.len());
            GlobalUnlock(allocation);
        }
        Ok(memory)
    }
}
impl Drop for Storage {
    fn drop(&mut self) {
        // SAFETY: Only an allocation that never transferred to the clipboard reaches drop.
        unsafe { GlobalFree(self.0) };
    }
}

fn failure(action: &str) -> String {
    format!(
        "could not {action} clipboard: {}",
        io::Error::last_os_error()
    )
}
