use super::*;
use crate::{
    app::{Action, FileSource},
    preview::Preview,
};
use oxiview::desktop::{
    DesktopCommand, DesktopError, DesktopRequest, DropAcceptance, DropPayload, MenuItemId,
    OpenPanelKind, PointerButton, RequestId, TitleBarStyle, WindowMaterial,
};

pub(super) fn exercise(
    mode: ThreadMode,
    ready: &Ready,
    windows: &Receiver<WindowReady>,
) -> Result<Report> {
    let driver = &ready.driver;
    let left = next_window(windows)?;
    let right = next_window(windows)?;
    let (a, b) = if left.project.0 == 1 {
        (left, right)
    } else {
        (right, left)
    };
    require(
        a.project.0 == 1 && b.project.0 == 2,
        "Wrong projects started",
    )?;
    require(
        ready.initial == [a.id, b.id] && a.id != b.id,
        "Initial identities were misrouted",
    )?;
    threads(mode, &a, &b)?;
    for window in [&a, &b] {
        start(driver, window)?;
    }
    let mut report = Report {
        mode,
        totals: Marks::default(),
        idle: Marks::default(),
        idle_opportunities: 0,
    };
    require(
        driver
            .menu_activate(a.id, MenuItemId(u64::MAX))
            .is_err_and(invalid_driver),
        "Unknown menu item was accepted",
    )?;
    driver.drop_payload(b.id, Point::new(50., 60.), DropPayload::default())?;
    idle(driver, &[&a, &b], &mut report)?;

    panels(driver, &a, &b)?;
    clipboard_and_drop(driver, &a, &b)?;
    appearance(driver, &a, &b)?;
    outbound_drag(driver, &b, &a)?;
    idle(driver, &[&a, &b], &mut report)?;

    window_lifecycle(driver, windows, &a, &b, &mut report)?;
    Ok(report)
}

fn window_lifecycle(
    driver: &Driver,
    windows: &Receiver<WindowReady>,
    a: &WindowReady,
    b: &WindowReady,
    report: &mut Report,
) -> Result<()> {
    let pending = menu_panel(driver, a, Action::ChooseFolder, OpenPanelKind::Folder)?;
    let a_marks = a.marks(driver)?;
    a.close(driver, 1)?;
    require(
        driver
            .desktop_panel_reply(a.id, pending, Ok(None))
            .is_err_and(destroyed_driver),
        "Destroyed window accepted its late picker reply",
    )?;
    report.totals.add(a_marks);

    let before = b.settled()?;
    menu(driver, b, Action::NewWindow)?;
    let c = next_window(windows)?;
    require(
        c.project.0 == 3 && c.id != a.id && c.id != b.id,
        "New Window reused a project or window identity",
    )?;
    threads(report.mode, b, &c)?;
    start(driver, &c)?;
    let new = c.settled()?;
    require(
        new.folder.is_none()
            && new.attachments.is_empty()
            && new.pasted_text.is_none()
            && new.pasted_png.is_none()
            && new.chrome == WindowChrome::default(),
        "New project inherited another project's state",
    )?;
    let survivor = b.settled()?;
    require(
        survivor.attachments == before.attachments
            && survivor.pasted_text == before.pasted_text
            && survivor.pasted_png == before.pasted_png
            && survivor.chrome == before.chrome,
        "Survivor lost its project state after closing a window",
    )?;
    settle_frames(driver, &[(b, true), (&c, false)])?;

    menu(driver, &c, Action::Paste)?;
    let pasted = c.settled()?;
    require(
        pasted.pasted_png == before.pasted_png && pasted.pasted_png.is_some(),
        "Clipboard did not outlive its source window",
    )?;
    settle_frames(driver, &[(b, false), (&c, true)])?;
    report.totals.add(c.marks(driver)?);
    c.close(driver, 0)?;

    menu(driver, b, Action::ToggleTitleBar)?;
    let survivor = b.settled()?;
    require(
        survivor.chrome == WindowChrome::default(),
        "Survivor could no longer switch its title bar",
    )?;
    settle_frames(driver, &[(b, true)])?;
    idle(driver, &[b], report)?;
    report.totals.add(b.marks(driver)?);
    require(
        observed_counters(driver, a.id)? == a_marks.counters
            && a.output.snapshot()?.presents == a_marks.presents,
        "Closed window produced more frames",
    )?;
    require(
        report.totals.submissions.resize == 3
            && report.totals.counters.resize_acknowledgements == 3
            && report.totals.counters.resize_timeouts == 0,
        "Lifecycle resize counts did not match the three windows",
    )?;
    b.close(driver, 0)?;
    Ok(())
}

fn panels(driver: &Driver, a: &WindowReady, b: &WindowReady) -> Result<()> {
    let folder = PathBuf::from("/Projects/Cedar Atlas");
    let files = paths([
        "/Projects/Harbor Notes/tides.csv",
        "/Projects/Harbor Notes/pier.png",
    ]);
    let a_request = menu_panel(driver, a, Action::ChooseFolder, OpenPanelKind::Folder)?;
    require(
        driver
            .desktop_panel_reply(b.id, a_request, Ok(None))
            .is_err_and(invalid_driver),
        "An idle window accepted another window's panel reply",
    )?;
    menu(driver, a, Action::AttachFiles)?;
    a.settled()?;
    require(
        driver.take_desktop_requests(a.id)?.is_empty(),
        "One window opened overlapping pickers",
    )?;

    let (_, button) = b.fence()?;
    let size = b.project.window_size();
    require(
        button.x() > 208.
            && button.x() < size.width()
            && button.y() > 30.
            && button.y() < size.height(),
        "Attach Files button has no visible bounds",
    )?;
    for pressed in [true, false] {
        driver.pointer_button(b.id, PointerButton::Primary, pressed, button, None)?;
    }
    driver.pointer_left(b.id, None)?;
    let b_request = panel_request(driver, b, OpenPanelKind::MultipleFiles)?;
    require(
        a_request == b_request,
        "The replay must exercise equal IDs belonging to different windows",
    )?;
    require(
        driver
            .desktop_panel_reply(a.id, a_request, Ok(Some(files.clone())))
            .is_err_and(invalid_driver),
        "A folder picker accepted a multi-file selection",
    )?;
    settle_frames(driver, &[(a, true), (b, true)])?;

    driver.desktop_panel_reply(b.id, b_request, Ok(Some(files.clone())))?;
    let selected = b.settled()?;
    require(
        selected.attachments
            == files
                .into_iter()
                .map(|path| Attachment {
                    path,
                    source: FileSource::Attached,
                })
                .collect::<Vec<_>>()
            && selected.folder.is_none()
            && selected.pending == 0,
        "Files were not attached to the project that requested them",
    )?;
    let waiting = a.settled()?;
    require(
        waiting.pending == 1 && waiting.folder.is_none() && waiting.attachments.is_empty(),
        "Matching request ID on another window completed the wrong picker",
    )?;
    settle_frames(driver, &[(a, false), (b, true)])?;

    driver.desktop_panel_reply(a.id, a_request, Ok(Some(vec![folder.clone()])))?;
    require(
        a.settled()?.folder.as_ref() == Some(&folder),
        "Folder result did not reach its project",
    )?;
    require(
        driver
            .desktop_panel_reply(a.id, a_request, Ok(None))
            .is_err_and(invalid_driver),
        "Completed picker accepted a duplicate reply",
    )?;
    settle_frames(driver, &[(a, true), (b, false)])?;

    let cancel = menu_panel(driver, a, Action::ChooseFolder, OpenPanelKind::Folder)?;
    driver.desktop_panel_reply(a.id, cancel, Ok(None))?;
    let canceled = a.settled()?;
    require(
        canceled.folder == Some(folder)
            && canceled.pending == 0
            && canceled.status == "Folder selection canceled.",
        "Cancellation changed the selected folder or left a request pending",
    )?;

    let failure = menu_panel(driver, b, Action::AttachFiles, OpenPanelKind::MultipleFiles)?;
    driver.desktop_panel_reply(
        b.id,
        failure,
        Err(DesktopError::Failed("Fixture picker unavailable".into())),
    )?;
    let failed = b.settled()?;
    require(
        failed.attachments == selected.attachments
            && failed.pending == 0
            && failed.status.contains("Fixture picker unavailable"),
        "Picker failure was not surfaced without changing attachments",
    )?;
    settle_frames(driver, &[(a, true), (b, true)])?;
    Ok(())
}

fn clipboard_and_drop(driver: &Driver, a: &WindowReady, b: &WindowReady) -> Result<()> {
    menu(driver, a, Action::CopyText)?;
    let DesktopCommand::WriteClipboard(text) = desktop_request(driver, a)?.command else {
        return Err("Copy Text did not write the system clipboard".into());
    };
    require(
        text.text.as_deref() == Some(a.project.note().as_str()) && text.png.is_none(),
        "Copy Text wrote the wrong representations",
    )?;
    menu(driver, b, Action::Paste)?;
    require(
        desktop_request(driver, b)?.command == DesktopCommand::ReadClipboard,
        "Paste did not read the system clipboard",
    )?;
    let pasted = b.settled()?;
    require(
        pasted.pasted_text == text.text
            && pasted.pasted_png.is_none()
            && a.settled()?.pasted_text.is_none(),
        "Clipboard text was not routed only to the receiver",
    )?;
    settle_frames(driver, &[(a, true), (b, true)])?;

    let pasted = round_trip_png(driver, a, b, text.text)?;
    verify_mixed_drop(driver, a, b, &pasted)
}

fn round_trip_png(
    driver: &Driver,
    a: &WindowReady,
    b: &WindowReady,
    original_text: Option<String>,
) -> Result<Snapshot> {
    menu(driver, a, Action::CopyPng)?;
    let DesktopCommand::WriteClipboard(contents) = desktop_request(driver, a)?.command else {
        return Err("Copy PNG did not write the system clipboard".into());
    };
    let png = contents.png.ok_or("Copy PNG wrote no PNG bytes")?;
    require(
        contents.text.is_none(),
        "Copy PNG did not replace the clipboard representations",
    )?;
    let image = Preview::decode(png.clone())?.image;
    require(
        image == Preview::sample(a.project.palette())?.image,
        "Copied PNG did not reproduce the project artwork",
    )?;
    menu(driver, b, Action::Paste)?;
    require(
        desktop_request(driver, b)?.command == DesktopCommand::ReadClipboard,
        "PNG paste bypassed the system clipboard",
    )?;
    let pasted = b.settled()?;
    require(
        pasted.pasted_png.as_ref() == Some(&image)
            && pasted.pasted_text == original_text
            && a.settled()?.pasted_png.is_none(),
        "PNG pixels or receiver state did not survive the clipboard round trip",
    )?;
    menu(driver, b, Action::CopyPng)?;
    let DesktopCommand::WriteClipboard(recopied) = desktop_request(driver, b)?.command else {
        return Err("Copy PNG on the receiver did not write the clipboard".into());
    };
    require(
        recopied.png == Some(png),
        "Copy PNG changed the bytes of the pasted image",
    )?;
    settle_frames(driver, &[(a, true), (b, true)])?;

    Ok(pasted)
}

fn verify_mixed_drop(
    driver: &Driver,
    a: &WindowReady,
    b: &WindowReady,
    pasted: &Snapshot,
) -> Result<()> {
    let received = "/Projects/Harbor Notes/dispatch.txt";
    let text = "Dock access confirmed for Friday.";
    driver.drop_payload(
        b.id,
        Point::new(600., 420.),
        DropPayload {
            files: vec![pasted.attachments[0].path.clone(), received.into()],
            text: Some(text.into()),
        },
    )?;
    let dropped = b.settled()?;
    require(
        dropped.attachments.len() == 3
            && dropped.attachments[..2] == pasted.attachments
            && dropped.attachments[2]
                == (Attachment {
                    path: received.into(),
                    source: FileSource::Dropped,
                })
            && dropped.dropped_text.as_deref() == Some(text)
            && dropped.status.contains("(600, 420)"),
        "Mixed native drop did not preserve paths, text, or position",
    )?;
    let untouched = a.settled()?;
    require(
        untouched.attachments.is_empty() && untouched.dropped_text.is_none(),
        "Drop leaked to the other project",
    )?;
    settle_frames(driver, &[(a, false), (b, true)])?;
    Ok(())
}

fn reject_incomplete_drag(
    driver: &Driver,
    source: &WindowReady,
    origin: Point,
    outside_row: Point,
) -> Result<()> {
    let near = Point::new(origin.x() + 2., origin.y() + 2.);

    // Neither a stroke beginning elsewhere nor a click on the row starts a drag.
    driver.pointer_button(source.id, PointerButton::Primary, true, outside_row, None)?;
    driver.pointer_moved(source.id, origin, None)?;
    driver.pointer_button(source.id, PointerButton::Primary, false, origin, None)?;
    driver.pointer_button(source.id, PointerButton::Primary, true, origin, None)?;
    driver.pointer_moved(source.id, near, None)?;
    require(
        source.settled()?.captured,
        "Primary down on the attachment did not capture",
    )?;
    require(
        driver.take_desktop_requests(source.id)?.is_empty(),
        "Sub-threshold movement started a drag",
    )?;
    driver.pointer_button(source.id, PointerButton::Primary, false, near, None)?;
    require(
        !source.settled()?.captured,
        "Click release retained attachment capture",
    )?;

    driver.pointer_button(source.id, PointerButton::Primary, true, origin, None)?;
    driver.pointer_interrupted(source.id, None)?;
    driver.pointer_moved(source.id, outside_row, None)?;
    require(
        !source.settled()?.captured && driver.take_desktop_requests(source.id)?.is_empty(),
        "Interrupted gesture retained capture or started a drag",
    )?;

    Ok(())
}

fn outbound_drag(driver: &Driver, source: &WindowReady, target: &WindowReady) -> Result<()> {
    let initial = source.settled()?;
    let origin = initial.first_file.ok_or("Missing attachment row bounds")?;
    let path = initial
        .attachments
        .first()
        .ok_or("No attachment to drag")?
        .path
        .clone();
    let outside_row = Point::new(180., origin.y());
    let target_before = target.settled()?;
    reject_incomplete_drag(driver, source, origin, outside_row)?;
    let start = || -> Result<RequestId> {
        driver.pointer_button(source.id, PointerButton::Primary, true, origin, None)?;
        driver.pointer_moved(source.id, outside_row, None)?;
        let request = desktop_request(driver, source)?;
        require(
            request.command
                == DesktopCommand::BeginDrag(DropPayload {
                    files: vec![path.clone()],
                    text: None,
                }),
            "Attachment stroke did not start a drag for the retained row",
        )?;
        let active = source.settled()?;
        require(
            active.pending == 1 && !active.captured && active.status == "Dragging file…",
            "Drag acknowledgment did not keep a correlated session and release UI capture",
        )?;
        Ok(request.id)
    };

    let request = start()?;
    for (window, id) in [(source.id, RequestId(u64::MAX)), (target.id, request)] {
        require(
            driver
                .finish_drag(window, id, None)
                .is_err_and(invalid_driver),
            "Wrong drag request ID or source window accepted completion",
        )?;
    }
    let destination = Point::new(350., 420.);
    driver.finish_drag(source.id, request, Some((target.id, destination)))?;
    let sent = source.settled()?;
    let received = target.settled()?;
    let mut expected_files = target_before.attachments;
    expected_files.push(Attachment {
        path: path.clone(),
        source: FileSource::Dropped,
    });
    require(
        sent.pending == 0
            && !sent.captured
            && sent.status == "File dropped."
            && sent.attachments == initial.attachments
            && received.attachments == expected_files
            && received.status.contains("(350, 420)"),
        "Successful drag did not report completion and route the file to its target",
    )?;
    require(
        driver
            .finish_drag(source.id, request, None)
            .is_err_and(invalid_driver),
        "Completed drag accepted a duplicate completion",
    )?;
    settle_frames(driver, &[(source, true), (target, true)])?;

    // A native session can consume mouse-up. The next stroke must work without it.
    driver.pointer_moved(source.id, origin, None)?;
    require(
        !source.settled()?.captured && driver.take_desktop_requests(source.id)?.is_empty(),
        "A move after drag completion restarted the gesture",
    )?;
    let target_before_cancel = target.settled()?;
    let canceled = start()?;
    require(
        canceled != request,
        "New drag reused a completed request ID",
    )?;
    driver.finish_drag(source.id, canceled, None)?;
    let ended = source.settled()?;
    require(
        ended.pending == 0
            && !ended.captured
            && ended.status == "File drag canceled."
            && target.settled()? == target_before_cancel,
        "Canceled drag retained state or reached the target",
    )?;
    settle_frames(driver, &[(source, true), (target, false)])?;
    Ok(())
}

fn appearance(driver: &Driver, a: &WindowReady, b: &WindowReady) -> Result<()> {
    let sidebar = WindowChrome {
        title_bar: TitleBarStyle::System,
        material: WindowMaterial::Sidebar,
    };
    let extended = WindowChrome {
        title_bar: TitleBarStyle::Extended,
        material: WindowMaterial::Opaque,
    };
    menu(driver, a, Action::ToggleMaterial)?;
    menu(driver, b, Action::ToggleTitleBar)?;
    for (window, chrome) in [(a, sidebar), (b, extended)] {
        require(
            desktop_request(driver, window)?.command == DesktopCommand::SetWindowChrome(chrome),
            "Appearance command changed the wrong settings",
        )?;
        require(
            window.settled()?.chrome == chrome && driver.window_chrome(window.id)? == chrome,
            "Appearance request and application display disagreed",
        )?;
    }
    settle_frames(driver, &[(a, true), (b, true)])?;
    require(
        pixel(a, 2, 0)? == [236, 238, 244, 255]
            && pixel(b, 2, 0)? == [236, 238, 244, 255]
            && pixel(a, 2, a.project.window_size().height() as u32 - 1)? == [231, 233, 241, 255]
            && pixel(a, 230, 590)?[3] == 255,
        "Headless sidebar and opaque windows must paint the rail gradient beside an opaque workspace",
    )?;
    Ok(())
}

fn next_window(windows: &Receiver<WindowReady>) -> Result<WindowReady> {
    Ok(windows
        .recv_timeout(HANDSHAKE)
        .map_err(|error| format!("Project factory handshake: {error}"))?)
}

fn threads(mode: ThreadMode, a: &WindowReady, b: &WindowReady) -> Result<()> {
    require(
        (a.thread == b.thread) == matches!(mode, ThreadMode::Shared),
        "Window factories ran on the wrong threads",
    )
}

fn start(driver: &Driver, window: &WindowReady) -> Result<()> {
    window.ready(driver)?;
    let requests = driver.take_desktop_requests(window.id)?;
    require(
        matches!(requests.as_slice(), [
        DesktopRequest { command: DesktopCommand::SetMenu(menus), .. },
        DesktopRequest { command: DesktopCommand::SetDropAcceptance(DropAcceptance { files: true, text: true }), .. },
    ] if menus.len() == 3 && requests[0].id != requests[1].id),
        "Window setup did not install menus and drop acceptance with distinct requests",
    )
}

fn menu(driver: &Driver, window: &WindowReady, action: Action) -> Result<()> {
    Ok(driver.menu_activate(window.id, action.id())?)
}

fn desktop_request(driver: &Driver, window: &WindowReady) -> Result<DesktopRequest> {
    window.settled()?;
    let [request]: [DesktopRequest; 1] = driver
        .take_desktop_requests(window.id)?
        .try_into()
        .map_err(|requests: Vec<_>| {
            format!(
                "{} issued {} desktop commands where one was expected",
                window.project.name(),
                requests.len()
            )
        })?;
    Ok(request)
}

fn panel_request(driver: &Driver, window: &WindowReady, kind: OpenPanelKind) -> Result<RequestId> {
    let request = desktop_request(driver, window)?;
    require(
        request.command == DesktopCommand::OpenPanel(kind),
        "Window issued the wrong picker request",
    )?;
    Ok(request.id)
}

fn menu_panel(
    driver: &Driver,
    window: &WindowReady,
    action: Action,
    kind: OpenPanelKind,
) -> Result<RequestId> {
    menu(driver, window, action)?;
    panel_request(driver, window, kind)
}

fn paths<const N: usize>(paths: [&str; N]) -> Vec<PathBuf> {
    paths.into_iter().map(PathBuf::from).collect()
}

fn pixel(window: &WindowReady, x: u32, y: u32) -> Result<[u8; 4]> {
    let image = window
        .output
        .snapshot()?
        .image
        .ok_or("Missing presentation")?;
    require(
        x < image.width() && y < image.height(),
        "Pixel probe outside image",
    )?;
    let index = usize::try_from((u64::from(y) * u64::from(image.width()) + u64::from(x)) * 4)?;
    Ok(image.pixels()[index..index + 4].try_into()?)
}

fn settle_frames(driver: &Driver, windows: &[(&WindowReady, bool)]) -> Result<()> {
    const MAX_REFRESHES: usize = 120;
    // Each refresh delivers at most one already-armed frame per window. An
    // empty refresh after the input redraw means no window requested another.
    for step in 0..MAX_REFRESHES {
        if refresh(driver, windows, step == 0)?.counters.frames == 0 {
            return Ok(());
        }
    }
    Err(format!("Workbench visual demand did not settle within {MAX_REFRESHES} refreshes").into())
}

fn refresh(
    driver: &Driver,
    windows: &[(&WindowReady, bool)],
    require_redraw: bool,
) -> Result<Marks> {
    let before = windows
        .iter()
        .map(|(window, _)| window.marks(driver))
        .collect::<Result<Vec<_>>>()?;
    driver.advance_by(REFRESH)?;
    let mut total = Marks::default();
    for ((window, may_redraw), before) in windows.iter().zip(before) {
        let after = window.marks(driver)?;
        let frames = u64::from(
            *may_redraw && (require_redraw || after.counters.frames > before.counters.frames),
        );
        let delta = Marks {
            counters: Counters {
                frames,
                ..Counters::default()
            },
            submissions: Submissions {
                resize: 0,
                vsync: frames,
            },
            presents: frames,
        };
        let mut expected = before;
        expected.add(delta);
        if after != expected {
            return Err(format!("{} frame counts after one virtual refresh: expected {expected:?}, observed {after:?}", window.project.name()).into());
        }
        total.add(delta);
    }
    Ok(total)
}

fn idle(driver: &Driver, windows: &[&WindowReady], report: &mut Report) -> Result<()> {
    let windows: Vec<_> = windows.iter().map(|&window| (window, false)).collect();
    for _ in 0..120 {
        report.idle.add(refresh(driver, &windows, false)?);
        report.idle_opportunities += 1;
    }
    Ok(())
}
