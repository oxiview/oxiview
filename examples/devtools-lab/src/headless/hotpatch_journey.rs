//! Simulated hot-patch state survival and idle-settlement verification.

use crate::{Result, headless::JourneyCheck};

/// Verifies that `oxiview::hot::simulate_patch()` remounts the task-board view
/// while preserving host-owned signals and settling back to zero idle frames.
#[cfg(feature = "hot-patch")]
pub(crate) fn run() -> Result<JourneyCheck> {
    use crate::{
        host::{HeadlessProbeState, LabHost, window_attributes},
        model::BoardState,
        view::build_board_view,
    };
    use oxiview::{
        AppWindow,
        desktop::{PointerButton, WindowId},
        headless::{HeadlessOutput, HeadlessPlatform, run_headless_multi_window},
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
    let (err_tx, err_rx) = mpsc::channel::<Result<()>>();
    let probe_for_driver = Arc::clone(&probe);

    let driver_thread = thread::spawn(move || {
        let result = (|| -> Result<()> {
            let (id, output) = ready_rx
                .recv_timeout(WAIT)
                .map_err(|_| "hot-patch window failed to start")?;
            driver.advance_by(STEP)?;
            driver.wait_until_idle(id)?;

            let task_center = {
                let guard = probe_for_driver
                    .lock()
                    .map_err(|_| "hot-patch probe poisoned")?;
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
            for _ in 0..16 {
                driver.advance_by(STEP)?;
                driver.wait_until_idle(id)?;
            }

            let before = probe_for_driver
                .lock()
                .map_err(|_| "hot-patch probe poisoned")?
                .clone();
            if before.clicks == 0 || before.completed < 2 {
                return Err("expected task state mutation before hot patch".into());
            }

            let presents_before = output.snapshot()?.presents;
            oxiview::hot::simulate_patch();
            driver.wait_until_idle(id)?;
            driver.advance_by(STEP)?;
            output.wait_frame_timeout(presents_before, WAIT)?;

            for _ in 0..10 {
                driver.advance_by(STEP)?;
                driver.wait_until_idle(id)?;
            }
            let settled_frames = driver.counters(id)?.frames;
            for _ in 0..8 {
                driver.advance_by(STEP)?;
                driver.wait_until_idle(id)?;
            }
            if driver.counters(id)?.frames != settled_frames {
                return Err("hot-patched window did not settle to 0 idle frames".into());
            }

            let after = probe_for_driver
                .lock()
                .map_err(|_| "hot-patch probe poisoned")?
                .clone();
            if after.clicks != before.clicks || after.completed != before.completed {
                return Err(format!(
                    "host-owned signals lost across hot patch: before=({}, {}), after=({}, {})",
                    before.clicks, before.completed, after.clicks, after.completed
                )
                .into());
            }

            driver.request_user_close(id)?;
            Ok(())
        })();
        let _ = err_tx.send(result);
    });

    run_headless_multi_window(platform, vec![window], move |_ctx, windows| {
        let _ = ready_tx.send(windows[0].clone());
        Ok(())
    })?;
    driver_thread
        .join()
        .map_err(|_| "hot-patch driver thread panicked")?;
    err_rx
        .recv_timeout(WAIT)
        .map_err(|_| "missing hot-patch result")??;

    let mount_count = mounts.load(Ordering::Acquire);
    if mount_count < 2 {
        return Err(format!("expected view remount on simulate_patch, got {mount_count}").into());
    }
    Ok(JourneyCheck::pass(
        "simulated-hot-patch",
        format!(
            "remounted view ({mount_count} mounts), preserved host signals, and settled to 0 idle frames"
        ),
    ))
}

#[cfg(feature = "hot-patch")]
fn rect_center(rect: oxiview::Rect) -> oxiview::Point {
    let [left, top, right, bottom] = rect.edges();
    oxiview::Point::new((left + right) * 0.5, (top + bottom) * 0.5)
}

#[cfg(all(test, feature = "hot-patch"))]
mod tests {
    #[test]
    fn simulated_hot_patch_preserves_board_signals() {
        super::run().expect("hot-patch journey should pass");
    }
}

/// Reports a skipped check when compiled without `--features hot-patch`.
#[cfg(not(feature = "hot-patch"))]
pub(crate) fn run() -> Result<JourneyCheck> {
    Ok(JourneyCheck::skip(
        "simulated-hot-patch",
        "compile with `--features hot-patch` to exercise simulate_patch() remount",
    ))
}
