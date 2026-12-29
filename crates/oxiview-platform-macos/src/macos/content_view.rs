//! Registers the main-thread NSView subclass and translates responder callbacks.
//! The view routes owned input through the window registry without retaining the window.
//! objc2 supplies a versioned runtime name for the single responder class.

use super::{
    boundary, drag_source, find, menu, native_time,
    resize::{deliver, resize},
    seconds,
};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject,
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSCursor, NSDragOperation, NSDraggingContext, NSDraggingDestination, NSDraggingInfo,
    NSDraggingSession, NSDraggingSource, NSEvent, NSEventPhase, NSEventType, NSMenuItem,
    NSMenuItemValidation, NSTextInputContext, NSView,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CADisplayLink;
use oxiview_base::Point;
use oxiview_platform::{
    EditAction, PointerButton, PointerCursor, ScrollMomentum, ScrollPhase, WindowEvent, WindowId,
};
use std::{cell::Cell, sync::atomic::Ordering};

#[derive(Default)]
pub(super) struct ViewState {
    pub(super) id: Cell<Option<WindowId>>,
    pub(super) drag_source: drag_source::Source,
    setting_frame: Cell<bool>,
    pub(super) pointer_cursor: Cell<PointerCursor>,
}
define_class!(
    // SAFETY: NSView supports subclassing; all AppKit access stays on the main thread.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewState]
    pub(super) struct ContentView;
    // SAFETY: NSObjectProtocol imposes no additional invariants.
    unsafe impl NSObjectProtocol for ContentView {}
    // SAFETY: AppKit invokes validateMenuItem: on the main thread with a live NSMenuItem.
    unsafe impl NSMenuItemValidation for ContentView {
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            boundary(|| {
                let Some(action) = item.action().and_then(menu::edit_action_for_selector) else {
                    return false;
                };
                self.ivars()
                    .id
                    .get()
                    .and_then(find)
                    .is_some_and(|w| w.validate_edit_action(action))
            })
        }
    }
    // SAFETY: AppKit invokes these destination callbacks on the main thread
    // with a live sender. No drag info escapes the callback.
    unsafe impl NSDraggingDestination for ContentView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            boundary(|| self.drag_operation(sender))
        }
        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            boundary(|| self.drag_operation(sender))
        }
        #[unsafe(method(prepareForDragOperation:))]
        fn prepare_for_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            boundary(|| self.drag_operation(sender) == NSDragOperation::Copy)
        }
        #[unsafe(method(performDragOperation:))]
        fn perform_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            boundary(|| self.ivars().id.get().and_then(find).is_some_and(|w| w.perform_drop(sender)))
        }
        #[unsafe(method(wantsPeriodicDraggingUpdates))]
        fn wants_periodic_dragging_updates(&self) -> bool { false }
    }
    // SAFETY: AppKit invokes these source selectors on the main thread with a live session.
    unsafe impl NSDraggingSource for ContentView {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn source_operation(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }
        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn drag_ended(&self, session: &NSDraggingSession, _: NSPoint, operation: NSDragOperation) {
            boundary(|| {
                if let Some(window) = self.ivars().id.get().and_then(find).filter(|w| !w.is_closed()) {
                    self.ivars().drag_source.ended(&window, session, operation);
                }
            });
        }
    }
    impl ContentView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first(&self) -> bool { true }
        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool { false }
        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            boundary(|| {
                let rect = self.visibleRect();
                if rect.is_empty()
                    || !self.ivars().id.get().and_then(find).is_some_and(|w| w.cursor_window_active())
                {
                    return;
                }
                #[expect(deprecated, reason = "The legacy divider cursors support macOS 14.")]
                let cursor = match self.ivars().pointer_cursor.get() {
                    PointerCursor::NotAllowed => NSCursor::operationNotAllowedCursor(),
                    PointerCursor::Text => NSCursor::IBeamCursor(),
                    PointerCursor::Hand => NSCursor::pointingHandCursor(),
                    PointerCursor::ColResize => NSCursor::resizeLeftRightCursor(),
                    PointerCursor::RowResize => NSCursor::resizeUpDownCursor(),
                    PointerCursor::Crosshair => NSCursor::crosshairCursor(),
                    PointerCursor::Grab => NSCursor::openHandCursor(),
                    PointerCursor::Grabbing => NSCursor::closedHandCursor(),
                    _ => return,
                };
                // Core has already resolved the retained hit. AppKit owns content exit.
                self.addCursorRect_cursor(rect, &cursor);
            });
        }
        #[unsafe(method_id(inputContext))]
        fn editor_input_context(&self) -> Option<Retained<NSTextInputContext>> {
            boundary(|| self.ivars().id.get().and_then(find).and_then(|w| w.input.context()))
        }
        #[unsafe(method(setFrameSize:))]
        fn frame_size(&self, size: NSSize) { boundary(|| {
            // SAFETY: Forward the exact NSView method signature to our superclass.
            unsafe { let _: () = msg_send![super(self), setFrameSize: size]; }
            if !self.ivars().setting_frame.get()
                && let Some(w) = self.ivars().id.get().and_then(find) { resize(&w); }
        }); }
        #[unsafe(method(setFrame:))]
        fn update_frame(&self, frame: NSRect) { boundary(|| {
            // AppKit can resize the canvas as a child view by setting its entire frame.
            let previous_size = self.bounds().size;
            let nested = self.ivars().setting_frame.replace(true);
            // SAFETY: Forward the exact NSView method signature to our superclass.
            unsafe { let _: () = msg_send![super(self), setFrame: frame]; }
            self.ivars().setting_frame.set(nested);
            if !nested && previous_size != self.bounds().size
                && let Some(w) = self.ivars().id.get().and_then(find) { resize(&w); }
        }); }
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing(&self) { boundary(|| {
            if let Some(w) = self.ivars().id.get().and_then(find) {
                super::resize::display_geometry_changed(&w);
            }
        }); }
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn changed_appearance(&self) { boundary(|| {
            // SAFETY: Forward this NSView override to the exact superclass method.
            unsafe { let _: () = msg_send![super(self), viewDidChangeEffectiveAppearance]; }
            if let Some(w) = self.ivars().id.get().and_then(find) { w.refresh_preferences(); }
        }); }
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) { boundary(|| {
            if let Some(w) = self.ivars().id.get().and_then(find) {
                let wants_frames = w.shared.lock().is_ok_and(|q| q.wants_frames());
                if w.is_closed() || !w.is_exposed() || w.service_metal_link(wants_frames) {
                    link.setPaused(true);
                    return;
                }
                let interval = seconds(link.duration()); if !interval.is_zero() { w.interval.set(interval); }
                let target = seconds(link.targetTimestamp()); w.target.set(target);
                w.shared.frames.fetch_add(1, Ordering::Relaxed);
                deliver(&w, target);
            } else { link.setPaused(true); }
        }); }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, event: &NSEvent) { boundary(|| self.pointer(event, None)); }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, event: &NSEvent) { boundary(|| self.pointer(event, None)); }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, event: &NSEvent) { boundary(|| {
            if let Some(w) = self.ivars().id.get().and_then(find) {
                w.route_input(WindowEvent::PointerLeft { timestamp: seconds(event.timestamp()) });
            }
        }); }
        #[unsafe(method(cancelOperation:))]
        fn interrupted(&self, _: Option<&objc2::runtime::AnyObject>) { boundary(|| {
            self.ivars().drag_source.invalidate_gesture();
            if let Some(w) = self.ivars().id.get().and_then(find) {
                w.route_input(WindowEvent::PointerInterrupted { timestamp: native_time() });
            }
        }); }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, event: &NSEvent) { boundary(|| self.pointer(event, None)); }
        #[unsafe(method(rightMouseDragged:))]
        fn right_dragged(&self, event: &NSEvent) { boundary(|| self.pointer(event, None)); }
        #[unsafe(method(otherMouseDragged:))]
        fn other_dragged(&self, event: &NSEvent) { boundary(|| self.pointer(event, None)); }
        #[unsafe(method(mouseDown:))]
        fn down(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(true))); }
        #[unsafe(method(mouseUp:))]
        fn up(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(false))); }
        #[unsafe(method(rightMouseDown:))]
        fn right_down(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(true))); }
        #[unsafe(method(rightMouseUp:))]
        fn right_up(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(false))); }
        #[unsafe(method(otherMouseDown:))]
        fn other_down(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(true))); }
        #[unsafe(method(otherMouseUp:))]
        fn other_up(&self, event: &NSEvent) { boundary(|| self.pointer(event, Some(false))); }
        // Shift has no keyDown event. A flagsChanged event carries no character data.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            boundary(|| {
                if let Some(w) = self.ivars().id.get().and_then(find)
                    && let Some(input) = super::keyboard::shift_transition(event) {
                    w.route_input(input);
                }
            });
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) { boundary(|| self.key(event, true)); }
        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) { boundary(|| self.key(event, false)); }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, event: &NSEvent) { boundary(|| self.scroll(event)); }
        #[unsafe(method(undo:))]
        fn undo_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::Undo));
        }
        #[unsafe(method(redo:))]
        fn redo_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::Redo));
        }
        #[unsafe(method(cut:))]
        fn cut_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::Cut));
        }
        #[unsafe(method(copy:))]
        fn copy_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::Copy));
        }
        #[unsafe(method(paste:))]
        fn paste_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::Paste));
        }
        #[unsafe(method(selectAll:))]
        fn select_all_action(&self, _: Option<&AnyObject>) {
            boundary(|| self.dispatch_edit_action(EditAction::SelectAll));
        }
    }
);
impl ContentView {
    fn dispatch_edit_action(&self, action: EditAction) {
        if let Some(w) = self.ivars().id.get().and_then(find) {
            w.route_input(WindowEvent::EditAction {
                action,
                timestamp: native_time(),
            });
        }
    }

    fn drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        self.ivars()
            .id
            .get()
            .and_then(find)
            .map_or(NSDragOperation::None, |w| w.drop_operation(sender))
    }

    fn pointer(&self, event: &NSEvent, pressed: Option<bool>) {
        if let Some(w) = self.ivars().id.get().and_then(find) {
            let title_drag = event.r#type() == NSEventType::LeftMouseDown
                && w.chrome.title_bar_contains(&w, event.locationInWindow());
            if self.ivars().drag_source.observe(event, title_drag) {
                if title_drag {
                    w.window.performWindowDragWithEvent(event);
                }
                return;
            }
            let p = self.convertPoint_fromView(event.locationInWindow(), None);
            let position = Point::new(p.x, p.y);
            let timestamp = seconds(event.timestamp());
            #[cfg(feature = "diagnostics")]
            let receipt = w
                .shared
                .lock()
                .ok()
                .and_then(|mut q| q.input_receipts.remove(&event.eventNumber()));
            let event = if let Some(pressed) = pressed {
                WindowEvent::PointerButton {
                    button: button(event.buttonNumber()),
                    pressed,
                    position,
                    timestamp,
                }
            } else {
                WindowEvent::PointerMoved {
                    position,
                    timestamp,
                }
            };
            w.route_input(event);
            #[cfg(feature = "diagnostics")]
            if let Some(receipt) = receipt {
                // AppKit's queue can quantize NSEvent's floating-point timestamp
                // again. Acknowledge the exact capture value delivered to core.
                // Capacity one prevents this main-thread callback from blocking.
                let _ = receipt.send(Some(timestamp));
            }
        }
    }
    fn key(&self, event: &NSEvent, pressed: bool) {
        if let Some(w) = self.ivars().id.get().and_then(find) {
            w.route_key(event, pressed);
        }
    }
    fn scroll(&self, event: &NSEvent) {
        if let Some(w) = self.ivars().id.get().and_then(find) {
            let position = self.convertPoint_fromView(event.locationInWindow(), None);
            let line_height = if event.hasPreciseScrollingDeltas() {
                1.0
            } else {
                16.0
            };
            // AppKit's deltas move the content, while the port reports viewport movement.
            let delta_x = -event.scrollingDeltaX() * line_height;
            let delta_y = -event.scrollingDeltaY() * line_height;
            if [position.x, position.y, delta_x, delta_y]
                .into_iter()
                .all(f64::is_finite)
            {
                let position = Point::new(position.x, position.y);
                let timestamp = seconds(event.timestamp());
                let input = match scroll_phase(event.phase(), event.momentumPhase()) {
                    Some(phase) => WindowEvent::Scroll {
                        position,
                        delta_x,
                        delta_y,
                        phase,
                        timestamp,
                    },
                    None => WindowEvent::Wheel {
                        position,
                        delta_x,
                        delta_y,
                        timestamp,
                    },
                };
                w.route_input(input);
            }
        }
    }
}

fn scroll_phase(direct: NSEventPhase, momentum: NSEventPhase) -> Option<ScrollPhase> {
    if momentum.intersects(NSEventPhase::Ended | NSEventPhase::Cancelled) {
        Some(ScrollPhase::MomentumEnd)
    } else if momentum.contains(NSEventPhase::Began) {
        Some(ScrollPhase::MomentumBegin)
    } else if !momentum.is_empty() {
        Some(ScrollPhase::MomentumUpdate)
    } else if direct.intersects(NSEventPhase::Cancelled | NSEventPhase::MayBegin) {
        Some(ScrollPhase::Cancel)
    } else if direct.contains(NSEventPhase::Ended) {
        Some(ScrollPhase::End)
    } else if direct.contains(NSEventPhase::Began) {
        Some(ScrollPhase::Begin(ScrollMomentum::Native))
    } else if !direct.is_empty() {
        Some(ScrollPhase::Update)
    } else {
        None
    }
}
pub(super) fn button(code: isize) -> PointerButton {
    match code {
        0 => PointerButton::Primary,
        1 => PointerButton::Secondary,
        2 => PointerButton::Middle,
        n => PointerButton::Other(u16::try_from(n).unwrap_or(u16::MAX)),
    }
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod scroll_tests;
