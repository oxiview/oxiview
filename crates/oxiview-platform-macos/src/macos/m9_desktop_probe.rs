//! Exercises desktop services through AppKit on the main thread and observes
//! ordered replies on the window thread. Clipboard fixtures use a private pasteboard.

mod chrome_checks;
mod events;

use super::desktop_services::{clipboard_on, rich_clipboard_on};
use super::{MacOsPlatform, Native, boundary, drag_source, failure, find, native_time, physical};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSEvent, NSEventModifierFlags, NSEventType, NSOpenPanel,
    NSPasteboard,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSObject, NSObjectProtocol, NSPoint, NSSize, NSString, NSTimer,
};
use oxiview_base::{Point, Size};
use oxiview_platform::{
    ClipboardContents, ClipboardRequest, ClipboardResponse, DesktopCommand, DesktopRequest,
    DesktopResponse, DropPayload, Error, MenuItemId, OpenPanelKind, Platform, PlatformCommand,
    RequestId, TitleBarStyle, WindowAttributes, WindowChrome, WindowId, WindowMaterial,
};
use std::{cell::Cell, ptr::NonNull, sync::mpsc, thread, time::Duration};

use chrome_checks::{check_chrome, check_title_bar_hits, check_title_bar_regions};
use events::check_events;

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
    let (wake_tx, wake_rx) = mpsc::sync_channel(1);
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
            wake_tx.clone(),
        ));
        worker = Some(
            thread::Builder::new()
                .name("m9-desktop-probe".into())
                .spawn(move || {
                    check_events(
                        [a.endpoint, b.endpoint],
                        playback_tx,
                        native_rx,
                        wake_tx,
                        wake_rx,
                    )
                })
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
    wake: mpsc::SyncSender<()>,
) -> Retained<NSTimer> {
    let pending = Cell::new(None);
    let report = move |result| {
        let _ = outcome.send(result);
        let _ = wake.try_send(());
    };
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
                        report(result);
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
                        report(Err(error));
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
                        report(Err(error));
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

fn request(id: u64, command: DesktopCommand) -> PlatformCommand {
    PlatformCommand::Desktop(DesktopRequest {
        id: RequestId(id),
        command,
    })
}
