//! Handles window activation, visibility, and fullscreen transitions on the main
//! thread. Delegate callbacks resolve the live window by identity in the registry.

use super::{boundary, find, menu, native_time, resize::resize};
use objc2::{DefinedClass, MainThreadOnly, define_class};
use objc2_app_kit::{NSApplication, NSWindow, NSWindowDelegate};
use objc2_foundation::{NSObject, NSObjectProtocol};
use oxiview_platform::{WindowEvent, WindowId};
use std::{cell::Cell, time::Duration};

pub(super) struct DelegateState {
    pub(super) id: WindowId,
    pub(super) visible: Cell<bool>,
}
define_class!(
    // SAFETY: NSObject subclass with main-thread-only callbacks and owned ivars.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateState]
    pub(super) struct Delegate;
    // SAFETY: NSObjectProtocol adds no additional invariants.
    unsafe impl NSObjectProtocol for Delegate {}
    // SAFETY: Exact NSWindowDelegate signatures, dispatched on AppKit's main thread.
    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                self.activation(true);
            });
        }
        #[unsafe(method(windowDidResignKey:))]
        fn resigned_key(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                self.activation(false);
            });
        }
        #[unsafe(method(windowDidMiniaturize:))]
        fn miniaturized(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                self.visibility();
            });
        }
        #[unsafe(method(windowDidDeminiaturize:))]
        fn deminiaturized(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                self.visibility();
            });
        }
        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn occlusion_changed(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                self.visibility();
            });
        }
        #[unsafe(method(windowDidChangeScreen:))]
        fn changed_screen(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                if let Some(w) = find(self.ivars().id) {
                    w.target.set(Duration::ZERO);
                    w.used_slot.set(Duration::ZERO);
                    w.stop_metal_link();
                    w.shared.feedback.reset();
                    resize(&w);
                    // AppKit can discard drawables while reparenting the layer.
                    // Schedule one normal frame after its transition transaction.
                    w.shared.emit(WindowEvent::RedrawRequested);
                }
            });
        }
        #[unsafe(method(windowDidMove:))]
        fn moved(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                if let Some(w) = find(self.ivars().id) {
                    w.invalidate_text_coordinates();
                }
            });
        }
        #[unsafe(method(windowWillEnterFullScreen:))]
        fn will_enter_fullscreen(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| self.begin_fullscreen());
        }
        #[unsafe(method(windowWillExitFullScreen:))]
        fn will_exit_fullscreen(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| self.begin_fullscreen());
        }
        #[unsafe(method(windowDidFailToEnterFullScreen:))]
        fn failed_to_enter_fullscreen(&self, _: &NSWindow) {
            boundary(|| self.finish_failed_fullscreen());
        }
        #[unsafe(method(windowDidFailToExitFullScreen:))]
        fn failed_to_exit_fullscreen(&self, _: &NSWindow) {
            boundary(|| self.finish_failed_fullscreen());
        }
        #[unsafe(method(windowDidEnterFullScreen:))]
        fn entered_fullscreen(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                if let Some(w) = find(self.ivars().id) {
                    w.transitioning.set(false);
                    resize(&w);
                    // AppKit can discard drawables while reparenting the layer.
                    // Schedule one normal frame after its transition transaction.
                    w.shared.emit(WindowEvent::RedrawRequested);
                }
            });
        }
        #[unsafe(method(windowDidExitFullScreen:))]
        fn exited_fullscreen(&self, _: &objc2_foundation::NSNotification) {
            boundary(|| {
                if let Some(w) = find(self.ivars().id) {
                    w.transitioning.set(false);
                    resize(&w);
                    // AppKit can discard drawables while reparenting the layer.
                    // Schedule one normal frame after its transition transaction.
                    w.shared.emit(WindowEvent::RedrawRequested);
                }
            });
        }
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _: &NSWindow) -> bool {
            boundary(|| {
                if let Some(w) = find(self.ivars().id) {
                    w.route_input(WindowEvent::CloseRequested);
                }
                false
            })
        }
    }
);
impl Delegate {
    fn begin_fullscreen(&self) {
        if let Some(w) = find(self.ivars().id)
            && w.shared.metal.is_some()
        {
            w.transitioning.set(true);
            w.stop_metal_link();
        }
    }

    fn finish_failed_fullscreen(&self) {
        if let Some(w) = find(self.ivars().id)
            && w.shared.metal.is_some()
        {
            w.transitioning.set(false);
            w.shared.emit(WindowEvent::RedrawRequested);
            w.shared.signal();
        }
    }
    fn activation(&self, active: bool) {
        if let Some(w) = find(self.ivars().id) {
            #[cfg(feature = "presentation-diagnostics")]
            w.record_key_exposure();
            if !active {
                w.view.ivars().drag_source.invalidate_gesture();
            }
            menu::refresh(self.mtm());
            w.input_activation(active);
        }
    }

    fn visibility(&self) {
        if let Some(w) = find(self.ivars().id) {
            #[cfg(feature = "presentation-diagnostics")]
            w.record_key_exposure();
            let exposed = w
                .window
                .occlusionState()
                .contains(objc2_app_kit::NSWindowOcclusionState::Visible);
            // Occlusion notifications are only a cue to query true visibility;
            // another window covering this one must not interrupt a drag.
            let visible = w.window.isVisible()
                && !w.window.isMiniaturized()
                && !NSApplication::sharedApplication(self.mtm()).isHidden();
            // Metal also services visibility loss to retire its handoff. The
            // ordinary display link wakes on exposure when frame demand or a
            // continuous policy is active, and pauses on occlusion while continuous.
            if w.shared.metal.is_some()
                || w.shared
                    .lock()
                    .is_ok_and(|q| q.needs_visibility_service(visible, exposed))
            {
                w.shared.signal();
            }
            if self.ivars().visible.replace(visible) != visible {
                w.route_input(WindowEvent::VisibilityChanged {
                    visible,
                    timestamp: native_time(),
                });
            }
            w.request_initial_redraw();
        }
    }
}
