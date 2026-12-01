//! Orders startup windows after AppKit activation on the main thread. Deferred
//! callbacks resolve windows by identity and skip windows already closing.

use super::{Native, boundary, find};
use block2::RcBlock;
use objc2::{MainThreadOnly, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSApplication, NSApplicationDidBecomeActiveNotification, NSWindowOrderingMode,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue,
};
use oxiview_platform::WindowId;
use std::{cell::RefCell, ptr::NonNull, rc::Rc};

pub(super) struct InitialOrdering {
    center: Retained<NSNotificationCenter>,
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    pending: Rc<RefCell<Option<Vec<WindowId>>>>,
}

impl InitialOrdering {
    pub(super) fn observe(app: &NSApplication, windows: Vec<WindowId>) -> Option<Self> {
        if windows.len() < 2 {
            return None;
        }
        let center = NSNotificationCenter::defaultCenter();
        let pending = Rc::new(RefCell::new(Some(windows)));
        let order = pending.clone();
        let handler = RcBlock::new(move |_: NonNull<NSNotification>| {
            boundary(|| {
                if let Some(mtm) = MainThreadMarker::new() {
                    order_once(&NSApplication::sharedApplication(mtm), &order);
                }
            });
        });
        // SAFETY: AppKit's notification name is static. The center copies the
        // block and delivers on the main queue, where its state is also dropped.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationDidBecomeActiveNotification),
                Some(app),
                Some(&NSOperationQueue::mainQueue()),
                &handler,
            )
        };
        Some(Self {
            center,
            observer,
            pending,
        })
    }

    pub(super) fn if_already_active(&self, app: &NSApplication) {
        order_once(app, &self.pending);
    }
}

impl Drop for InitialOrdering {
    fn drop(&mut self) {
        // SAFETY: This observer token belongs to this center. Removal is on the main thread.
        unsafe {
            self.center.removeObserver(self.observer.as_ref());
        }
    }
}

fn order_once(app: &NSApplication, pending: &RefCell<Option<Vec<WindowId>>>) {
    if !app.isActive() || app.isHidden() {
        return;
    }
    let Some(ids) = pending.take() else {
        return;
    };
    let windows: Vec<_> = ids
        .into_iter()
        .filter_map(find)
        .filter(|window| eligible(window))
        .collect();
    if windows.len() < 2 {
        return;
    }
    let key = app.keyWindow();
    if let Some(key) = key.as_deref()
        && !windows
            .iter()
            .any(|window| std::ptr::eq(key, &*window.window))
    {
        // A host window or sheet can own focus when AppKit activates the app.
        for window in &windows {
            if eligible(window) {
                window
                    .window
                    .orderWindow_relativeTo(NSWindowOrderingMode::Below, key.windowNumber());
            }
        }
        return;
    }
    for window in &windows {
        if eligible(window) && !window.window.isKeyWindow() {
            window.window.orderFront(None);
        }
    }
    if let Some(key) = key {
        if windows
            .iter()
            .any(|window| std::ptr::eq(&*key, &*window.window) && eligible(window))
        {
            key.orderFront(None);
        }
    } else if let Some(last) = windows.iter().rfind(|window| eligible(window)) {
        last.window.makeKeyAndOrderFront(None);
    }
}

pub(super) fn can_order_window(window: &Native) -> bool {
    !window.is_closed()
        && window
            .shared
            .lock()
            .is_ok_and(|q| q.is_live() && !q.close_requested())
        && window.window.isVisible()
        && !window.window.isMiniaturized()
        && !NSApplication::sharedApplication(window.view.mtm()).isHidden()
}

fn eligible(window: &Native) -> bool {
    can_order_window(window) && window.window.isOnActiveSpace()
}
