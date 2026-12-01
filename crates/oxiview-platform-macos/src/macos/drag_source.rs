//! Owns AppKit drag sessions on the main thread. A session requires a live
//! content-view mouse gesture, and completion retires the request once.

use super::{Native, native_time, seconds};
use objc2::rc::Retained;
use objc2::{AnyThread, Message, runtime::ProtocolObject};
use objc2_app_kit::{
    NSDragOperation, NSDraggingItem, NSDraggingSession, NSEvent, NSEventType, NSImage,
    NSPasteboardItem, NSPasteboardTypeFileURL, NSPasteboardTypeString,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSURL, ns_string};
use oxiview_platform::{DesktopError, DesktopEvent, DropPayload, RequestId, WindowEvent};
use std::cell::{Cell, RefCell};
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::ptr::NonNull;
use std::time::Duration;

const EVENT_LIFETIME: Duration = Duration::from_secs(1);

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    Held(Retained<NSEvent>),
    Consumed,
}

#[derive(Clone, Copy)]
enum Session {
    Starting(Option<(isize, bool)>),
    Running { id: RequestId, sequence: isize },
}

#[derive(Default)]
pub(super) struct Source {
    gesture: RefCell<Gesture>,
    session: Cell<Option<Session>>,
}

impl Source {
    pub(super) fn observe(&self, event: &NSEvent, title_drag: bool) -> bool {
        let mut gesture = self.gesture.borrow_mut();
        match event.r#type() {
            NSEventType::LeftMouseDown => {
                *gesture = if title_drag || self.session.get().is_some() {
                    Gesture::Consumed
                } else {
                    Gesture::Held(event.retain())
                };
                matches!(*gesture, Gesture::Consumed)
            }
            NSEventType::LeftMouseDragged => {
                if matches!(*gesture, Gesture::Held(_)) {
                    *gesture = Gesture::Held(event.retain());
                }
                matches!(*gesture, Gesture::Consumed)
            }
            NSEventType::LeftMouseUp => {
                matches!(std::mem::take(&mut *gesture), Gesture::Consumed)
            }
            _ => false,
        }
    }

    pub(super) fn invalidate_gesture(&self) {
        let mut gesture = self.gesture.borrow_mut();
        if matches!(*gesture, Gesture::Held(_)) {
            *gesture = Gesture::Idle;
        }
    }

    pub(super) fn close(&self) {
        self.gesture.replace(Gesture::Idle);
        self.session.set(None);
    }

    pub(super) fn begin(
        &self,
        native: &Native,
        id: RequestId,
        payload: DropPayload,
    ) -> Result<Option<bool>, DesktopError> {
        if !native
            .shared
            .lock()
            .is_ok_and(|queue| queue.is_live() && !queue.close_requested())
        {
            return Err(failed("The drag source window is closing"));
        }
        if self.session.get().is_some() {
            return Err(failed("A native drag is already active for this window"));
        }
        let event = match &*self.gesture.borrow() {
            Gesture::Held(event) => event.clone(),
            _ => return Err(failed("A current primary mouse gesture is required")),
        };
        if !native.window.isKeyWindow()
            || !is_current(
                &event,
                native.window.windowNumber(),
                native_time(),
                NSEvent::pressedMouseButtons() & 1 != 0,
            )
        {
            self.invalidate_gesture();
            return Err(failed("A current primary mouse gesture is required"));
        }
        let writers = items(payload)?;
        let position = native
            .view
            .convertPoint_fromView(event.locationInWindow(), None);
        let frame = NSRect::new(
            NSPoint::new(position.x - 14.0, position.y - 14.0),
            NSSize::new(28.0, 28.0),
        );
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            ns_string!("doc.on.clipboard"),
            None,
        );
        let dragging: Vec<_> = writers
            .iter()
            .map(|writer| {
                let item = NSDraggingItem::initWithPasteboardWriter(
                    NSDraggingItem::alloc(),
                    ProtocolObject::from_ref(&**writer),
                );
                let contents: Option<&objc2::runtime::AnyObject> =
                    image.as_deref().map(|image| image.as_ref());
                // SAFETY: NSDraggingItem accepts an NSImage as frame contents.
                unsafe {
                    item.setDraggingFrame_contents(frame, contents);
                }
                item
            })
            .collect();
        let dragging = NSArray::from_retained_slice(&dragging);
        if NSEvent::pressedMouseButtons() & 1 == 0 {
            self.invalidate_gesture();
            return Err(failed("The primary mouse button was released"));
        }
        self.gesture.replace(Gesture::Consumed);
        self.session.set(Some(Session::Starting(None)));
        // AppKit takes the remainder of this stroke, including its mouse-up.
        native.route_input(WindowEvent::PointerInterrupted {
            timestamp: native_time(),
        });
        let session = native.view.beginDraggingSessionWithItems_event_source(
            &dragging,
            &event,
            ProtocolObject::from_ref(&*native.view),
        );
        let sequence = session.draggingSequenceNumber();
        match self.session.get() {
            Some(Session::Starting(Some((ended, dropped)))) if ended == sequence => {
                self.session.set(None);
                Ok(Some(dropped))
            }
            Some(Session::Starting(_)) => {
                self.session.set(Some(Session::Running { id, sequence }));
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    pub(super) fn ended(
        &self,
        native: &Native,
        session: &NSDraggingSession,
        operation: NSDragOperation,
    ) {
        let sequence = session.draggingSequenceNumber();
        let dropped = operation != NSDragOperation::None;
        match self.session.get() {
            Some(Session::Starting(_)) => self
                .session
                .set(Some(Session::Starting(Some((sequence, dropped))))),
            Some(Session::Running {
                id,
                sequence: active,
            }) if active == sequence => {
                self.session.set(None);
                if native
                    .shared
                    .lock()
                    .is_ok_and(|queue| queue.is_live() && !queue.close_requested())
                {
                    native.route_input(WindowEvent::Desktop(DesktopEvent::DragEnded {
                        id,
                        dropped,
                    }));
                }
            }
            _ => {}
        }
    }
}

pub(super) fn is_current(event: &NSEvent, window: isize, now: Duration, button_held: bool) -> bool {
    button_held
        && event.windowNumber() == window
        && matches!(
            event.r#type(),
            NSEventType::LeftMouseDown | NSEventType::LeftMouseDragged
        )
        && event.timestamp().is_finite()
        && event.timestamp() > 0.0
        && now
            .checked_sub(seconds(event.timestamp()))
            .is_some_and(|age| age <= EVENT_LIFETIME)
}

pub(super) fn items(payload: DropPayload) -> Result<Vec<Retained<NSPasteboardItem>>, DesktopError> {
    let mut writers = Vec::new();
    for path in payload.files {
        if !path.is_absolute() {
            return Err(failed("Native drag files require absolute paths"));
        }
        let bytes = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| failed("Native drag path contains a NUL byte"))?;
        // SAFETY: The URL factory copies a valid NUL-terminated filesystem path.
        let url = unsafe {
            NSURL::fileURLWithFileSystemRepresentation_isDirectory_relativeToURL(
                NonNull::from(bytes.as_bytes_with_nul()).cast(),
                bytes.as_bytes().ends_with(b"/"),
                None,
            )
        };
        let representation = url
            .absoluteString()
            .ok_or_else(|| failed("Could not encode a native drag file URL"))?;
        let item = NSPasteboardItem::new();
        // SAFETY: This is AppKit's process-lifetime pasteboard type constant.
        if !item.setString_forType(&representation, unsafe { NSPasteboardTypeFileURL }) {
            return Err(failed("Could not write a native drag file URL"));
        }
        writers.push(item);
    }
    if let Some(text) = payload.text {
        if writers.is_empty() {
            writers.push(NSPasteboardItem::new());
        }
        // SAFETY: This is AppKit's process-lifetime pasteboard type constant.
        if !writers[0].setString_forType(&NSString::from_str(&text), unsafe {
            NSPasteboardTypeString
        }) {
            return Err(failed("Could not write native drag text"));
        }
    }
    if writers.is_empty() {
        return Err(failed("A native drag requires files or text"));
    }
    Ok(writers)
}

fn failed(message: &str) -> DesktopError {
    DesktopError::Failed(message.into())
}
