//! Native macOS interactive runner and bounded smoke check for DevTools Lab.

use crate::{
    Result,
    host::{HeadlessProbeState, build_app_window},
};
use oxiview::{AppRunOptions, Size, desktop::WindowId, devtools::DevtoolsOptions};
use oxiview_app::run_macos_multi_window_with_options;
use oxiview_platform_macos::MacOsPlatform;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const INSPECTOR_SIZE: Size = Size::new(960.0, 640.0);

fn devtools_options() -> DevtoolsOptions {
    DevtoolsOptions::new().with_inspector_size(INSPECTOR_SIZE)
}

/// Opens the interactive macOS DevTools Lab task-board window with Inspector enabled.
pub(crate) fn interactive() -> Result<()> {
    let window = build_app_window(None);
    run_macos_multi_window_with_options(
        MacOsPlatform::default(),
        AppRunOptions::new().with_devtools(devtools_options()),
        vec![window],
    )?;
    Ok(())
}

/// Runs a bounded macOS native smoke test verifying initial presentation and idle settlement.
pub(crate) fn smoke() -> Result<()> {
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("devtools-lab-smoke-watchdog".into())
        .spawn(move || {
            if done_rx.recv_timeout(Duration::from_secs(12)) == Err(mpsc::RecvTimeoutError::Timeout)
            {
                #[expect(
                    clippy::print_stderr,
                    reason = "report native smoke watchdog timeout before terminating"
                )]
                {
                    eprintln!("DevTools Lab native smoke exceeded 12 seconds");
                }
                std::process::exit(1);
            }
        })?;

    let backend = MacOsPlatform::default()
        .with_metal_drawables()
        .with_presentation_diagnostics();
    let control = backend.control();
    let probe = Arc::new(Mutex::new(HeadlessProbeState::default()));
    let probe_for_worker = Arc::clone(&probe);
    let window = build_app_window(Some(probe));

    let worker = thread::Builder::new()
        .name("devtools-lab-native-smoke".into())
        .spawn(move || -> Result<()> {
            let deadline = Instant::now() + Duration::from_secs(9);
            let outcome = verify_native_window(&control, &probe_for_worker, deadline);
            let exit = control.request_exit();
            outcome?;
            exit?;
            Ok(())
        })?;

    let options = AppRunOptions::new().with_devtools(devtools_options().with_open_on_start(true));
    let app_result = run_macos_multi_window_with_options(backend, options, vec![window]);
    let worker_result = worker.join().map_err(|_| "native smoke worker panicked")?;
    drop(done_tx);
    watchdog
        .join()
        .map_err(|_| "native smoke watchdog panicked")?;
    app_result?;
    worker_result
}

#[expect(
    clippy::print_stdout,
    reason = "report native smoke verification outcome to stdout"
)]
fn verify_native_window(
    control: &oxiview_platform_macos::MacOsControl,
    probe: &Arc<Mutex<HeadlessProbeState>>,
    deadline: Instant,
) -> Result<()> {
    // As in the headless journey, the task board creates the only other window.
    let inspector = WindowId::new(2);
    let mut presented = false;
    while Instant::now() < deadline {
        let mounted = probe
            .lock()
            .map_err(|_| "native smoke probe lock poisoned")?
            .ui
            .is_some();
        presented |= control
            .diagnostic_presented_drawables_for_window(inspector)?
            .iter()
            .any(|(_, time)| time.is_finite() && *time > 0.0);
        if mounted && presented {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let snapshot = probe
        .lock()
        .map_err(|_| "native smoke probe lock poisoned")?
        .clone();
    if snapshot.ui.is_none() || snapshot.total < 4 {
        return Err("DevTools Lab task board did not mount its initial tasks".into());
    }
    if !presented {
        return Err("The Inspector did not present a frame before the smoke deadline".into());
    }

    // Settle initial paint and verify zero idle frame events over 1.5 seconds.
    thread::sleep(Duration::from_millis(300));
    let frames_before = control.frame_events()?;
    thread::sleep(Duration::from_millis(1500));
    let frames_after = control.frame_events()?;
    if frames_after != frames_before {
        return Err(format!(
            "native window did not settle to idle (frame events {frames_before} -> {frames_after})"
        )
        .into());
    }

    println!(
        "DevTools Lab native smoke passed. Mounted {} tasks, presented the Inspector and observed 0 idle frame events over 1.5 s.",
        snapshot.total
    );
    Ok(())
}
