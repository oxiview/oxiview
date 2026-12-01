//! Main-thread AppKit clipboard and panel services. The application receives
//! owned clipboard data and paths, and performs any file I/O.

use super::{Native, boundary, find, text_input::owned_string};
use block2::RcBlock;
use objc2::{MainThreadOnly, Message, msg_send, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSModalResponse, NSModalResponseCancel,
    NSModalResponseOK, NSOpenPanel, NSPasteboard, NSPasteboardItem, NSPasteboardTypePNG,
    NSPasteboardTypeString, NSPasteboardTypeTIFF, NSSavePanel,
};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString, NSURL};
use oxiview_platform::{
    ClipboardContents, ClipboardRequest, ClipboardResponse, DesktopCommand, DesktopError,
    DesktopEvent, DesktopResponse, FilePanelKind, FilePanelRequest, OpenPanelKind, RequestId,
    WindowEvent, WindowId,
};
use std::{
    cell::RefCell,
    ffi::{CStr, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    rc::Rc,
};

pub(super) fn clipboard(window: WindowId, request: ClipboardRequest) -> WindowEvent {
    let _span = tracing::debug_span!("platform.clipboard", window_id = window.as_u64()).entered();
    let result = clipboard_on(&NSPasteboard::generalPasteboard(), &request);
    WindowEvent::Clipboard {
        id: request.id(),
        result,
    }
}

pub(super) fn clipboard_on(
    board: &NSPasteboard,
    request: &ClipboardRequest,
) -> Result<ClipboardResponse, String> {
    match request {
        ClipboardRequest::Read { .. } => read_text(board).map(ClipboardResponse::Read),
        ClipboardRequest::Write { text, .. } => {
            write_clipboard(board, Some(text), None).map(|()| ClipboardResponse::Written)
        }
        _ => Err("Unsupported clipboard request".into()),
    }
}

pub(super) fn rich_clipboard(
    window: WindowId,
    command: &DesktopCommand,
) -> Result<DesktopResponse, DesktopError> {
    let _span = tracing::debug_span!("platform.clipboard", window_id = window.as_u64()).entered();
    rich_clipboard_on(&NSPasteboard::generalPasteboard(), command)
}

pub(super) fn rich_clipboard_on(
    board: &NSPasteboard,
    command: &DesktopCommand,
) -> Result<DesktopResponse, DesktopError> {
    match command {
        DesktopCommand::ReadClipboard => Ok(DesktopResponse::Clipboard(ClipboardContents {
            text: read_text(board).map_err(DesktopError::Failed)?,
            png: read_png(board).map_err(DesktopError::Failed)?,
        })),
        DesktopCommand::WriteClipboard(contents) => {
            write_clipboard(board, contents.text.as_deref(), contents.png.as_deref())
                .map_err(DesktopError::Failed)?;
            Ok(DesktopResponse::Applied)
        }
        _ => Err(DesktopError::Unsupported),
    }
}

fn read_text(board: &NSPasteboard) -> Result<Option<String>, String> {
    // SAFETY: This is AppKit's static NSString for plain text pasteboard items.
    let plain_text = unsafe { NSPasteboardTypeString };
    if let Some(text) = board.stringForType(plain_text) {
        return owned_string(&text)
            .map(Some)
            .ok_or_else(|| "Clipboard text contains invalid Unicode".into());
    }
    if board
        .availableTypeFromArray(&NSArray::from_slice(&[plain_text]))
        .is_some()
    {
        return Err("Could not read plain text from the clipboard".into());
    }
    Ok(None)
}

/// Preserve explicit PNG bytes and convert TIFF when the pasteboard has no PNG.
fn read_png(board: &NSPasteboard) -> Result<Option<Vec<u8>>, String> {
    // SAFETY: This is AppKit's static NSString for the public.png pasteboard type.
    let png_type = unsafe { NSPasteboardTypePNG };
    if let Some(png) = board.dataForType(png_type) {
        return Ok(Some(png.to_vec()));
    }
    if board
        .availableTypeFromArray(&NSArray::from_slice(&[png_type]))
        .is_some()
    {
        return Err("Could not read PNG data from the clipboard".into());
    }

    // SAFETY: This is AppKit's static NSString for the public.tiff pasteboard type.
    let tiff_type = unsafe { NSPasteboardTypeTIFF };
    let Some(tiff) = board.dataForType(tiff_type) else {
        if board
            .availableTypeFromArray(&NSArray::from_slice(&[tiff_type]))
            .is_some()
        {
            return Err("Could not read TIFF data from the clipboard".into());
        }
        return Ok(None);
    };
    let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)
        .ok_or("Could not decode TIFF from the clipboard")?;
    // SAFETY: The empty properties dictionary contains no keys or values that
    // need to satisfy AppKit's PNG encoder property requirements.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or("Could not convert clipboard TIFF to PNG")?;
    Ok(Some(png.to_vec()))
}

fn write_clipboard(
    board: &NSPasteboard,
    text: Option<&str>,
    png: Option<&[u8]>,
) -> Result<(), String> {
    if text.is_none() && png.is_none() {
        board.clearContents();
        return Ok(());
    }

    let item = NSPasteboardItem::new();
    if let Some(text) = text {
        // SAFETY: This is AppKit's static NSString for plain text pasteboard items.
        let plain_text = unsafe { NSPasteboardTypeString };
        if !item.setString_forType(&NSString::from_str(text), plain_text) {
            return Err("Could not add plain text to the clipboard item".into());
        }
    }
    if let Some(png) = png {
        // SAFETY: This is AppKit's static NSString for the public.png pasteboard type.
        let png_type = unsafe { NSPasteboardTypePNG };
        if !item.setData_forType(&NSData::with_bytes(png), png_type) {
            return Err("Could not add PNG data to the clipboard item".into());
        }
    }

    board.clearContents();
    if !board.writeObjects(&NSArray::from_slice(&[ProtocolObject::from_ref(&*item)])) {
        return Err("The clipboard rejected the item".into());
    }
    Ok(())
}

enum Panel {
    File {
        id: RequestId,
        panel: Retained<NSSavePanel>,
    },
    Desktop {
        id: RequestId,
        panel: Retained<NSOpenPanel>,
    },
}

impl Panel {
    fn sheet(&self) -> &NSSavePanel {
        match self {
            Self::File { panel, .. } => panel,
            Self::Desktop { panel, .. } => panel,
        }
    }

    fn reply(&self, response: NSModalResponse) -> WindowEvent {
        match self {
            Self::File { id, panel } => WindowEvent::FilePanel {
                id: *id,
                result: panel_selection(response, || panel_path(panel)),
            },
            Self::Desktop { id, panel } => WindowEvent::Desktop(DesktopEvent::Response {
                id: *id,
                result: panel_selection(response, || panel_paths(panel))
                    .map(DesktopResponse::Panel)
                    .map_err(DesktopError::Failed),
            }),
        }
    }
}

struct ActivePanel {
    token: Rc<()>,
    panel: Panel,
}

#[derive(Default)]
pub(super) struct Panels {
    active: RefCell<Option<ActivePanel>>,
}

impl Panels {
    pub(super) fn show(&self, window: &Native, request: FilePanelRequest) {
        let id = request.id;
        if !self.available(window) {
            window.route_input(WindowEvent::FilePanel {
                id,
                result: Err("A panel is already open for this window".into()),
            });
            return;
        }
        let panel = match request.kind {
            FilePanelKind::Open => {
                let panel = NSOpenPanel::openPanel(window.view.mtm());
                panel.setCanChooseFiles(true);
                panel.setCanChooseDirectories(false);
                panel.setAllowsMultipleSelection(false);
                panel.into_super()
            }
            FilePanelKind::Save { suggested_name } => {
                let panel = NSSavePanel::savePanel(window.view.mtm());
                panel.setCanCreateDirectories(true);
                if let Some(name) = suggested_name {
                    panel.setNameFieldStringValue(&NSString::from_str(&name));
                }
                panel
            }
            _ => {
                window.route_input(WindowEvent::FilePanel {
                    id,
                    result: Err("Unsupported file panel kind".into()),
                });
                return;
            }
        };
        self.begin(window, Panel::File { id, panel });
    }

    pub(super) fn show_desktop(&self, window: &Native, id: RequestId, kind: OpenPanelKind) {
        if !self.available(window) {
            window.route_input(WindowEvent::Desktop(DesktopEvent::Response {
                id,
                result: Err(DesktopError::Failed(
                    "A panel is already open for this window".into(),
                )),
            }));
            return;
        }
        let panel = NSOpenPanel::openPanel(window.view.mtm());
        let is_folder = kind == OpenPanelKind::Folder;
        panel.setCanChooseDirectories(is_folder);
        panel.setCanChooseFiles(!is_folder);
        panel.setAllowsMultipleSelection(!is_folder);
        self.begin(window, Panel::Desktop { id, panel });
    }

    fn available(&self, window: &Native) -> bool {
        self.active.borrow().is_none() && window.window.attachedSheet().is_none()
    }

    fn begin(&self, window: &Native, panel: Panel) {
        let sheet = panel.sheet().retain();
        let token = Rc::new(());
        self.active.replace(Some(ActivePanel {
            token: token.clone(),
            panel,
        }));
        let window_id = window.shared.id;
        // AppKit retains the completion block. Identify this sheet instance
        // even when different commands use the same application request ID.
        let handler = RcBlock::new(move |response: NSModalResponse| {
            boundary(|| {
                if let Some(window) = find(window_id) {
                    window.panels.complete(&window, &token, response);
                }
            });
        });
        sheet.beginSheetModalForWindow_completionHandler(&window.window, &handler);
    }

    fn complete(&self, window: &Native, token: &Rc<()>, response: NSModalResponse) {
        let active = {
            let mut active = self.active.borrow_mut();
            if !active
                .as_ref()
                .is_some_and(|panel| Rc::ptr_eq(&panel.token, token))
            {
                return;
            }
            active.take()
        };
        if let Some(active) = active {
            let reply = active.panel.reply(response);
            active.panel.sheet().orderOut(None);
            window.route_input(reply);
        }
    }

    pub(super) fn close(&self) {
        let active = self.active.borrow_mut().take();
        if let Some(active) = active {
            // SAFETY: AppKit defines nil as an accepted sender for this action.
            // The AppKit-owned sheet and its parent still exist on the main thread.
            unsafe {
                active.panel.sheet().cancel(None);
            }
        }
    }
}

fn panel_selection<T>(
    response: NSModalResponse,
    selected: impl FnOnce() -> Result<T, String>,
) -> Result<Option<T>, String> {
    if response == NSModalResponseOK {
        selected().map(Some)
    } else if response == NSModalResponseCancel {
        Ok(None)
    } else {
        Err("AppKit could not complete the file panel".into())
    }
}

fn panel_path(panel: &NSSavePanel) -> Result<PathBuf, String> {
    let url = panel.URL().ok_or("The panel did not return a file URL")?;
    file_path(&url).ok_or_else(|| "Could not get the selected file path".into())
}

fn panel_paths(panel: &NSOpenPanel) -> Result<Vec<PathBuf>, String> {
    let urls = panel.URLs();
    if urls.is_empty() {
        return Err("The panel did not return any file URLs".into());
    }
    urls.to_vec()
        .into_iter()
        .map(|url| file_path(&url).ok_or_else(|| "Could not get a selected file path".into()))
        .collect()
}

fn file_path(url: &NSURL) -> Option<PathBuf> {
    if !url.isFileURL() {
        return None;
    }
    // SAFETY: This is NSURL's exact selector and C-string return ABI. Its
    // representation is borrowed until the active autorelease pool drains.
    let path: *const c_char = unsafe { msg_send![url, fileSystemRepresentation] };
    if path.is_null() {
        return None;
    }
    // SAFETY: The live file NSURL returned a non-null, NUL-terminated path for
    // this pool lifetime; the PathBuf copies the bytes before releasing the URL.
    let path = unsafe { CStr::from_ptr(path) };
    Some(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
}

#[cfg(test)]
#[path = "desktop_services_tests.rs"]
mod tests;
