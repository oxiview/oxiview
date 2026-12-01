//! Unattended assertions and optional interactive smoke for AppKit desktop services.

use std::process::ExitCode;

#[expect(
    clippy::print_stderr,
    reason = "this command reports its results and errors to the terminal"
)]
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(arg), None) if arg == "--run" || arg == "--manual" => {
            match if arg == "--run" { run() } else { run_manual() } {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("M9 desktop probe failed. {error}");
                    ExitCode::FAILURE
                }
            }
        }
        (None, None) => {
            print_help();
            ExitCode::SUCCESS
        }
        (Some(arg), None) if arg == "--help" || arg == "-h" => {
            print_help();
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("Expected --run, --manual, or --help.");
            ExitCode::FAILURE
        }
    }
}

#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn print_help() {
    println!(
        "Use --run for the unattended two-window AppKit probe with an 8-second process limit."
    );
    println!("Use --manual for up to 90 seconds of interactive Finder and text testing.");
    println!("Move the front window by its title bar. Switch windows and use each Probe menu.");
    println!("Drop multiple files from Finder, then drag selected text from another app.");
    println!(
        "Drag from the middle of either window to send its last dropped payload to another app."
    );
    println!(
        "Toggle chrome and text drop from the menu. Watch the terminal for routed events and coordinates."
    );
}

#[cfg(target_os = "macos")]
use oxiview_platform::{
    DesktopCommand, DesktopEvent, DesktopRequest, DropAcceptance, DropPayload, Error, Menu,
    MenuItem, MenuItemId, Platform, PlatformCommand, PointerButton, RequestId, TitleBarStyle,
    WindowAttributes, WindowChrome, WindowEndpoint, WindowEvent, WindowMaterial,
};

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::{sync::mpsc, thread, time::Duration};

    let (finished, completion) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("m9-desktop-watchdog".into())
        .spawn(move || {
            if completion.recv_timeout(Duration::from_secs(8))
                == Err(mpsc::RecvTimeoutError::Timeout)
            {
                eprintln!("M9 desktop probe exceeded its 8-second process limit.");
                std::process::exit(1);
            }
        })?;
    let result = oxiview_platform_macos::diagnostic_m9_desktop_probe();
    drop(finished);
    watchdog.join().map_err(|_| "probe watchdog unwound")?;
    result?;
    println!(
        "M9 desktop probe passed. AppKit routed both window menus, the private drop, and a title-bar click. It verified chrome and drag regions, rejected a stale drag source, round-tripped private clipboard data, and canceled both native open panels."
    );
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_manual() -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Size;
    use oxiview_platform_macos::MacOsPlatform;
    use std::{thread, time::Duration};

    print_help();
    let mut workers = Vec::new();
    MacOsPlatform::default().run(|context| {
        for (label, width, extended) in [("Probe A", 580.0, false), ("Probe B", 460.0, true)] {
            let window = context.create_window(WindowAttributes {
                title: format!("M9 Desktop {label}"),
                logical_size: Size::new(width, 320.0),
                resize_timeout: Duration::from_millis(100),
            })?;
            let worker = thread::Builder::new()
                .name(label.into())
                .spawn(move || monitor(window.endpoint, label, extended))
                .map_err(|error| Error::OperationFailed(error.to_string()))?;
            workers.push(worker);
        }
        Ok(())
    })?;
    for worker in workers {
        worker.join().map_err(|_| "probe worker unwound")??;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
fn monitor(
    mut window: Box<dyn WindowEndpoint>,
    label: &str,
    mut extended: bool,
) -> Result<(), Error> {
    use std::time::Duration;

    let mut text = true;
    let mut id = 0;
    let mut origin = None;
    let mut last_drop = DropPayload {
        text: Some("oxiview M9 native drag".into()),
        ..DropPayload::default()
    };
    let mut drag_request = None;
    let deadline = window.now() + Duration::from_secs(90);
    let menus = monitor_menus(label);
    window.flush_platform(vec![
        request(&mut id, DesktopCommand::SetMenu(menus)),
        request(&mut id, drops(text)),
        request(&mut id, chrome(extended)),
    ])?;
    while let Some(event) = window.wait_event_until(deadline)? {
        let mut commands = Vec::new();
        match event {
            WindowEvent::Destroyed => return Ok(()),
            WindowEvent::CloseRequested => commands.push(PlatformCommand::Close),
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                ..
            } => {
                origin = pressed.then_some(position);
            }
            WindowEvent::PointerInterrupted { .. } => origin = None,
            WindowEvent::PointerMoved { position, .. }
                if origin.is_some_and(|down| {
                    (down.x() - position.x()).hypot(down.y() - position.y()) >= 8.0
                }) =>
            {
                origin = None;
                commands.push(request(
                    &mut id,
                    DesktopCommand::BeginDrag(last_drop.clone()),
                ));
                drag_request = Some(RequestId(id));
            }
            WindowEvent::Resized {
                token,
                physical_size,
                ..
            } => {
                window.acknowledge_resize(token)?;
                println!(
                    "{label} resized to {} x {}",
                    physical_size.width, physical_size.height
                );
            }
            WindowEvent::Desktop(event) => {
                println!("{label} {event:?}");
                match event {
                    DesktopEvent::Dropped { payload, .. } => last_drop = payload,
                    DesktopEvent::Response { id, .. } if drag_request == Some(id) => {
                        drag_request = None;
                    }
                    DesktopEvent::MenuActivated(MenuItemId(1)) => {
                        extended = !extended;
                        commands.push(request(&mut id, chrome(extended)));
                    }
                    DesktopEvent::MenuActivated(MenuItemId(2)) => {
                        text = !text;
                        commands.push(request(&mut id, drops(text)));
                    }
                    DesktopEvent::MenuActivated(MenuItemId(4)) => {
                        commands.push(PlatformCommand::Close);
                    }
                    DesktopEvent::Response {
                        result: Err(error), ..
                    } => {
                        return Err(Error::OperationFailed(error.to_string()));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        window.flush_platform(commands)?;
    }
    window.request_close()
}

#[cfg(target_os = "macos")]
fn monitor_menus(label: &str) -> Vec<Menu> {
    vec![Menu {
        title: label.into(),
        items: vec![
            MenuItem::Action {
                id: MenuItemId(1),
                title: "Toggle Title Bar and Sidebar".into(),
                enabled: true,
            },
            MenuItem::Action {
                id: MenuItemId(2),
                title: "Toggle Text Drop".into(),
                enabled: true,
            },
            MenuItem::Separator,
            MenuItem::Action {
                id: MenuItemId(3),
                title: "Disabled Item".into(),
                enabled: false,
            },
            MenuItem::Action {
                id: MenuItemId(4),
                title: "Close This Window".into(),
                enabled: true,
            },
        ],
    }]
}

#[cfg(target_os = "macos")]
fn request(id: &mut u64, command: DesktopCommand) -> PlatformCommand {
    *id += 1;
    PlatformCommand::Desktop(DesktopRequest {
        id: RequestId(*id),
        command,
    })
}

#[cfg(target_os = "macos")]
fn chrome(extended: bool) -> DesktopCommand {
    DesktopCommand::SetWindowChrome(if extended {
        WindowChrome {
            title_bar: TitleBarStyle::Extended,
            material: WindowMaterial::Sidebar,
        }
    } else {
        WindowChrome::default()
    })
}

#[cfg(target_os = "macos")]
fn drops(text: bool) -> DesktopCommand {
    DesktopCommand::SetDropAcceptance(DropAcceptance { files: true, text })
}

#[cfg(not(target_os = "macos"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err("the native probe requires macOS".into())
}

#[cfg(not(target_os = "macos"))]
fn run_manual() -> Result<(), Box<dyn std::error::Error>> {
    run()
}
