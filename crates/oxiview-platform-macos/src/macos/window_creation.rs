//! Constructs and registers native windows on the main thread. The content view
//! receives its hosting layer before AppKit can make or replace a backing layer.

#[cfg(feature = "diagnostics")]
use super::failure;
use super::{
    app_loop::{Context, WINDOWS},
    chrome,
    content_view::{ContentView, ViewState},
    desktop_services,
    endpoint::{Endpoint, Main, Queue, Shared},
    input_dispatch, menu,
    metal_frames::MetalFrames,
    native_time,
    native_window::{Native, NativeLifecycle},
    natives, preferences, presentation_probe,
    run_source::resize_mode,
    window_delegate::{Delegate, DelegateState},
    window_placement,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, msg_send, rc::Retained, runtime::ProtocolObject, sel,
};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSScreen, NSTrackingArea, NSTrackingAreaOptions,
    NSViewLayerContentsRedrawPolicy, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSRunLoop, NSSize, NSString};
use objc2_quartz_core::{CADisplayLink, CAMetalLayer, CATransaction};
use oxiview_base::NativeFrameSource;
use oxiview_platform::{CreatedWindow, Error, WindowAttributes, WindowId};
#[cfg(feature = "presentation-diagnostics")]
use std::sync::atomic::Ordering;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Condvar, Mutex},
    time::Duration,
};

fn place_window(window: &NSWindow, id: WindowId, mtm: MainThreadMarker) {
    let siblings: Vec<_> = natives()
        .into_iter()
        .filter(|native| {
            native.shared.id != id
                && !native.is_closed()
                && native.window.isVisible()
                && !native.window.isMiniaturized()
        })
        .collect();
    if siblings.is_empty() {
        window.center();
        return;
    }
    let screen = NSApplication::sharedApplication(mtm)
        .keyWindow()
        .and_then(|key| key.screen())
        // During launch a window can already be ordered without becoming key.
        .or_else(|| {
            siblings
                .iter()
                .rev()
                .find_map(|native| native.window.screen())
        })
        .or_else(|| NSScreen::mainScreen(mtm));
    if let Some(screen) = screen {
        let screen_frame = screen.frame();
        let frames: Vec<_> = siblings
            .into_iter()
            .filter(|native| {
                native
                    .window
                    .screen()
                    .is_some_and(|screen| screen.frame() == screen_frame)
            })
            .map(|native| native.window.frame())
            .collect();
        if !frames.is_empty()
            && let Some(origin) = window_placement::cascaded_origin(
                screen.visibleFrame(),
                window.frame().size,
                &frames,
            )
        {
            window.setFrameOrigin(origin);
            return;
        }
    }
    window.center();
}

pub(super) fn validated_rect(attributes: &WindowAttributes) -> Result<NSRect, Error> {
    let size = attributes.logical_size;
    if attributes.title.contains('\0')
        || !size.width().is_finite()
        || !size.height().is_finite()
        || size.width() <= 0.0
        || size.height() <= 0.0
        || size.width() > f64::from(u32::MAX)
        || size.height() > f64::from(u32::MAX)
        || attributes.resize_timeout.is_zero()
        || native_time()
            .checked_add(attributes.resize_timeout)
            .is_none()
    {
        return Err(Error::InvalidWindowAttributes(
            "invalid title, size, or resize timeout".into(),
        ));
    }
    Ok(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(size.width(), size.height()),
    ))
}
pub(super) fn create(
    context: &Context,
    attributes: WindowAttributes,
    rect: NSRect,
    id: WindowId,
) -> Result<CreatedWindow, Error> {
    let window = allocate_window(context, rect)?;
    let view = content_view(context.mtm, rect);
    let feedback = Arc::new(presentation_probe::Feedback::default());
    #[cfg(feature = "presentation-diagnostics")]
    feedback.diagnostics.store(
        context.options.diagnostics.presentation_diagnostics,
        Ordering::Relaxed,
    );
    let (layer, handle) = presentation_probe::layer(feedback.clone())?;
    let underlay = super::underlay::Host::new(context.mtm, &feedback)?;
    let underlay_handle = underlay.handle.clone();
    let chrome = host_layer(&window, &view, &layer, rect, underlay);
    window.setAcceptsMouseMovedEvents(true);
    window.setTitle(&NSString::from_str(&attributes.title));
    let shared = Arc::new(Shared {
        geometry: Default::default(),
        frames: context.control.frames.clone(),
        feedback,
        metal: context
            .options
            .drawables
            .metal_drawables
            .then(|| MetalFrames::new(context.options.drawables.metal_telemetry)),
        id,
        source: context.source.clone(),
        changed: Condvar::new(),
        queue: Mutex::new(Queue::new()),
    });
    context
        .control
        .register(&shared, context.options.drawables.metal_telemetry)?;
    view.ivars().id.set(Some(id));
    let (delegate, link) = install_callbacks(context.mtm, id, &window, &view);
    let initial_preferences = preferences::snapshot(&view);
    let native = Rc::new(Native {
        window,
        view,
        _delegate: delegate,
        layer,
        link,
        metal_link: RefCell::new(None),
        metal_idle: Cell::new(0),
        resizing: Cell::new(false),
        transitioning: Cell::new(false),
        shared: shared.clone(),
        timeout: attributes.resize_timeout,
        sequence: Cell::new(0),
        scale: Cell::new(1.0),
        preferences: Cell::new(initial_preferences),
        lifecycle: Cell::new(NativeLifecycle::AwaitingInitialResize),
        interval: Cell::new(Duration::from_nanos(16_666_667)),
        target: Cell::new(Duration::ZERO),
        used_slot: Cell::new(Duration::ZERO),
        input: input_dispatch::Dispatch::default(),
        panels: desktop_services::Panels::default(),
        menu: RefCell::new(menu::WindowMenu::default()),
        drop_acceptance: Cell::default(),
        chrome,
        control: context.control.clone(),
        handle: handle.clone(),
    });
    WINDOWS.with(|w| w.borrow_mut().push(native.clone()));
    #[cfg(not(feature = "diagnostics"))]
    place_window(&native.window, id, context.mtm);
    #[cfg(feature = "diagnostics")]
    if !context.options.diagnostics.primary_display {
        place_window(&native.window, id, context.mtm);
    }
    native.window.makeKeyAndOrderFront(None);
    native.window.makeFirstResponder(Some(&native.view));
    #[cfg(feature = "presentation-diagnostics")]
    native.record_key_exposure();
    let source: Arc<dyn NativeFrameSource> =
        Arc::new(super::underlay::Frames::new(&shared, handle.clone()));
    let handle = handle.with_frame_source(source);
    Ok(CreatedWindow {
        main: Box::new(Main {
            shared: shared.clone(),
            _affinity: std::marker::PhantomData,
        }),
        endpoint: Box::new(Endpoint {
            shared,
            handle,
            underlay_handle,
            dispatched_frame: None,
            terminal: false,
            initial_preferences,
            completed_input: None,
        }),
    })
}

fn allocate_window(context: &Context, rect: NSRect) -> Result<Retained<NSWindow>, Error> {
    // SAFETY: Main-thread allocation, validated finite rect, correct initializer;
    // close-time release is disabled because Retained owns the window.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(context.mtm),
            rect,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Resizable
                | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: Retained owns the window; no NSWindowController manages it.
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    #[cfg(feature = "diagnostics")]
    if context.options.diagnostics.primary_display {
        // The first NSScreen is the primary display. mainScreen follows
        // keyboard focus and can put successive benchmark windows on a
        // different monitor with an incompatible refresh interval.
        let screen = objc2_app_kit::NSScreen::screens(context.mtm)
            .firstObject()
            .ok_or_else(|| failure("native diagnostics require a primary display"))?;
        let visible = screen.visibleFrame();
        let frame = window.frame();
        window.setFrameOrigin(NSPoint::new(
            visible.origin.x + (visible.size.width - frame.size.width) * 0.5,
            visible.origin.y + (visible.size.height - frame.size.height) * 0.5,
        ));
        tracing::info!(
            display = %screen.localizedName(),
            maximum_hz = screen.maximumFramesPerSecond(),
            "native diagnostics selected the primary display"
        );
    }
    Ok(window)
}

fn content_view(mtm: MainThreadMarker, rect: NSRect) -> Retained<ContentView> {
    let view = ContentView::alloc(mtm).set_ivars(ViewState::default());
    // SAFETY: Correct NSView initializer and finite frame for a fresh allocation.
    let view: Retained<ContentView> = unsafe { msg_send![super(view), initWithFrame: rect] };
    // SAFETY: The main-thread ContentView implements the exact mouse-entered
    // and mouse-exited selectors, is retained for the view's lifetime, and no
    // userInfo pointer is supplied. NSView retains the added tracking area.
    let tracking = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            rect,
            NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect
                | NSTrackingAreaOptions::EnabledDuringMouseDrag,
            Some(&view),
            None,
        )
    };
    view.addTrackingArea(&tracking);
    view
}

fn host_layer(
    window: &NSWindow,
    view: &ContentView,
    layer: &CAMetalLayer,
    rect: NSRect,
    underlay: super::underlay::Host,
) -> chrome::Chrome {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    layer.setOpaque(false);
    // Layer-hosting: supply the layer before wantsLayer, so AppKit never
    // replaces it. Never stretch cached content; resize paints physical pixels.
    view.setLayer(Some(layer));
    view.setWantsLayer(true);
    view.setLayerContentsPlacement(objc2_app_kit::NSViewLayerContentsPlacement::TopLeft);
    view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::DuringViewResize);
    layer.setFrame(rect);
    // SAFETY: QuartzCore's constant gravity string is process-lifetime, and
    // this layer is still confined to its constructing main thread.
    unsafe {
        layer.setContentsGravity(objc2_quartz_core::kCAGravityTopLeft);
    }
    layer.setContentsScale(window.backingScaleFactor());
    // The window thread has no run loop to commit implicit CA transactions.
    // Only interactive live-resize transactions temporarily enable this flag.
    layer.setPresentsWithTransaction(false);
    let chrome = chrome::Chrome::attach(window, view, underlay);
    CATransaction::commit();
    chrome
}

fn install_callbacks(
    mtm: MainThreadMarker,
    id: WindowId,
    window: &NSWindow,
    view: &ContentView,
) -> (Retained<Delegate>, Retained<CADisplayLink>) {
    let delegate = Delegate::alloc(mtm).set_ivars(DelegateState {
        id,
        visible: Cell::new(false),
    });
    // SAFETY: NSObject init initializes a fresh delegate allocation.
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // SAFETY: macOS 14 is checked before initialization; target implements tick:
    // with the CADisplayLink argument. Registry retains view until invalidation.
    let link = unsafe { view.displayLinkWithTarget_selector(view, sel!(tick:)) };
    link.setPaused(true);
    // SAFETY: Main run loop, constant NSString modes, link retained by Native.
    unsafe {
        link.addToRunLoop_forMode(
            &NSRunLoop::mainRunLoop(),
            objc2_foundation::NSRunLoopCommonModes,
        );
        link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), resize_mode());
    }
    (delegate, link)
}
