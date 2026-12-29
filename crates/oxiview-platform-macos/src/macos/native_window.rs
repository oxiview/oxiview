//! Owns one window and its AppKit resources on the main thread. The layer and
//! delegate remain retained until retirement detaches the surface and invalidates display links.

use super::{
    MacOsControl, chrome, content_view::ContentView, desktop_services, endpoint::Shared, file_drop,
    input_dispatch, menu, metal_frames, preferences, window_delegate::Delegate,
};
use objc2::{DefinedClass, MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSApplication, NSWindow};
use objc2_foundation::NSMouseInRect;
use objc2_quartz_core::{CADisplayLink, CAMetalLayer, CATransaction};
use oxiview_base::NativeSurfaceHandle;
use oxiview_platform::{PointerCursor, SystemPreferences, WindowEvent};
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NativeLifecycle {
    AwaitingInitialResize,
    AwaitingInitialRedraw,
    Open,
    Closed,
    Retired,
}

pub(super) struct Native {
    pub(super) window: Retained<NSWindow>,
    pub(super) view: Retained<ContentView>,
    pub(super) _delegate: Retained<Delegate>,
    pub(super) layer: Retained<CAMetalLayer>,
    pub(super) link: Retained<CADisplayLink>,
    pub(super) metal_link: RefCell<Option<metal_frames::Link>>,
    pub(super) metal_idle: Cell<u8>,
    pub(super) resizing: Cell<bool>,
    pub(super) transitioning: Cell<bool>,
    pub(super) shared: Arc<Shared>,
    pub(super) timeout: Duration,
    pub(super) sequence: Cell<u64>,
    pub(super) scale: Cell<f64>,
    pub(super) configured_size: Cell<Option<oxiview_platform::PhysicalSize>>,
    pub(super) preferences: Cell<SystemPreferences>,
    pub(super) lifecycle: Cell<NativeLifecycle>,
    pub(super) interval: Cell<Duration>,
    pub(super) target: Cell<Duration>,
    pub(super) used_slot: Cell<Duration>,
    pub(super) input: input_dispatch::Dispatch,
    pub(super) panels: desktop_services::Panels,
    pub(super) menu: RefCell<menu::WindowMenu>,
    pub(super) drop_acceptance: Cell<file_drop::Acceptance>,
    pub(super) chrome: chrome::Chrome,
    pub(super) control: MacOsControl,
    // Keep the weak hosting delegate alive until after AppKit detaches the layer.
    pub(super) handle: NativeSurfaceHandle,
}
impl Native {
    pub(super) fn awaiting_initial_resize(&self) -> bool {
        self.lifecycle.get() == NativeLifecycle::AwaitingInitialResize
    }

    pub(super) fn begin_initial_resize(&self) -> bool {
        if !self.awaiting_initial_resize() {
            return false;
        }
        self.lifecycle.set(NativeLifecycle::AwaitingInitialRedraw);
        true
    }

    pub(super) fn is_closed(&self) -> bool {
        matches!(
            self.lifecycle.get(),
            NativeLifecycle::Closed | NativeLifecycle::Retired
        )
    }

    pub(super) fn begin_close(&self) -> bool {
        if self.is_closed() {
            return false;
        }
        self.lifecycle.set(NativeLifecycle::Closed);
        true
    }

    pub(super) fn cursor_window_active(&self) -> bool {
        !self.is_closed()
            && self.window.isKeyWindow()
            && self.window.isVisible()
            && !self.window.isMiniaturized()
            && !NSApplication::sharedApplication(self.view.mtm()).isHidden()
    }

    pub(super) fn set_pointer_cursor(&self, requested: PointerCursor) {
        let cursor = if requested != PointerCursor::Default && self.cursor_window_active() {
            let point = self
                .view
                .convertPoint_fromView(self.window.mouseLocationOutsideOfEventStream(), None);
            if NSMouseInRect(point, self.view.visibleRect(), self.view.isFlipped()) {
                requested
            } else {
                PointerCursor::Default
            }
        } else {
            PointerCursor::Default
        };
        if self.view.ivars().pointer_cursor.replace(cursor) != cursor {
            self.window.invalidateCursorRectsForView(&self.view);
        }
    }

    pub(super) fn is_exposed(&self) -> bool {
        self.window.isVisible()
            && !self.window.isMiniaturized()
            && self
                .window
                .occlusionState()
                .contains(objc2_app_kit::NSWindowOcclusionState::Visible)
    }

    #[cfg(feature = "presentation-diagnostics")]
    pub(super) fn record_key_exposure(&self) {
        if self.shared.feedback.diagnostics.load(Ordering::Relaxed) {
            self.shared.feedback.key_exposed.store(
                !self.is_closed() && self.window.isKeyWindow() && self.is_exposed(),
                Ordering::Release,
            );
        }
    }

    pub(super) fn request_initial_redraw(&self) {
        // The initial resize synchronizes pixel geometry and can submit before
        // AppKit composites the window. Paint once on the ordinary display
        // clock after AppKit reports real on-screen visibility.
        if self.lifecycle.get() == NativeLifecycle::AwaitingInitialRedraw
            && !self.resizing.get()
            && self.is_exposed()
        {
            self.lifecycle.set(NativeLifecycle::Open);
            self.shared.emit(WindowEvent::RedrawRequested);
        }
    }

    pub(super) fn destroy_surface(&self) {
        self.set_pointer_cursor(PointerCursor::Default);
        #[cfg(feature = "presentation-diagnostics")]
        self.shared
            .feedback
            .key_exposed
            .store(false, Ordering::Release);
        self.handle.invalidate();
        self.chrome.underlay.handle.invalidate();
        self.chrome.children.detach();
        self.shared.geometry.cancel();
        self.stop_metal_link();
        self.link.setPaused(true);
        if let Ok(mut q) = self.shared.lock()
            && q.is_live()
        {
            q.destroy();
            q.frame = false;
            q.wake = false;
            q.resize = None;
            q.events.clear();
            q.platform_flushes.clear();
            #[cfg(feature = "diagnostics")]
            {
                q.input_check.clear();
                q.input_receipts.clear();
            }
            q.events.push_back((WindowEvent::Destroyed, None));
            self.shared.notify_events(&q);
        }
    }

    pub(super) fn retire(&self) {
        if self.lifecycle.replace(NativeLifecycle::Retired) == NativeLifecycle::Retired {
            return;
        }
        self.control.unregister(&self.shared);
        self.link.invalidate();
        self.window.setDelegate(None);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.chrome.children.detach();
        self.window.close();
        self.window.setContentView(None);
        self.chrome.underlay.detach();
        self.view.removeFromSuperview();
        self.view.setWantsLayer(false);
        self.view.setLayer(None);
        CATransaction::commit();
    }

    // Refresh predictions and the actual callback preference together. AppKit
    // may move a paused display link between displays before the next tick.
    pub(super) fn refresh_cadence(&self) -> Option<objc2_quartz_core::CAFrameRateRange> {
        let range = super::resize::frame_rate(self.window.screen()?.maximumFramesPerSecond())?;
        self.interval
            .set(Duration::from_secs_f64(1. / f64::from(range.preferred)));
        self.link.setPreferredFrameRateRange(range);
        Some(range)
    }

    pub(super) fn stop_metal_link(&self) {
        if let Some(frames) = &self.shared.metal {
            frames.detach();
            if self.metal_link.borrow_mut().take().is_some() {
                self.shared.geometry.detach();
            }
            self.shared
                .feedback
                .link_owned
                .store(false, Ordering::Release);
            self.metal_idle.set(0);
        }
    }

    pub(super) fn pause_metal_link(&self) {
        if let Some(link) = self.metal_link.borrow().as_ref() {
            link.link.setPaused(true);
            if let Some(frames) = &self.shared.metal {
                frames.discard_unclaimed();
            }
        }
    }

    pub(super) fn service_metal_link(&self, frame: bool) -> bool {
        let Some(frames) = &self.shared.metal else {
            return false;
        };
        if self.awaiting_initial_resize() || self.resizing.get() || self.transitioning.get() {
            return false;
        }
        if !self.is_exposed() {
            self.stop_metal_link();
            self.link.setPaused(true);
            return true;
        }
        if frame {
            let mut current = self.metal_link.borrow_mut();
            let link = current.get_or_insert_with(|| {
                self.link.setPaused(true);
                self.target.set(Duration::ZERO);
                self.used_slot.set(Duration::ZERO);
                self.shared.feedback.reset();
                self.shared
                    .feedback
                    .link_owned
                    .store(true, Ordering::Release);
                frames.attach();
                metal_frames::Link::new(self)
            });
            self.metal_idle.set(0);
            if link.link.isPaused() {
                link.link.setPaused(false);
            }
        }
        true
    }

    pub(super) fn metal_update(
        &self,
        link: &objc2_quartz_core::CAMetalDisplayLink,
        update: &objc2_quartz_core::CAMetalDisplayLinkUpdate,
    ) {
        let callback = metal_frames::host_time();
        if self.is_closed()
            || self.resizing.get()
            || self.transitioning.get()
            || !self
                .metal_link
                .borrow()
                .as_ref()
                .is_some_and(|source| &*source.link == link)
        {
            return;
        }
        let Some(frames) = &self.shared.metal else {
            return;
        };
        #[cfg(feature = "diagnostics")]
        if let Some(source) = self
            .metal_link
            .borrow()
            .as_ref()
            .and_then(|link| link.observation.as_ref())
        {
            source.record(&self.shared.feedback, update);
        }
        let Ok(mut q) = self.shared.lock() else {
            return;
        };
        if !q.is_live() || q.close_requested() {
            frames.discard_unclaimed();
            link.setPaused(true);
            return;
        }
        if q.wants_frames() {
            self.metal_idle.set(0);
        } else {
            let idle = self.metal_idle.get().saturating_add(1);
            self.metal_idle.set(idle);
            if idle >= 2 {
                frames.discard_unclaimed();
                link.setPaused(true);
                return;
            }
        }
        frames.stage(
            update,
            self.interval.get(),
            callback,
            link.preferredFrameLatency(),
            &self.shared.feedback,
        );
        self.shared.deliver_metal(&mut q);
    }

    pub(super) fn refresh_preferences(&self) {
        if !self.is_closed() {
            let preferences = preferences::snapshot(&self.view);
            if self.preferences.replace(preferences) != preferences {
                self.shared
                    .emit(WindowEvent::PreferencesChanged { preferences });
            }
        }
    }
}
impl Drop for Native {
    fn drop(&mut self) {
        // An externally stopped AppKit loop can leave an endpoint alive.
        if self.lifecycle.get() != NativeLifecycle::Retired {
            self.destroy_surface();
            self.input.close();
            self.panels.close();
            self.retire();
        }
    }
}
