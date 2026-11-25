use super::desktop_services::{clipboard_on, rich_clipboard_on};
use super::{MacOsPlatform, Native, boundary, drag_source, failure, find, native_time, physical};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSEvent, NSEventModifierFlags, NSEventType, NSOpenPanel,
    NSPasteboard, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectView,
    NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSPoint, NSSize, NSString, NSTimer,
};
use oxiview_base::{Point, Rect, Size};
use oxiview_platform::{
    ClipboardContents, ClipboardRequest, ClipboardResponse, DesktopCapabilities, DesktopCommand,
    DesktopError, DesktopEvent, DesktopRequest, DesktopResponse, DropAcceptance, DropPayload,
    Error, Menu, MenuItem, MenuItemId, OpenPanelKind, Platform, PlatformCommand, PointerButton,
    RequestId, TitleBarStyle, WindowAttributes, WindowChrome, WindowEndpoint, WindowEvent,
    WindowId, WindowMaterial,
};
use std::{cell::Cell, ptr::NonNull, sync::mpsc, thread, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(5);
const ITEM: MenuItemId = MenuItemId(42);
const POINT: Point = Point::new(140.0, 75.0);
const LABELS: [&str; 2] = ["Probe A", "Probe B"];
const PANELS: [(u64, OpenPanelKind); 2] = [
    (6, OpenPanelKind::Folder),
    (7, OpenPanelKind::MultipleFiles),
];
const AFTER_QUIT: u64 = 8;

#[derive(Clone, Copy)]
enum Playback {
    Menu(usize),
    Panel(usize),
    Quit,
}

/// Runs the unattended M9 AppKit desktop probe on the process main thread.
/// Opens two windows for up to five seconds and uses a private pasteboard.
pub fn diagnostic_m9_desktop_probe() -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::MainThreadRequired)?;
    let (playback_tx, playback_rx) = mpsc::channel();
    let (native_tx, native_rx) = mpsc::channel();
    let mut timer = None;
    let mut worker = None;
    let result = MacOsPlatform::default().run(|context| {
        let create = |context: &mut dyn oxiview_platform::EventLoopContext, label: &str| {
            context.create_window(WindowAttributes {
                title: format!("M9 Desktop {label}"),
                logical_size: Size::new(460.0, 240.0),
                resize_timeout: Duration::from_millis(150),
            })
        };
        let a = create(context, LABELS[0])?;
        let b = create(context, LABELS[1])?;
        timer = Some(schedule(
            mtm,
            [a.main.id(), b.main.id()],
            playback_rx,
            native_tx,
        ));
        worker = Some(
            thread::Builder::new()
                .name("m9-desktop-probe".into())
                .spawn(move || check_events([a.endpoint, b.endpoint], playback_tx, native_rx))
                .map_err(|error| Error::OperationFailed(error.to_string()))?,
        );
        Ok(())
    });
    if let Some(timer) = timer {
        timer.invalidate();
    }
    result?;
    worker
        .ok_or_else(|| failure("M9 desktop probe worker did not start"))?
        .join()
        .map_err(|_| failure("M9 desktop probe worker unwound"))?
}

fn schedule(
    _mtm: MainThreadMarker,
    ids: [WindowId; 2],
    playback: mpsc::Receiver<Playback>,
    outcome: mpsc::Sender<Result<(), Error>>,
) -> Retained<NSTimer> {
    let pending = Cell::new(None);
    let tick = RcBlock::new(move |_: NonNull<NSTimer>| {
        boundary(|| {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let app = NSApplication::sharedApplication(mtm);
            if !app.isActive() {
                return;
            }
            let Some(step) = pending.get().or_else(|| playback.try_recv().ok()) else {
                return;
            };
            pending.set(Some(step));
            match step {
                Playback::Menu(index) => {
                    let Some(native) = find(ids[index]) else {
                        return;
                    };
                    if !native.window.isKeyWindow() {
                        native.window.makeKeyAndOrderFront(None);
                        return;
                    }
                    let result = play(&app, &native, index);
                    pending.set(None);
                    if result.is_err() || index == 1 {
                        let _ = outcome.send(result);
                    } else {
                        pending.set(Some(Playback::Menu(1)));
                    }
                }
                Playback::Panel(index) => {
                    let Some(native) = find(ids[index]) else {
                        return;
                    };
                    let Some(sheet) = native.window.attachedSheet() else {
                        if !native.window.isKeyWindow() {
                            native.window.makeKeyAndOrderFront(None);
                        }
                        return;
                    };
                    if !sheet.isVisible() {
                        return;
                    }
                    pending.set(None);
                    if let Err(error) = cancel_panel(&native, sheet, PANELS[index].1) {
                        let _ = outcome.send(Err(error));
                    }
                }
                Playback::Quit => {
                    if ids
                        .iter()
                        .filter_map(|id| find(*id))
                        .any(|native| native.window.attachedSheet().is_some())
                    {
                        return;
                    }
                    let Some(parent) = find(ids[1]) else {
                        return;
                    };
                    if !app
                        .keyWindow()
                        .as_deref()
                        .is_some_and(|key| std::ptr::eq(key, &*parent.window))
                    {
                        parent.window.makeKeyAndOrderFront(None);
                        return;
                    }
                    pending.set(None);
                    if let Err(error) = activate_quit(&app) {
                        let _ = outcome.send(Err(error));
                    }
                }
            }
        });
    });
    // SAFETY: Scheduled with a main-thread marker in the default AppKit run
    // loop mode. NSTimer copies the Rust block and calls it on that thread.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.02, true, &tick) }
}

fn activate_quit(app: &NSApplication) -> Result<(), Error> {
    let bar = app.mainMenu();
    let menu = bar
        .as_ref()
        .and_then(|bar| bar.itemArray().firstObject())
        .and_then(|item| item.submenu());
    let items = menu
        .as_ref()
        .map_or_else(Vec::new, |menu| menu.itemArray().to_vec());
    if let Some(menu) = menu
        && let Some(quit) = items
            .iter()
            .position(|item| item.isEnabled() && item.action() == Some(sel!(quitFramework:)))
        && let Ok(quit) = isize::try_from(quit)
    {
        menu.performActionForItemAtIndex(quit);
        return Ok(());
    }
    let titles = bar.map_or_else(Vec::new, |bar| {
        bar.itemArray()
            .to_vec()
            .iter()
            .take(6)
            .map(|item| item.title().to_string())
            .collect()
    });
    let actions: Vec<_> = items
        .iter()
        .take(10)
        .map(|item| {
            (
                item.title().to_string(),
                item.action().map(|action| action.name().to_string_lossy()),
                item.isEnabled(),
            )
        })
        .collect();
    Err(failure(&format!(
        "installed AppKit Quit action is missing or disabled. Menu bar {titles:?}, application items (title, action, enabled) {actions:?}"
    )))
}

fn cancel_panel(
    native: &Native,
    sheet: Retained<objc2_app_kit::NSWindow>,
    kind: OpenPanelKind,
) -> Result<(), Error> {
    let panel = sheet
        .downcast::<NSOpenPanel>()
        .map_err(|_| failure("AppKit sheet was not an open panel"))?;
    let folder = kind == OpenPanelKind::Folder;
    if !panel
        .sheetParent()
        .as_deref()
        .is_some_and(|parent| std::ptr::eq(parent, &*native.window))
        || panel.canChooseDirectories() != folder
        || panel.canChooseFiles() == folder
        || panel.allowsMultipleSelection() == folder
    {
        return Err(failure(&format!(
            "AppKit {kind:?} panel has the wrong parent or selection mode"
        )));
    }
    // SAFETY: The live AppKit open panel is attached to this main-thread window.
    // Its cancel action accepts nil and will invoke the original sheet completion.
    unsafe {
        panel.cancel(None);
    }
    Ok(())
}

fn play(app: &NSApplication, native: &Native, index: usize) -> Result<(), Error> {
    let submenu = app
        .mainMenu()
        .and_then(|bar| bar.itemAtIndex(1))
        .and_then(|item| item.submenu())
        .ok_or_else(|| failure("active AppKit menu is missing"))?;
    if submenu.title() != NSString::from_str(LABELS[index])
        || !submenu.itemAtIndex(0).is_some_and(|item| item.isEnabled())
        || !submenu
            .itemAtIndex(1)
            .is_some_and(|item| item.isSeparatorItem())
        || !submenu.itemAtIndex(2).is_some_and(|item| !item.isEnabled())
    {
        return Err(failure("AppKit menu does not match the key window"));
    }
    // NSMenu sends the item's real Objective-C action to its installed target.
    submenu.performActionForItemAtIndex(0);
    if index == 0 {
        check_title_bar_hits(native, [false; 3])?;
        return check_chrome(native, false);
    }
    check_chrome(native, true)?;
    let previous_size = native.view.bounds().size;
    native.window.setContentSize(NSSize::new(
        previous_size.width + 20.0,
        previous_size.height,
    ));
    let size = native.view.bounds().size;
    let pixels = physical(size, native.window.backingScaleFactor());
    let expected = NSSize::new(f64::from(pixels.width), f64::from(pixels.height));
    if size == previous_size || native.layer.drawableSize() != expected {
        return Err(failure(
            "resizing the extended window did not resize its Metal drawable",
        ));
    }
    check_chrome(native, true)?;
    check_drop(native)?;
    check_title_bar_regions(native)?;
    check_clipboard()?;
    stage_stale_drag(native)
}

fn check_chrome(native: &Native, extended: bool) -> Result<(), Error> {
    let root = native
        .window
        .contentView()
        .ok_or_else(|| failure("missing native content hierarchy"))?;
    let views = root.subviews().to_vec();
    let expected_count = if extended { 2 } else { 1 };
    if views.len() != expected_count
        || views.last().is_none_or(|view| {
            let canvas: &objc2_app_kit::NSView = &native.view;
            !std::ptr::eq(&**view, canvas)
        })
        || root.bounds().size != native.view.bounds().size
        || native.layer.isOpaque()
        || native.window.isOpaque() == extended
        || native
            .window
            .styleMask()
            .contains(NSWindowStyleMask::FullSizeContentView)
            != extended
        || native.window.titlebarAppearsTransparent() != extended
        || (native.window.titleVisibility() == NSWindowTitleVisibility::Hidden) != extended
    {
        return Err(failure(
            "AppKit window chrome or canvas hierarchy did not match the request",
        ));
    }
    if extended {
        let effect = views[0]
            .clone()
            .downcast::<NSVisualEffectView>()
            .map_err(|_| failure("sidebar effect is missing behind the Metal canvas"))?;
        if effect.material() != NSVisualEffectMaterial::Sidebar
            || effect.blendingMode() != NSVisualEffectBlendingMode::BehindWindow
            || effect.frame().size != root.bounds().size
        {
            return Err(failure(
                "native sidebar effect has the wrong material or bounds",
            ));
        }
    }
    for button in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let control = native
            .window
            .standardWindowButton(button)
            .filter(|control| !control.isHiddenOrHasHiddenAncestor())
            .ok_or_else(|| failure("native traffic-light control is missing"))?;
        let size = control.bounds().size;
        let center =
            control.convertPoint_toView(NSPoint::new(size.width / 2.0, size.height / 2.0), None);
        if size.width <= 0.0
            || size.height <= 0.0
            || native.chrome.title_bar_contains(native, center)
        {
            return Err(failure(
                "a native traffic-light control is covered by the title-bar drag area",
            ));
        }
    }
    Ok(())
}

fn title_bar_points(native: &Native) -> [NSPoint; 3] {
    let bounds = native.view.bounds();
    let layout = native
        .view
        .convertRect_fromView(native.window.contentLayoutRect(), None);
    let center = bounds.size.width / 2.0;
    let title_y = layout.origin.y / 2.0;
    [
        NSPoint::new(center - 20.0, title_y),
        NSPoint::new(center + 20.0, title_y),
        NSPoint::new(center - 20.0, layout.origin.y + 24.0),
    ]
}

fn check_title_bar_hits(native: &Native, expected: [bool; 3]) -> Result<(), Error> {
    let actual = title_bar_points(native).map(|point| {
        native
            .chrome
            .title_bar_contains(native, native.view.convertPoint_toView(point, None))
    });
    if actual != expected {
        return Err(failure(&format!(
            "AppKit title-bar hit test expected {expected:?} and observed {actual:?}"
        )));
    }
    Ok(())
}

fn check_title_bar_regions(native: &Native) -> Result<(), Error> {
    // An explicit empty list was sent through the window endpoint.
    check_title_bar_hits(native, [false; 3])?;
    send_title_bar_click(native)?;
    let set_regions = |regions| {
        native
            .chrome
            .set_drag_regions(regions)
            .map_err(|error| failure(&error.to_string()))
    };
    set_regions(None)?;
    check_title_bar_hits(native, [true, true, false])?;

    // Cover the strip, all traffic lights and some body area, with a gap in the strip.
    let size = native.view.bounds().size;
    let gap = title_bar_points(native)[1].x;
    set_regions(Some(vec![
        Rect::new(0.0, 0.0, gap - 5.0, size.height),
        Rect::new(gap + 5.0, 0.0, size.width, size.height),
    ]))?;
    check_title_bar_hits(native, [true, false, false])?;
    check_chrome(native, true)?;
    if native
        .chrome
        .set_drag_regions(Some(vec![Rect::new(20.0, 0.0, 0.0, 20.0)]))
        .is_ok()
    {
        return Err(failure("invalid AppKit title-bar region was accepted"));
    }

    native.chrome.apply(native, WindowChrome::default());
    check_chrome(native, false)?;
    check_title_bar_hits(native, [false; 3])?;
    native.chrome.apply(native, extended_chrome());
    check_chrome(native, true)?;
    check_title_bar_hits(native, [true, false, false])?;
    set_regions(None)?;
    check_title_bar_hits(native, [true, true, false])?;
    native.chrome.apply(native, WindowChrome::default());
    check_chrome(native, false)
}

fn send_title_bar_click(native: &Native) -> Result<(), Error> {
    let point = native
        .view
        .convertPoint_toView(title_bar_points(native)[0], None);
    let event = |kind, number, pressure| {
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, point, NSEventModifierFlags::empty(), native_time().as_secs_f64(),
            native.window.windowNumber(), None, number, 1, pressure,
        ).ok_or_else(|| failure("could not construct an excluded title-bar click"))
    };
    let down = event(NSEventType::LeftMouseDown, -43, 1.0)?;
    let up = event(NSEventType::LeftMouseUp, -44, 0.0)?;
    // SAFETY: The view implements both exact NSResponder mouse selectors. The
    // probe sends live NSEvents in the view's window on the main thread.
    unsafe {
        let _: () = msg_send![&native.view, mouseDown: &*down];
        let _: () = msg_send![&native.view, mouseUp: &*up];
    }
    Ok(())
}

fn check_clipboard() -> Result<(), Error> {
    // A 1×1 opaque red RGB PNG.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\
        \0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde\
        \0\0\0\x0cIDAT\x78\x9c\x63\xf8\xcf\xc0\0\0\x03\x01\x01\0\xc9\xfe\x92\xef\
        \0\0\0\0IEND\xaeB\x60\x82";
    let board = NSPasteboard::pasteboardWithUniqueName();
    let contents = ClipboardContents {
        text: Some("oxiview clipboard 🦀".into()),
        png: Some(PNG.to_vec()),
    };
    let id = RequestId(1);
    let replacement = "legacy clipboard replacement".to_owned();
    let correct = rich_clipboard_on(&board, &DesktopCommand::WriteClipboard(contents.clone()))
        == Ok(DesktopResponse::Applied)
        && rich_clipboard_on(&board, &DesktopCommand::ReadClipboard)
            == Ok(DesktopResponse::Clipboard(contents.clone()))
        && clipboard_on(&board, &ClipboardRequest::Read { id })
            == Ok(ClipboardResponse::Read(contents.text))
        && clipboard_on(
            &board,
            &ClipboardRequest::Write {
                id,
                text: replacement.clone(),
            },
        ) == Ok(ClipboardResponse::Written)
        && rich_clipboard_on(&board, &DesktopCommand::ReadClipboard)
            == Ok(DesktopResponse::Clipboard(ClipboardContents {
                text: Some(replacement),
                png: None,
            }));
    board.clearContents();
    if !correct {
        return Err(failure(
            "private AppKit clipboard failed the text and PNG round trip or legacy text interoperability",
        ));
    }
    Ok(())
}

fn extended_chrome() -> WindowChrome {
    WindowChrome {
        title_bar: TitleBarStyle::Extended,
        material: WindowMaterial::Sidebar,
    }
}

struct DragFixture {
    board: Retained<NSPasteboard>,
    location: NSPoint,
}

define_class!(
    // SAFETY: NSObject supports subclassing. The fixture and its board are main-thread-bound.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = DragFixture]
    struct ProbeDraggingInfo;

    // SAFETY: NSObjectProtocol adds no invariants.
    unsafe impl NSObjectProtocol for ProbeDraggingInfo {}

    impl ProbeDraggingInfo {
        #[unsafe(method_id(draggingPasteboard))]
        fn pasteboard(&self) -> Retained<NSPasteboard> { self.ivars().board.clone() }
        #[unsafe(method(draggingLocation))]
        fn location(&self) -> NSPoint { self.ivars().location }
        #[unsafe(method(draggingSourceOperationMask))]
        fn operation(&self) -> NSDragOperation { NSDragOperation::Copy }
    }
);

fn check_drop(native: &Native) -> Result<(), Error> {
    let board = NSPasteboard::pasteboardWithUniqueName();
    let writers = drag_source::items(payload()).map_err(|error| failure(&error.to_string()))?;
    let writers: Vec<_> = writers
        .iter()
        .map(|item| ProtocolObject::from_ref(&**item))
        .collect();
    if !board.writeObjects(&NSArray::from_slice(&writers)) {
        return Err(failure("could not seed the private drag pasteboard"));
    }
    let fixture = ProbeDraggingInfo::alloc(native.view.mtm()).set_ivars(DragFixture {
        board: board.clone(),
        location: native
            .view
            .convertPoint_toView(NSPoint::new(POINT.x(), POINT.y()), None),
    });
    // SAFETY: NSObject init initializes this fresh allocation.
    let fixture: Retained<ProbeDraggingInfo> = unsafe { msg_send![super(fixture), init] };
    // SAFETY: Both callbacks take one object pointer and use only the three
    // NSDraggingInfo selectors implemented on this retained fixture.
    let (entered, prepared, dropped): (NSDragOperation, bool, bool) = unsafe {
        (
            msg_send![&native.view, draggingEntered: &*fixture],
            msg_send![&native.view, prepareForDragOperation: &*fixture],
            msg_send![&native.view, performDragOperation: &*fixture],
        )
    };
    board.clearContents();
    if entered != NSDragOperation::Copy || !prepared || !dropped {
        return Err(failure(
            "AppKit drop callbacks rejected the private file and text fixture",
        ));
    }
    Ok(())
}

fn stage_stale_drag(native: &Native) -> Result<(), Error> {
    let now = native_time();
    let stale = now.saturating_sub(Duration::from_secs(2));
    let number = native.window.windowNumber();
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        NSEventType::LeftMouseDown, NSPoint::new(150.0, 75.0), NSEventModifierFlags::empty(),
        stale.as_secs_f64(), number, None, -42, 1, 1.0,
    ).ok_or_else(|| failure("could not construct a stale source event"))?;
    if drag_source::is_current(&event, number, now, true) {
        return Err(failure(
            "stale source event passed native gesture validation",
        ));
    }
    native.view.ivars().drag_source.observe(&event, false);
    Ok(())
}

fn payload() -> DropPayload {
    DropPayload {
        files: vec!["/first path/α %2f.txt".into(), "/second.txt".into()],
        text: Some("M9 drag 🦀".into()),
    }
}

fn check_events(
    mut windows: [Box<dyn WindowEndpoint>; 2],
    playback: mpsc::Sender<Playback>,
    native: mpsc::Receiver<Result<(), Error>>,
) -> Result<(), Error> {
    let deadline = native_time() + TIMEOUT;
    for (index, window) in windows.iter_mut().enumerate() {
        if window.capabilities().desktop != DesktopCapabilities::all() {
            return Err(failure(
                "AppKit did not advertise the M9 desktop capabilities",
            ));
        }
        let menu = vec![Menu {
            title: LABELS[index].into(),
            items: vec![
                MenuItem::Action {
                    id: ITEM,
                    title: "Activate".into(),
                    enabled: true,
                },
                MenuItem::Separator,
                MenuItem::Action {
                    id: MenuItemId(99),
                    title: "Disabled".into(),
                    enabled: false,
                },
            ],
        }];
        let mut commands = vec![request(1, DesktopCommand::SetMenu(menu))];
        if index == 1 {
            commands.push(request(
                2,
                DesktopCommand::SetDropAcceptance(DropAcceptance {
                    files: true,
                    text: true,
                }),
            ));
            commands.push(request(
                3,
                DesktopCommand::SetWindowChrome(extended_chrome()),
            ));
            commands.push(request(
                5,
                DesktopCommand::SetTitleBarDragRegions(Some(Vec::new())),
            ));
        }
        window.flush_platform(commands)?;
    }
    let mut responses = [0_u32; 2];
    let mut activated = [false; 2];
    let mut dropped = false;
    let mut playback_started = false;
    let mut source_rejected = false;
    let mut native_checked = false;
    let mut title_click = 0;
    let mut panels = [false; 2];
    let mut requested_panels = 0;
    let mut quit_started = false;
    let mut close_requested = [false; 2];
    let mut work_after_quit = [false; 2];
    while native_time() < deadline {
        match native.try_recv() {
            Ok(result) => {
                result?;
                native_checked = true;
                windows[1]
                    .flush_platform(vec![request(4, DesktopCommand::BeginDrag(payload()))])?;
            }
            Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => {}
        }
        for (index, window) in windows.iter_mut().enumerate() {
            while let Some(event) = window.poll_event()? {
                let mut commands = Vec::new();
                match event {
                    WindowEvent::Resized { token, .. } => window.acknowledge_resize(token)?,
                    WindowEvent::Desktop(DesktopEvent::Response {
                        id: RequestId(AFTER_QUIT),
                        result: Ok(DesktopResponse::Applied),
                    }) if close_requested[index] && !work_after_quit[index] => {
                        work_after_quit[index] = true
                    }
                    WindowEvent::Desktop(DesktopEvent::Response {
                        id: RequestId(4),
                        result: Err(DesktopError::Failed(_)),
                    }) if index == 1 && native_checked => source_rejected = true,
                    WindowEvent::Desktop(DesktopEvent::Response {
                        id,
                        result: Ok(DesktopResponse::Panel(None)),
                    }) if id.0 == PANELS[index].0 && requested_panels > index && !panels[index] => {
                        panels[index] = true;
                    }
                    WindowEvent::Desktop(DesktopEvent::Response {
                        id,
                        result: Ok(DesktopResponse::Applied),
                    }) if matches!(id.0, 1 | 2 | 3 | 5) => responses[index] |= 1 << id.0,
                    WindowEvent::Desktop(DesktopEvent::MenuActivated(ITEM))
                        if !activated[index] =>
                    {
                        activated[index] = true
                    }
                    WindowEvent::Desktop(DesktopEvent::Dropped {
                        position,
                        payload: data,
                    }) if index == 1 && !dropped && position == POINT && data == payload() => {
                        dropped = true
                    }
                    WindowEvent::Desktop(other) => {
                        return Err(failure(&format!(
                            "unexpected native desktop event for {}: {other:?}",
                            LABELS[index]
                        )));
                    }
                    WindowEvent::Destroyed => {
                        return Err(failure("probe window closed during playback"));
                    }
                    WindowEvent::CloseRequested if quit_started && !close_requested[index] => {
                        close_requested[index] = true;
                        // Defer closing and verify this endpoint can still perform work.
                        commands.push(request(
                            AFTER_QUIT,
                            DesktopCommand::SetDropAcceptance(DropAcceptance::default()),
                        ));
                    }
                    WindowEvent::CloseRequested => {
                        return Err(failure("unexpected or duplicate AppKit close request"));
                    }
                    WindowEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed,
                        ..
                    } if index == 1 && matches!((title_click, pressed), (0, true) | (1, false)) => {
                        title_click += 1;
                    }
                    _ => {}
                }
                window.flush_platform(commands)?;
            }
        }
        if responses == [0b000010, 0b101110] && !playback_started {
            playback
                .send(Playback::Menu(0))
                .map_err(|_| failure("native playback timer disappeared"))?;
            playback_started = true;
        }
        if let Some(&(id, kind)) = PANELS.get(requested_panels)
            && source_rejected
            && (requested_panels == 0 || panels[0])
        {
            playback
                .send(Playback::Panel(requested_panels))
                .map_err(|_| failure("native panel timer disappeared"))?;
            windows[requested_panels]
                .flush_platform(vec![request(id, DesktopCommand::OpenPanel(kind))])?;
            requested_panels += 1;
        }
        if !quit_started
            && native_checked
            && activated == [true; 2]
            && dropped
            && source_rejected
            && title_click == 2
            && panels == [true; 2]
        {
            playback
                .send(Playback::Quit)
                .map_err(|_| failure("native Quit timer disappeared"))?;
            quit_started = true;
        }
        if work_after_quit == [true; 2] {
            for window in &mut windows {
                window.request_close()?;
            }
            return Ok(());
        }
        thread::sleep(Duration::from_millis(5));
    }
    Err(failure(&format!(
        "M9 probe timed out. Menu activations {activated:?}, drop {dropped}, native assertions {native_checked}, replies {responses:?}, stale source rejection {source_rejected}, title click events {title_click}, panel cancellations {panels:?}, Quit close requests {close_requested:?}, work after Quit {work_after_quit:?}"
    )))
}

fn request(id: u64, command: DesktopCommand) -> PlatformCommand {
    PlatformCommand::Desktop(DesktopRequest {
        id: RequestId(id),
        command,
    })
}
