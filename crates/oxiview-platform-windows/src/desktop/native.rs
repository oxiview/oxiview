//! Routes commands and replies by window and request family. Only the
//! owning thread touches the HWND. Dialog workers hold a queue sender.

use super::{
    clipboard,
    panels::{Panel, Panels},
    preferences,
};
use oxiview_base::Point;
use oxiview_platform::{
    ClipboardContents, ClipboardRequest, ClipboardResponse, DesktopCapabilities, DesktopCommand,
    DesktopError, DesktopEvent, DesktopRequest, DesktopResponse, DropPayload, PlatformCommand,
    SystemPreferences, WindowEvent,
};
use std::{
    cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr, sync::Arc,
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, DragQueryPoint, HDROP},
        WindowsAndMessaging::{
            WM_DROPFILES, WM_DWMCOLORIZATIONCOLORCHANGED, WM_DWMCOMPOSITIONCHANGED,
            WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
        },
    },
};

pub(crate) fn capabilities() -> DesktopCapabilities {
    DesktopCapabilities {
        open_folders: true,
        open_multiple_files: true,
        pointer_cursor: true,
        file_drop: true,
        ..Default::default()
    }
}

pub(crate) struct Desktop {
    hwnd: HWND,
    emit: Arc<dyn Fn(WindowEvent) + Send + Sync>,
    current: Cell<SystemPreferences>,
    accepts_files: Cell<bool>,
    panels: Panels,
}

impl Desktop {
    pub(crate) fn new(hwnd: HWND, emit: Arc<dyn Fn(WindowEvent) + Send + Sync>) -> Self {
        let initial = preferences::sample();
        preferences::update_title(hwnd, initial);
        Self {
            hwnd,
            emit,
            current: Cell::new(initial),
            accepts_files: Cell::new(false),
            panels: Panels::default(),
        }
    }

    pub(crate) fn preferences(&self) -> SystemPreferences {
        self.current.get()
    }

    pub(crate) fn handle(&self, msg: u32, w: usize, _l: isize, scale: f64) -> Option<isize> {
        match msg {
            WM_SETTINGCHANGE
            | WM_THEMECHANGED
            | WM_DWMCOLORIZATIONCOLORCHANGED
            | WM_SYSCOLORCHANGE
            | WM_DWMCOMPOSITIONCHANGED => {
                let next = preferences::sample();
                let old = self.current.replace(next);
                if old != next {
                    (self.emit)(WindowEvent::PreferencesChanged { preferences: next });
                    if old.appearance != next.appearance
                        || old.increased_contrast != next.increased_contrast
                    {
                        preferences::update_title(self.hwnd, next);
                    }
                }
                // Preserve default nonclient handling for the native title bar.
                None
            }
            WM_DROPFILES => {
                let drop = FileDrop(w as HDROP);
                if self.accepts_files.get()
                    && let Some(event) = drop.event(scale)
                {
                    (self.emit)(WindowEvent::Desktop(event));
                }
                Some(0)
            }
            _ => None,
        }
    }

    pub(crate) fn command(&self, command: PlatformCommand) {
        match command {
            PlatformCommand::Clipboard(request) => {
                let id = request.id();
                let result = match request {
                    ClipboardRequest::Read { .. } => {
                        clipboard::read(self.hwnd).map(ClipboardResponse::Read)
                    }
                    ClipboardRequest::Write { text, .. } => {
                        clipboard::write(self.hwnd, Some(&text))
                            .map(|()| ClipboardResponse::Written)
                    }
                    _ => Err("unsupported clipboard request".into()),
                };
                (self.emit)(WindowEvent::Clipboard { id, result });
            }
            PlatformCommand::FilePanel(request) => {
                self.panels.show(Panel::Single(request), &self.emit);
            }
            PlatformCommand::Desktop(DesktopRequest {
                id,
                command: DesktopCommand::OpenPanel(kind),
            }) => {
                self.panels.show(Panel::Open(id, kind), &self.emit);
            }
            PlatformCommand::Desktop(DesktopRequest { id, command }) => {
                let result = self.apply(command);
                (self.emit)(WindowEvent::Desktop(DesktopEvent::Response { id, result }));
            }
            _ => tracing::warn!("unrecognized Windows desktop command"),
        }
    }

    pub(crate) fn close(&self) {
        self.panels.retire();
        if self.accepts_files.get() {
            self.accept_files(false);
        }
    }

    fn accept_files(&self, accept: bool) {
        self.accepts_files.set(accept);
        // SAFETY: Only the HWND thread registers its own live drop target.
        unsafe { DragAcceptFiles(self.hwnd, i32::from(accept)) };
    }

    fn apply(&self, command: DesktopCommand) -> Result<DesktopResponse, DesktopError> {
        match command {
            DesktopCommand::SetDropAcceptance(acceptance) if !acceptance.text => {
                self.accept_files(acceptance.files);
                Ok(DesktopResponse::Applied)
            }
            DesktopCommand::ReadClipboard => {
                let text = clipboard::read(self.hwnd).map_err(DesktopError::Failed)?;
                Ok(DesktopResponse::Clipboard(ClipboardContents {
                    text,
                    png: None,
                }))
            }
            DesktopCommand::WriteClipboard(contents) if contents.png.is_none() => {
                clipboard::write(self.hwnd, contents.text.as_deref())
                    .map_err(DesktopError::Failed)?;
                Ok(DesktopResponse::Applied)
            }
            _ => Err(DesktopError::Unsupported),
        }
    }
}

struct FileDrop(HDROP);
impl FileDrop {
    fn event(&self, scale: f64) -> Option<DesktopEvent> {
        let mut point = POINT::default();
        // SAFETY: WM_DROPFILES supplies this HDROP until DragFinish. A false
        // result means that the point is outside the content area.
        if unsafe { DragQueryPoint(self.0, &mut point) } == 0 || !scale.is_finite() || scale <= 0.0
        {
            return None;
        }
        // SAFETY: The special index requests the count and requires no buffer.
        let count = unsafe { DragQueryFileW(self.0, u32::MAX, ptr::null_mut(), 0) };
        if count == 0 {
            return None;
        }
        let mut files = Vec::new();
        for index in 0..count {
            files.push(self.path(index)?);
        }
        Some(DesktopEvent::Dropped {
            position: Point::new(f64::from(point.x) / scale, f64::from(point.y) / scale),
            payload: DropPayload { files, text: None },
        })
    }

    fn path(&self, index: u32) -> Option<PathBuf> {
        // SAFETY: The index was counted on this same HDROP, null requests its path length.
        let len = unsafe { DragQueryFileW(self.0, index, ptr::null_mut(), 0) };
        let capacity = len.checked_add(1)?;
        let mut name = vec![0; capacity as usize];
        // SAFETY: The writable buffer has room for the measured path and trailing NUL.
        let written = unsafe { DragQueryFileW(self.0, index, name.as_mut_ptr(), capacity) };
        (written == len && len != 0)
            .then(|| PathBuf::from(OsString::from_wide(&name[..len as usize])))
    }
}

impl Drop for FileDrop {
    fn drop(&mut self) {
        // SAFETY: This is the sole guard for the message's HDROP, even for a rejected drop.
        unsafe { DragFinish(self.0) };
    }
}
