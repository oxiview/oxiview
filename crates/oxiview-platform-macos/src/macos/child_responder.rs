//! Keep native mouse responders and framework Tab traversal in one window input stream.

use super::{Native, boundary, find};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSEvent, NSEventModifierFlags as Flags, NSEventType, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSRect};
use oxiview_platform::{WindowEvent, WindowId};

define_class!(
    // SAFETY: NSWindow supports subclassing and AppKit dispatches sendEvent: on main.
    #[unsafe(super = NSWindow)]
    #[thread_kind = MainThreadOnly]
    #[ivars = WindowId]
    struct ChildWindow;
    impl ChildWindow {
        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            boundary(|| self.dispatch(event));
        }
    }
);

impl ChildWindow {
    fn dispatch(&self, event: &NSEvent) {
        let kind = event.r#type();
        let mouse_down = matches!(
            kind,
            NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown
        );
        if (mouse_down || matches!(kind, NSEventType::KeyDown | NSEventType::KeyUp))
            && let Some(w) = find(*self.ivars()).filter(|w| w.chrome.children.active())
        {
            if mouse_down {
                self.click(&w, event);
                return;
            }
            if route_tab(&w, event) {
                return;
            }
        }
        self.forward(event);
    }

    fn forward(&self, event: &NSEvent) {
        // SAFETY: Forward the original event once to NSWindow's implementation on main.
        unsafe {
            let _: () = msg_send![super(self), sendEvent: event];
        }
    }

    fn click(&self, w: &Native, event: &NSEvent) {
        let children = &w.chrome.children;
        let old = children.responder(w);
        let point = event.locationInWindow();
        let hit = children.hit(point);
        if let Some(id) = old
            && hit.is_none()
            && w.view
                .mouse_inRect(w.view.convertPoint_fromView(point, None), w.view.bounds())
        {
            children.focus(w, None);
            report_focus(w, id, false);
        }
        self.forward(event);
        if let Some(id) = hit
            && !w.is_closed()
        {
            if children.responder(w) != Some(id) {
                children.focus(w, Some(id));
            }
            if old != Some(id) && children.responder(w) == Some(id) {
                report_focus(w, id, true);
            }
        }
    }
}

fn report_focus(w: &Native, id: oxiview_base::NativeViewId, focused: bool) {
    w.shared.geometry.observe_responder(focused.then_some(id));
    w.route_input(WindowEvent::NativeViewFocusChanged { id, focused });
}

fn route_tab(w: &Native, event: &NSEvent) -> bool {
    let pressed = match event.r#type() {
        NSEventType::KeyDown => true,
        NSEventType::KeyUp => false,
        _ => return false,
    };
    if event.keyCode() != 0x30
        || event
            .modifierFlags()
            .intersects(Flags::Command | Flags::Control | Flags::Option)
        || w.chrome.children.responder(w).is_none()
    {
        return false;
    }
    w.route_key(event, pressed);
    true
}

pub(super) fn window(main: MainThreadMarker, id: WindowId, rect: NSRect) -> Retained<NSWindow> {
    let window = ChildWindow::alloc(main).set_ivars(id);
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Resizable
        | NSWindowStyleMask::Miniaturizable;
    // SAFETY: Main-thread allocation with initialized ivars and validated finite geometry,
    // using NSWindow's designated initializer. The caller disables release-on-close.
    let window: Retained<ChildWindow> = unsafe {
        msg_send![super(window), initWithContentRect: rect, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false]
    };
    window.into_super()
}
