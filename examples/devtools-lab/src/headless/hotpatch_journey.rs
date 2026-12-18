//! Real and simulated hot-patch checks for state, rendered output and idle settlement.

use crate::{
    Result,
    headless::JourneyCheck,
    host::{HeadlessProbeState, LabHost, window_attributes},
    model::BoardState,
    view::build_board_view,
};
use oxiview::{
    AppWindow,
    desktop::{Error as PlatformError, PointerButton, WindowId},
    headless::{
        HeadlessControl, HeadlessOutput, HeadlessPlatform, Output, run_headless_multi_window,
    },
    hot,
    window::Error as WindowError,
};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const STEP: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(10);
const EDIT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy)]
pub(super) enum PatchMode {
    Simulated,
    Live,
}

/// Verifies a task-board remount, host-owned state and idle settlement.
pub(super) fn run(mode: PatchMode) -> Result<JourneyCheck> {
    let (name, expected_mounts) = match mode {
        PatchMode::Simulated => ("simulated-hot-patch", 2),
        PatchMode::Live => {
            if std::env::var_os(hot::DEVSERVER_IP_ENV).is_none()
                || std::env::var_os(hot::DEVSERVER_PORT_ENV).is_none()
            {
                return Err("launch --live-hot-patch through dx serve --hot-patch".into());
            }
            ("live-hot-patch", 3)
        }
    };
    let probe = Arc::new(Mutex::new(HeadlessProbeState::default()));
    let probe_for_window = Arc::clone(&probe);
    let mounts = Arc::new(AtomicUsize::new(0));
    let mounts_for_window = Arc::clone(&mounts);

    let window = AppWindow::hot_hosted(window_attributes(), move |_ctx, _tree| {
        let state = BoardState::new().map_err(|e| WindowError::Application(e.to_string()))?;
        let host = LabHost::new(state, Some(Arc::clone(&probe_for_window)));
        let mounts = Arc::clone(&mounts_for_window);
        Ok((
            host,
            move |_host: &mut LabHost, _tree: &mut oxiview::UiTree| {
                mounts.fetch_add(1, Ordering::AcqRel);
                Ok(build_board_view(state))
            },
        ))
    });

    let (platform, driver) = HeadlessPlatform::new(STEP)?;
    let (ready_tx, ready_rx) = mpsc::channel::<(WindowId, HeadlessOutput)>();

    let driver_thread = thread::spawn(move || -> Result<()> {
        let (id, output) = ready_rx
            .recv_timeout(WAIT)
            .map_err(|_| "hot-patch window failed to start")?;
        let result = exercise_patch(&driver, id, &output, &probe, mode);
        // Close even on verification errors so the main loop can return.
        let close = driver.request_user_close(id);
        result?;
        close?;
        Ok(())
    });

    let app = run_headless_multi_window(platform, vec![window], move |_ctx, windows| {
        let window = windows
            .first()
            .ok_or_else(|| PlatformError::OperationFailed("missing hot-patch window".into()))?;
        ready_tx.send(window.clone()).map_err(|_| {
            PlatformError::OperationFailed("hot-patch driver stopped before startup".into())
        })
    });
    let driver_result = driver_thread
        .join()
        .map_err(|_| "hot-patch driver thread panicked")?;
    app?;
    driver_result?;

    let mount_count = mounts.load(Ordering::Acquire);
    if mount_count != expected_mounts {
        return Err(format!("expected {expected_mounts} view mounts, got {mount_count}").into());
    }
    Ok(JourneyCheck::pass(
        name,
        format!(
            "PID {} retained task state, {mount_count} mounts, original pixels restored, 0 idle frames",
            std::process::id()
        ),
    ))
}

fn exercise_patch(
    driver: &HeadlessControl,
    id: WindowId,
    output: &HeadlessOutput,
    probe: &Mutex<HeadlessProbeState>,
    mode: PatchMode,
) -> Result<()> {
    driver.advance_by(STEP)?;
    driver.wait_until_idle(id)?;

    let task_center = {
        let guard = probe.lock().map_err(|_| "hot-patch probe poisoned")?;
        let ui = guard.ui.as_ref().ok_or("hot-patch UI snapshot missing")?;
        let node = ui
            .nodes
            .iter()
            .find(|n| n.debug_name.as_deref() == Some("toggle-task-2"))
            .ok_or("toggle-task-2 missing before hot patch")?;
        rect_center(node.bounds)
    };

    driver.pointer_moved(id, task_center, None)?;
    driver.pointer_button(id, PointerButton::Primary, true, task_center, None)?;
    driver.pointer_button(id, PointerButton::Primary, false, task_center, None)?;
    // Hover belongs to the replaced view. Compare the same neutral pointer state.
    driver.pointer_moved(id, oxiview::Point::new(4.0, 4.0), None)?;
    advance_frames(driver, id, 16)?;

    let counters = || -> Result<_> {
        let state = probe.lock().map_err(|_| "hot-patch probe poisoned")?;
        Ok((state.clicks, state.completed))
    };
    let before = counters()?;
    if before.0 == 0 || before.1 < 2 {
        return Err("expected task state mutation before hot patch".into());
    }

    let initial = output.snapshot()?;
    let digest = initial
        .scene_digest()
        .ok_or("no board frame before hot patch")?;
    let mut presents = initial.presents;
    match mode {
        PatchMode::Simulated => hot::simulate_patch(),
        PatchMode::Live => {
            let (tx, rx) = mpsc::channel();
            let _listener = hot::on_patch(move || {
                let _ = tx.send(());
            });
            wait_for_patch(&rx, "Edit the board heading in view.rs and save.")?;
            let changed = settled_frame(driver, id, output, presents)?;
            let updated = changed.scene_digest().ok_or("no board frame after edit")?;
            if updated == digest {
                return Err("dx applied a patch but the rendered board did not change".into());
            }
            if counters()? != before {
                return Err("host-owned task state changed after the live edit".into());
            }
            presents = changed.presents;
            wait_for_patch(&rx, "Restore the original heading and save.")?;
        }
    }
    let restored = settled_frame(driver, id, output, presents)?;
    let after = counters()?;
    if after != before {
        return Err(
            format!("task counters changed across hot patch from {before:?} to {after:?}").into(),
        );
    }
    if restored.scene_digest() != Some(digest) {
        return Err("the unchanged task board rendered differently after remount".into());
    }
    Ok(())
}

#[expect(
    clippy::print_stdout,
    reason = "prompt the operator when the live driver is ready"
)]
fn wait_for_patch(rx: &mpsc::Receiver<()>, action: &str) -> Result<()> {
    println!("[dx] PID {}. {action}", std::process::id());
    rx.recv_timeout(EDIT_TIMEOUT)
        .map_err(|_| "no live dx patch arrived within 120 seconds".into())
}

fn settled_frame(
    driver: &HeadlessControl,
    id: WindowId,
    output: &HeadlessOutput,
    presents_before: u64,
) -> Result<Output> {
    driver.wait_until_idle(id)?;
    driver.advance_by(STEP)?;
    output
        .wait_frame_timeout(presents_before, WAIT)?
        .ok_or("no frame presented after hot patch")?;

    advance_frames(driver, id, 10)?;
    let settled_frames = driver.counters(id)?.frames;
    advance_frames(driver, id, 8)?;
    if driver.counters(id)?.frames != settled_frames {
        return Err("hot-patched window did not settle to 0 idle frames".into());
    }

    Ok(output.snapshot()?)
}

fn advance_frames(driver: &HeadlessControl, id: WindowId, count: usize) -> Result<()> {
    for _ in 0..count {
        driver.advance_by(STEP)?;
        driver.wait_until_idle(id)?;
    }
    Ok(())
}

fn rect_center(rect: oxiview::Rect) -> oxiview::Point {
    let [left, top, right, bottom] = rect.edges();
    oxiview::Point::new((left + right) * 0.5, (top + bottom) * 0.5)
}

#[cfg(test)]
mod tests {
    #[test]
    fn simulated_hot_patch_preserves_board_signals() {
        super::run(super::PatchMode::Simulated).expect("hot-patch journey should pass");
    }
}
