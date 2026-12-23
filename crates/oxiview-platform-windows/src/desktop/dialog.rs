//! A file dialog and cancellation window share a private COM STA. Signaling
//! this window reaches the dialog's own modal pump without borrowing the UI HWND.

use super::panels::{Panel, Panels, Selection};
use oxiview_platform::{FilePanelKind, OpenPanelKind};
use std::{cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr};
use windows::{
    Win32::{
        Foundation::{E_INVALIDARG, E_POINTER, ERROR_CANCELLED},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
            FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
            FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
            IUnknown_GetWindow, SIGDN_FILESYSPATH,
        },
    },
    core::{Error, HRESULT, Interface, PCWSTR, Result},
};
use windows_sys::{
    Win32::{
        Foundation::HWND,
        System::Threading::GetCurrentThreadId,
        UI::{
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetWindowThreadProcessId, HWND_MESSAGE,
                PostMessageW, SendNotifyMessageW, WM_APP, WM_CLOSE,
            },
        },
    },
    core::w,
};

const CANCELLED: HRESULT = HRESULT::from_win32(ERROR_CANCELLED.0);
const CANCEL: u32 = WM_APP + 1;

pub(super) fn pick(panel: &Panel, panels: &Panels) -> Selection {
    match select(panel, panels) {
        Ok(paths) => Ok(Some(paths)),
        Err(error) if error.code() == CANCELLED => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

pub(super) fn cancel(target: usize) {
    // SAFETY: The slot lock prevents destruction of this worker-owned HWND
    // until the cross-thread notification returns. Use a sent message so
    // modal filtering of the posted queue cannot strand the dialog.
    if unsafe { SendNotifyMessageW(target as HWND, CANCEL, 0, 0) } == 0 {
        tracing::warn!("could not notify file dialog of window retirement");
    }
}

fn select(panel: &Panel, panels: &Panels) -> Result<Vec<PathBuf>> {
    // SAFETY: The worker is fresh, and the guard below balances both S_OK and S_FALSE.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()? };
    let _apartment = Apartment;
    let dialog = build(panel)?;
    let _target = CancelTarget::attach(&dialog, panels)?;
    // SAFETY: The dialog stays on its STA. An unowned panel keeps this modal
    // pump independent even if the originating window closes during Show.
    unsafe { dialog.Show(None)? };
    if matches!(panel, Panel::Open(_, OpenPanelKind::MultipleFiles)) {
        let open: IFileOpenDialog = dialog.cast()?;
        // SAFETY: Show succeeded on this STA and the dialog allows multiple selections.
        let items = unsafe { open.GetResults()? };
        // SAFETY: The shell item array is retained throughout enumeration on this thread.
        let count = unsafe { items.GetCount()? };
        let mut paths = Vec::new();
        for index in 0..count {
            // SAFETY: The index is within GetCount for this live result array.
            let item = unsafe { items.GetItemAt(index)? };
            paths.push(path(&item)?);
        }
        return Ok(paths);
    }
    // SAFETY: Show succeeded, and only one file or folder was requested.
    let item = unsafe { dialog.GetResult()? };
    Ok(vec![path(&item)?])
}

fn build(panel: &Panel) -> Result<IFileDialog> {
    let dialog: IFileDialog = match panel {
        Panel::Single(request) if matches!(request.kind, FilePanelKind::Save { .. }) => {
            // SAFETY: The current STA is initialized and the requested interface
            // belongs to the system Save dialog class. No aggregation is used.
            let save: IFileSaveDialog =
                unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)? };
            if let FilePanelKind::Save {
                suggested_name: Some(name),
            } = &request.kind
            {
                if name.contains('\0') {
                    return Err(E_INVALIDARG.into());
                }
                let wide: Vec<_> = name.encode_utf16().chain([0]).collect();
                // SAFETY: The suggested name is terminated and alive throughout the call.
                unsafe { save.SetFileName(PCWSTR(wide.as_ptr()))? };
            }
            save.cast()?
        }
        _ => {
            // SAFETY: The current STA is initialized and the system Open dialog
            // supports this interface. No aggregation is used.
            let open: IFileOpenDialog =
                unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
            open.cast()?
        }
    };
    let extra = match panel {
        Panel::Single(request) => match request.kind {
            FilePanelKind::Open => FOS_FILEMUSTEXIST,
            FilePanelKind::Save { .. } => FOS_OVERWRITEPROMPT,
            _ => return Err(E_INVALIDARG.into()),
        },
        Panel::Open(_, OpenPanelKind::MultipleFiles) => FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST,
        Panel::Open(_, OpenPanelKind::Folder) => FOS_PICKFOLDERS,
    };
    // SAFETY: These are documented options on the initialized STA dialog.
    unsafe {
        let options = dialog.GetOptions()?;
        dialog.SetOptions(
            options | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR | extra,
        )?;
    }
    Ok(dialog)
}

fn path(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: This shell item's filesystem display name is a task-allocated PWSTR.
    let text = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
    if text.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: The successful shell call returned a terminated string valid until
    // CoTaskMemFree. Copy as OsString to preserve even unpaired surrogate units.
    let path = unsafe { OsString::from_wide(text.as_wide()) };
    // SAFETY: The task allocation is owned by this call and no borrow survives.
    unsafe { CoTaskMemFree(Some(text.as_ptr().cast())) };
    Ok(path.into())
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: All COM references drop before this guard on the initializing thread.
        unsafe { CoUninitialize() };
    }
}

thread_local! {
    // Each private STA shows at most one panel and never shares COM pointers.
    static CURRENT: Cell<Option<IFileDialog>> = const { Cell::new(None) };
}

struct CancelTarget<'a> {
    hwnd: HWND,
    panels: &'a Panels,
}

impl<'a> CancelTarget<'a> {
    fn attach(dialog: &IFileDialog, panels: &'a Panels) -> Result<Self> {
        // SAFETY: STATIC is a built-in class. HWND_MESSAGE creates an invisible
        // dispatcher on the current thread with no application data or menu.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(Error::from_thread());
        }
        let target = Self { hwnd, panels };
        // SAFETY: Both the window and subclass live on this STA. The callback
        // reads only thread-local state and the guard removes it before teardown.
        if unsafe { SetWindowSubclass(hwnd, Some(on_message), 1, 0) } == 0 {
            return Err(Error::from_thread());
        }
        CURRENT.set(Some(dialog.clone()));
        if !panels.attach(hwnd as usize) {
            return Err(CANCELLED.into());
        }
        Ok(target)
    }
}

impl Drop for CancelTarget<'_> {
    fn drop(&mut self) {
        self.panels.detach();
        CURRENT.take();
        // SAFETY: The worker owns this window. The slot is detached and the
        // subclass can no longer receive cancellation after removal.
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(on_message), 1);
            DestroyWindow(self.hwnd);
        }
    }
}

/// # Safety
/// Called by the shell subclass dispatcher on the thread that installed it.
/// Unhandled messages must be forwarded with the original arguments.
unsafe extern "system" fn on_message(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _id: usize,
    _data: usize,
) -> isize {
    if msg != CANCEL {
        // SAFETY: The current callback received this message from the subclass chain.
        return unsafe { DefSubclassProc(hwnd, msg, w, l) };
    }
    let result = std::panic::catch_unwind(|| {
        if let Some(dialog) = CURRENT.take() {
            // SAFETY: Query the shell object in its own STA. Only target its
            // live dialog on this thread. WM_CLOSE follows the same path as
            // user cancellation and carries no pointers across the dispatch.
            unsafe {
                if let Ok(window) = IUnknown_GetWindow(&dialog)
                    && !window.0.is_null()
                    && GetWindowThreadProcessId(window.0, ptr::null_mut()) == GetCurrentThreadId()
                    && PostMessageW(window.0, WM_CLOSE, 0, 0) != 0
                {
                    return;
                }
                if let Err(error) = dialog.Close(CANCELLED) {
                    tracing::warn!(%error, "Windows file panel cancellation failed");
                }
            }
        }
    });
    if result.is_err() {
        std::process::abort();
    }
    0
}
