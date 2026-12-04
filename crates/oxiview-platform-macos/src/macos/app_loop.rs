//! Runs AppKit on the main thread and services its window registry. Resize-only
//! and reentrant turns can service windows while the outer turn owns dispatch.

use super::{
    MacOsControl, MacOsPlatform, PlatformOptions, capabilities, failure, menu, native_time,
    native_window::Native,
    preferences,
    resize::{deliver, next_slot, resize},
    run_source::{RunSource, source},
    startup_ordering, window_creation,
};
use objc2::{DefinedClass, MainThreadOnly, rc::autoreleasepool};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSEvent};
use objc2_foundation::{MainThreadMarker, NSPoint};
use oxiview_platform::{
    Capabilities, CreatedWindow, Error, EventLoopContext, EventLoopDispatcher, EventLoopQueue,
    Platform, WindowAttributes, WindowId,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

thread_local! {
    pub(super) static WINDOWS: RefCell<Vec<Rc<Native>>> = const { RefCell::new(Vec::new()) };
    pub(super) static RESIZE_DEPTH: Cell<usize> = const { Cell::new(0) };
    static MAIN_CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
    static DISPATCHING: Cell<bool> = const { Cell::new(false) };
}

struct DispatchContext(Option<Context>);

impl Drop for DispatchContext {
    fn drop(&mut self) {
        MAIN_CONTEXT.with(|slot| slot.replace(self.0.take()));
        DISPATCHING.set(false);
    }
}

fn service_dispatch() -> bool {
    if RESIZE_DEPTH.get() != 0 || DISPATCHING.get() {
        return false;
    }
    // AppKit can reenter service while an operation owns the context. Nested
    // calls can service window commands without borrowing or dispatching it.
    let mut dispatch = DispatchContext(MAIN_CONTEXT.with(|slot| slot.take()));
    DISPATCHING.set(true);
    let Some(context) = &mut dispatch.0 else {
        return false;
    };
    if dispatch_pending(context, |context| &context.dispatch) {
        // Reentrant run loops may have consumed a signal for the next batch.
        context.source.signal();
    }
    true
}

pub(super) fn dispatch_pending<C: EventLoopContext>(
    context: &mut C,
    queue: impl Fn(&C) -> &EventLoopQueue,
) -> bool {
    let pending = queue(context).take_pending();
    let serviced = !pending.is_empty();
    for operation in pending {
        if !queue(context).is_open() {
            break;
        }
        operation(context);
    }
    serviced
}

pub(super) fn natives() -> Vec<Rc<Native>> {
    WINDOWS.with(|w| w.borrow().clone())
}
pub(super) fn find(id: WindowId) -> Option<Rc<Native>> {
    natives().into_iter().find(|w| w.shared.id == id)
}
pub(super) fn service() {
    let can_dispatch = service_dispatch();
    let windows = natives();
    for window in &windows {
        service_window(window);
    }
    if !can_dispatch {
        return;
    }
    for w in natives() {
        if w.begin_initial_resize() {
            // Sample any change before publishing the initial resize.
            w.refresh_preferences();
            resize(&w);
        }
    }
    if WINDOWS.with(|windows| windows.borrow().is_empty())
        && MAIN_CONTEXT.with(|slot| {
            slot.try_borrow().is_ok_and(|slot| {
                slot.as_ref()
                    .is_some_and(|context| context.dispatch.close_if_idle())
            })
        })
    {
        // Stop is observed after this source returns; a posted event wakes AppKit's
        // nextEvent wait without polling or an idle timer.
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            if !app.isRunning() {
                return;
            }
            app.stop(None);
            // SAFETY: Application-defined events carry no native pointers, use
            // documented scalar fields, and are posted only on the main thread.
            let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(objc2_app_kit::NSEventType::ApplicationDefined, NSPoint::new(0.0,0.0), objc2_app_kit::NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0);
            if let Some(event) = event {
                app.postEvent_atStart(&event, true);
            }
        }
    }
}
fn service_window(w: &Native) {
    let _batch =
        tracing::debug_span!("platform.event_batch", window_id = w.shared.id.as_u64()).entered();
    let (close, endpoint, frame, continuous, pause_metal, editor_work) = match w.shared.lock() {
        Ok(mut q) => (
            q.close_requested(),
            q.endpoint_attached(),
            q.frame,
            q.policy.is_continuous(),
            q.policy_change.take() == Some(oxiview_platform::FramePolicy::OnDemand),
            !q.platform_flushes.is_empty(),
        ),
        Err(_) => std::process::abort(),
    };
    if !close && endpoint && !w.is_closed() {
        w.service_underlay();
    }
    if !w.is_closed() && RESIZE_DEPTH.get() == 0 && (editor_work || w.input.has_pending()) {
        w.flush_editor_commands();
    }
    #[cfg(feature = "diagnostics")]
    post_diagnostic_input(w);
    if close && w.begin_close() {
        w.destroy_surface();
        w.input.close();
        w.view.ivars().drag_source.close();
        w.panels.close();
        // Hide first; keep the content view attached until endpoint teardown.
        w.window.orderOut(None);
        menu::refresh(w.view.mtm());
    }
    if w.is_closed() && !endpoint {
        let removed = WINDOWS.with(|windows| {
            let mut windows = windows.borrow_mut();
            let index = windows
                .iter()
                .position(|native| native.shared.id == w.shared.id)?;
            Some(windows.remove(index))
        });
        if removed.is_some() {
            w.retire();
        }
    } else if !w.is_closed() {
        #[cfg(feature = "diagnostics")]
        if w.shared
            .lock()
            .is_ok_and(|mut q| std::mem::take(&mut q.fullscreen))
        {
            w.window.toggleFullScreen(None);
        }
        if pause_metal && !frame && !continuous {
            w.pause_metal_link();
        }
        if w.service_metal_link(frame || continuous) {
            return;
        }
        if continuous {
            w.link.setPaused(!w.is_exposed());
        } else if frame && w.is_exposed() {
            let slot = next_slot(w, native_time());
            if w.target.get() != Duration::ZERO {
                deliver(w, slot);
            } else {
                w.link.setPaused(false);
            }
        } else {
            w.link.setPaused(true);
        }
    }
}

#[cfg(feature = "diagnostics")]
fn post_diagnostic_input(w: &Native) {
    let commands = match w.shared.lock() {
        Ok(mut q) => std::mem::take(&mut q.input_check),
        Err(_) => std::process::abort(),
    };
    for command in commands {
        let point = w.view.convertPoint_toView(
            NSPoint::new(command.position.x(), command.position.y()),
            None,
        );
        // A real NSEvent goes through AppKit's event queue and the
        // view callback, exercising capture time and coordinate mapping.
        let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                objc2_app_kit::NSEventType::MouseMoved, point,
                objc2_app_kit::NSEventModifierFlags::empty(), command.capture.as_secs_f64(),
                w.window.windowNumber(), None, command.number, 0, 0.0);
        if let Some(event) = event {
            match w.shared.lock() {
                Ok(mut q) => {
                    q.input_receipts.insert(command.number, command.delivered);
                }
                Err(_) => std::process::abort(),
            }
            NSApplication::sharedApplication(w.view.mtm()).postEvent_atStart(&event, false);
        } else {
            let _ = command.delivered.send(None);
        }
    }
}

pub(super) struct Context {
    pub(super) options: PlatformOptions,
    pub(super) control: MacOsControl,
    pub(super) mtm: MainThreadMarker,
    pub(super) source: Arc<RunSource>,
    dispatch: EventLoopQueue,
    next_window_id: u64,
    exiting: bool,
}
impl EventLoopContext for Context {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
    fn dispatcher(&self) -> Result<EventLoopDispatcher, Error> {
        Ok(self.dispatch.dispatcher())
    }
    fn create_window(&mut self, attributes: WindowAttributes) -> Result<CreatedWindow, Error> {
        if self.exiting {
            return Err(failure("event loop exiting"));
        }
        let rect = window_creation::validated_rect(&attributes)?;
        let id = WindowId::new(self.next_window_id);
        self.next_window_id = self
            .next_window_id
            .checked_add(1)
            .ok_or_else(|| failure("window identities exhausted"))?;
        window_creation::create(self, attributes, rect, id)
    }
    fn request_exit(&mut self) -> Result<(), Error> {
        self.exiting = true;
        self.dispatch.close();
        for w in natives() {
            w.shared.close()?;
        }
        service();
        Ok(())
    }
}
impl Platform for MacOsPlatform {
    fn run(
        self,
        initialize: impl FnOnce(&mut dyn EventLoopContext) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mtm = MainThreadMarker::new().ok_or(Error::MainThreadRequired)?;
        if !objc2::available!(macos = 14.0) {
            return Err(failure("macOS 14 or later is required"));
        }
        if DISPATCHING.get()
            || MAIN_CONTEXT.with(|slot| slot.borrow().is_some())
            || !natives().is_empty()
        {
            return Err(failure("AppKit event loop already running"));
        }
        autoreleasepool(|_| {
            let app = NSApplication::sharedApplication(mtm);
            // AppKit can install a default menu during launch. Capture any
            // menu supplied by the caller before AppKit performs that setup.
            let host_menu = app.mainMenu();
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
            app.finishLaunching();
            let _preference_observers = preferences::observe(mtm);
            let source = source()?;
            let notify = source.clone();
            let mut context = Context {
                options: self.options,
                control: self.control,
                mtm,
                source,
                dispatch: EventLoopQueue::new(move || notify.signal()),
                next_window_id: 1,
                exiting: false,
            };
            let active_dispatch = context
                .control
                .register_dispatcher(context.dispatch.dispatcher())?;
            menu::install(&app, host_menu);
            let result = initialize(&mut context);
            if result.is_err() {
                context.request_exit()?;
            }
            let initial_windows = natives().iter().map(|window| window.shared.id).collect();
            MAIN_CONTEXT.with(|slot| slot.replace(Some(context)));
            service();
            let ordering = startup_ordering::InitialOrdering::observe(&app, initial_windows);
            #[expect(
                deprecated,
                reason = "Preserve activation behavior on the supported macOS versions."
            )]
            app.activateIgnoringOtherApps(true);
            if let Some(ordering) = &ordering {
                ordering.if_already_active(&app);
            }
            if !natives().is_empty()
                || MAIN_CONTEXT.with(|slot| {
                    slot.borrow()
                        .as_ref()
                        .is_some_and(|context| context.dispatch.is_open())
                })
            {
                app.run();
            }
            MAIN_CONTEXT.with(|slot| slot.take());
            drop(ordering);
            drop(active_dispatch);
            menu::restore_original(&app);
            // Drop outside the registry borrow because AppKit teardown can reenter.
            drop(WINDOWS.with(|w| std::mem::take(&mut *w.borrow_mut())));
            result
        })
    }
}
