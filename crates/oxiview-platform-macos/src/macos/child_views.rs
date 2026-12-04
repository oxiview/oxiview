//! Main-thread child views occupy a clipped plane above the canvas.

use super::Native;
use objc2::{MainThreadOnly, Message, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSView, NSWindowOrderingMode};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use oxiview_base::{NativeViewId, NativeViewLease, Rect};
use oxiview_platform::{NativeChildViewPlacement, NativeChildViews};
use std::{cell::RefCell, sync::Arc};

define_class!(
    // SAFETY: NSView supports main-thread subclassing. Only the coordinate convention changes.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    struct ClipView;
    impl ClipView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }
    }
);

struct Attached {
    view: Retained<NSView>,
    container: Retained<ClipView>,
    lease: Arc<NativeViewLease>,
}

fn rect(r: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(r.origin().x(), r.origin().y()),
        NSSize::new(r.size().width(), r.size().height()),
    )
}

impl Attached {
    fn new(w: &Native, placement: &NativeChildViewPlacement) -> Option<Self> {
        let lease = placement.lease.clone();
        let address = lease.handle().address()?;
        let ptr = std::ptr::with_exposed_provenance::<NSView>(address.get());
        // SAFETY: The exclusive mount retains this initialized NSView through detachment
        // under ADR-0072. All AppKit accesses here run on the owning main thread.
        let view = unsafe { &*ptr }.retain();
        let allocated = ClipView::alloc(w.view.mtm());
        // SAFETY: ClipView inherits NSView's designated initializer and has no ivars.
        let container: Retained<ClipView> =
            unsafe { msg_send![allocated, initWithFrame: NSRect::default()] };
        container.setClipsToBounds(true);
        container.addSubview(&view);
        Some(Self {
            view,
            container,
            lease,
        })
    }
    fn place(&self, w: &Native, p: &NativeChildViewPlacement) {
        let clip = rect(p.clip);
        self.container
            .setFrame(w.view.convertRect_toView(clip, Some(&w.chrome.root)));
        let mut frame = rect(p.frame);
        frame.origin.x -= clip.origin.x;
        frame.origin.y -= clip.origin.y;
        self.view.setFrame(frame);
        self.container.setHidden(!p.visible || clip.is_empty());
    }
    fn id(&self) -> NativeViewId {
        self.lease.handle().id()
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.view.removeFromSuperview();
        self.container.removeFromSuperview();
    }
}

#[derive(Default)]
pub(super) struct Hosts(RefCell<Vec<Attached>>);

impl Hosts {
    pub(super) fn active(&self) -> bool {
        !self.0.borrow().is_empty()
    }

    pub(super) fn responder(&self, w: &Native) -> Option<NativeViewId> {
        let responder = w.window.firstResponder()?;
        let view = responder.downcast_ref::<NSView>()?;
        self.0
            .borrow()
            .iter()
            .find(|v| view.isDescendantOf(&v.view))
            .map(Attached::id)
    }

    pub(super) fn hit(&self, point: NSPoint) -> Option<NativeViewId> {
        self.0
            .borrow()
            .iter()
            .rev()
            .find(|host| {
                !host.container.isHidden()
                    && host.container.mouse_inRect(
                        host.container.convertPoint_fromView(point, None),
                        host.container.bounds(),
                    )
            })
            .map(Attached::id)
    }

    pub(super) fn focus(&self, w: &Native, target: Option<NativeViewId>) {
        let child = self
            .0
            .borrow()
            .iter()
            .find(|h| Some(h.id()) == target && !h.container.isHidden())
            .map(|h| h.view.clone());
        if let Some(view) = child {
            w.window.makeFirstResponder(Some(&view));
            if self.responder(w) == target {
                return;
            }
            // Some system views delegate keyboard input to a descendant control.
            let mut descendants: Vec<_> = view.subviews().iter().collect();
            while let Some(child) = descendants.pop() {
                if child.isHidden() {
                    continue;
                }
                if child.acceptsFirstResponder() && w.window.makeFirstResponder(Some(&child)) {
                    return;
                }
                descendants.extend(child.subviews().iter());
            }
        }
        w.window.makeFirstResponder(Some(&w.view));
    }

    pub(super) fn apply(&self, w: &Native, state: &NativeChildViews) {
        let previous = self.responder(w);
        let mut old = self.0.take();
        let order_changed = old.iter().map(Attached::id).ne(state
            .placements
            .iter()
            .filter(|p| p.lease.handle().address().is_some())
            .map(|p| p.lease.handle().id()));
        let mut ordered = Vec::new();
        for p in &state.placements {
            let host = old
                .iter()
                .position(|h| h.id() == p.lease.handle().id())
                .map(|i| old.swap_remove(i))
                .or_else(|| Attached::new(w, p));
            if let Some(host) = host {
                host.place(w, p);
                ordered.push(host);
            }
        }
        drop(old);
        if order_changed {
            for host in ordered.iter().rev() {
                w.chrome.root.addSubview_positioned_relativeTo(
                    &host.container,
                    NSWindowOrderingMode::Above,
                    Some(&w.view),
                );
            }
        }
        let focused = state.focused.filter(|id| {
            ordered
                .iter()
                .any(|h| h.id() == *id && !h.container.isHidden())
        });
        self.0.replace(ordered);
        if previous != focused || self.responder(w) != focused {
            self.focus(w, focused);
        }
    }

    pub(super) fn detach(&self) {
        drop(self.0.take());
    }
}
