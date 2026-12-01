//! Decodes AppKit pasteboard drops on the main thread. Only the window's
//! accepted file URLs and plain text cross the platform port.

use super::{ContentView, Native, text_input::owned_string};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, msg_send};
use objc2_app_kit::{
    NSDragOperation, NSDraggingInfo, NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeString,
    NSPasteboardURLReadingFileURLsOnlyKey,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};
use oxiview_base::Point;
use oxiview_platform::{DesktopEvent, DropAcceptance, DropPayload, WindowEvent};
use std::ffi::{CStr, OsStr, c_char};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Acceptance {
    files: bool,
    text: bool,
}

impl Acceptance {
    pub(super) fn apply(window: &Native, acceptance: DropAcceptance) {
        let next = Self {
            files: acceptance.files,
            text: acceptance.text,
        };
        if window.drop_acceptance.replace(next) != next {
            next.register(&window.view);
        }
    }

    fn register(self, view: &ContentView) {
        view.unregisterDraggedTypes();
        let types = self.types();
        if !types.is_empty() {
            view.registerForDraggedTypes(&NSArray::from_slice(&types));
        }
    }

    fn types(self) -> Vec<&'static NSString> {
        // SAFETY: These are process-lifetime AppKit pasteboard type constants.
        unsafe {
            [
                self.files.then_some(NSPasteboardTypeFileURL),
                self.text.then_some(NSPasteboardTypeString),
            ]
            .into_iter()
            .flatten()
            .collect()
        }
    }

    fn accepts(self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
        if !sender
            .draggingSourceOperationMask()
            .contains(NSDragOperation::Copy)
        {
            return false;
        }
        let types = self.types();
        !types.is_empty()
            && sender
                .draggingPasteboard()
                .availableTypeFromArray(&NSArray::from_slice(&types))
                .is_some()
    }
}

impl Native {
    pub(super) fn drop_operation(
        &self,
        sender: &ProtocolObject<dyn NSDraggingInfo>,
    ) -> NSDragOperation {
        if !self.is_closed() && self.drop_acceptance.get().accepts(sender) {
            NSDragOperation::Copy
        } else {
            NSDragOperation::None
        }
    }

    pub(super) fn perform_drop(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
        if self.drop_operation(sender) != NSDragOperation::Copy {
            return false;
        }
        let point = self
            .view
            .convertPoint_fromView(sender.draggingLocation(), None);
        if !point.x.is_finite() || !point.y.is_finite() {
            return false;
        }
        let board = sender.draggingPasteboard();
        let acceptance = self.drop_acceptance.get();
        let files = if acceptance.files {
            file_paths(&board)
        } else {
            Vec::new()
        };
        let text = if acceptance.text {
            plain_text(&board)
        } else {
            None
        };
        if files.is_empty() && text.is_none() {
            return false;
        }
        self.route_input(WindowEvent::Desktop(DesktopEvent::Dropped {
            position: Point::new(point.x, point.y),
            payload: DropPayload { files, text },
        }));
        true
    }
}

fn file_paths(board: &NSPasteboard) -> Vec<PathBuf> {
    let classes = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: This is AppKit's immutable NSString option key. Its value is an NSNumber boolean.
    let key = unsafe { NSPasteboardURLReadingFileURLsOnlyKey };
    let yes = NSNumber::new_bool(true);
    let options = NSDictionary::from_slices(&[key], &[yes.as_ref()]);
    // SAFETY: NSURL implements NSPasteboardReading and the dictionary contains
    // one valid option. Downcast each returned object before treating it as a URL.
    let objects = unsafe { board.readObjectsForClasses_options(&classes, Some(&options)) };
    objects
        .into_iter()
        .flat_map(|objects| {
            objects
                .to_vec()
                .into_iter()
                .filter_map(|object| object.downcast::<NSURL>().ok())
                .filter_map(|url| file_path(&url))
        })
        .collect()
}

fn plain_text(board: &NSPasteboard) -> Option<String> {
    // SAFETY: This is the process-lifetime AppKit pasteboard type for plain text.
    let kind = unsafe { NSPasteboardTypeString };
    board
        .stringForType(kind)
        .and_then(|text| owned_string(&text))
}

fn file_path(url: &NSURL) -> Option<PathBuf> {
    if !url.isFileURL()
        || url.host().is_some_and(|host| {
            !owned_string(&host)
                .is_some_and(|host| host.is_empty() || host.eq_ignore_ascii_case("localhost"))
        })
    {
        return None;
    }
    // SAFETY: This calls the exact NSURL selector with its nullable C string ABI.
    // The returned bytes stay valid while the autorelease pool and URL are live.
    let path: *const c_char = unsafe { msg_send![url, fileSystemRepresentation] };
    if path.is_null() {
        return None;
    }
    // SAFETY: The checked URL returned a non-null, NUL-terminated path. Copy it
    // before the autorelease pool is drained.
    let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
    let path = PathBuf::from(OsStr::from_bytes(bytes));
    path.is_absolute().then_some(path)
}
