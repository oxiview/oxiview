//! Event recording -> `.oxirec.json` round-trip -> `replay_headless` Scene digest parity check.

use crate::{
    Result,
    headless::JourneyCheck,
    host::{WINDOW_SIZE, build_managed_window, window_attributes},
};
use oxiview::{
    AppRunOptions, Point, Rect, UiTree,
    desktop::{PointerButton, TextCommitKind, TextInputEdit, TextInputEvent, WindowId},
    devtools::{
        recording::{EventRecording, SceneDigest},
        replay_headless,
    },
    headless::{HeadlessControl, HeadlessOutput, HeadlessPlatform, run_headless_with_options},
    input::{InspectOptions, InspectSnapshot},
};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

const STEP: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(10);

/// Records a scripted DevTools Lab session, round-trips `.oxirec.json`, replays it
/// via `replay_headless`, and asserts identical final Scene digests.
pub(crate) fn run() -> Result<Vec<JourneyCheck>> {
    let layout = board_initial_layout()?;
    let field_center = find_debug_center(&layout, "task-title-field")?;
    let add_center = find_debug_center(&layout, "add-task-button")?;
    let row_center = find_debug_center(&layout, "toggle-task-2")?;

    let sink: Arc<Mutex<Option<EventRecording>>> = Arc::new(Mutex::new(None));
    let sink_for_window = Arc::clone(&sink);
    let (platform, driver) = HeadlessPlatform::new(STEP)?;
    let (ready_tx, ready_rx) = mpsc::channel::<(WindowId, HeadlessOutput)>();
    let (digest_tx, digest_rx) = mpsc::channel::<Result<SceneDigest>>();

    let driver_thread = thread::spawn(move || {
        let outcome =
            drive_recorded_session(&driver, &ready_rx, field_center, add_center, row_center);
        let _ = digest_tx.send(outcome);
    });

    let options = AppRunOptions::new().with_event_recording(true);
    run_headless_with_options(
        platform,
        options,
        window_attributes(),
        move || build_managed_window(Some(sink_for_window)),
        move |_, id, output| {
            let _ = ready_tx.send((id, output));
            Ok(())
        },
    )?;

    driver_thread
        .join()
        .map_err(|_| "recording driver thread panicked")?;
    let live_digest = digest_rx
        .recv_timeout(WAIT)
        .map_err(|_| "missing live session digest")??;

    let recording = sink
        .lock()
        .map_err(|_| "recording sink lock poisoned")?
        .take()
        .ok_or("event recording sink did not capture a recording")?;

    let json = recording.to_json()?;
    let parsed = EventRecording::from_json(&json)?;
    if parsed.events.is_empty() {
        return Err("recorded .oxirec.json session contained zero events".into());
    }

    let report = replay_headless(&parsed, |_| build_managed_window(None))?;
    let replay_digest = report
        .final_scene_digests
        .values()
        .next()
        .copied()
        .ok_or("replay report missing final SceneDigest")?;
    if replay_digest != live_digest {
        return Err(format!(
            "replay digest mismatch: live={live_digest:?}, replay={replay_digest:?}"
        )
        .into());
    }

    Ok(vec![JourneyCheck::pass(
        "record-and-replay",
        format!(
            "recorded {} events, round-tripped v1 .oxirec.json, and matched replay SceneDigest",
            parsed.events.len()
        ),
    )])
}

fn drive_recorded_session(
    driver: &HeadlessControl,
    ready_rx: &mpsc::Receiver<(WindowId, HeadlessOutput)>,
    field_center: Point,
    add_center: Point,
    row_center: Point,
) -> Result<SceneDigest> {
    let (id, output) = ready_rx
        .recv_timeout(WAIT)
        .map_err(|_| "recorded session failed to open")?;
    output.wait_frame_timeout(0, WAIT)?;
    driver.wait_until_idle(id)?;

    // Focus the composer text field and commit an IME string.
    click(driver, id, field_center)?;
    driver.advance_to(Duration::from_millis(16))?;
    driver.wait_until_idle(id)?;
    if let Some(snapshot) = driver.text_input_snapshot(id)? {
        driver.text_input(
            id,
            TextInputEvent {
                session: snapshot.session,
                revision: snapshot.revision,
                sequence: 1,
                timestamp: Duration::from_millis(16),
                edit: TextInputEdit::Commit {
                    range: 0..0,
                    text: "Ship M11".into(),
                    kind: TextCommitKind::Composition,
                },
            },
        )?;
        driver.wait_until_idle(id)?;
    }

    // Add the new task and toggle task 2.
    driver.advance_to(Duration::from_millis(32))?;
    click(driver, id, add_center)?;
    driver.advance_to(Duration::from_millis(48))?;
    click(driver, id, row_center)?;

    // Advance past the 180 ms progress animation and emit a final pointer move so
    // `recording.duration_us` matches the settled timestamp during replay.
    driver.advance_to(Duration::from_millis(320))?;
    driver.wait_until_idle(id)?;
    driver.pointer_moved(id, row_center, Some(Duration::from_millis(320)))?;
    driver.wait_until_idle(id)?;
    driver.advance_to(Duration::from_millis(336))?;
    driver.wait_until_idle(id)?;

    let digest = output
        .snapshot()?
        .scene_digest()
        .ok_or("live recorded session missing final SceneDigest")?;
    driver.request_user_close(id)?;
    Ok(digest)
}

fn click(driver: &HeadlessControl, id: WindowId, point: Point) -> Result<()> {
    driver.pointer_moved(id, point, None)?;
    driver.wait_until_idle(id)?;
    driver.pointer_button(id, PointerButton::Primary, true, point, None)?;
    driver.wait_until_idle(id)?;
    driver.pointer_button(id, PointerButton::Primary, false, point, None)?;
    driver.wait_until_idle(id)?;
    Ok(())
}

fn board_initial_layout() -> Result<InspectSnapshot> {
    let mut window = build_managed_window(None)?;
    let tree: &mut UiTree = window.tree_mut();
    tree.flush_updates(WINDOW_SIZE, |_, _, _| {})?;
    tree.layout(WINDOW_SIZE)?;
    Ok(tree.inspect(InspectOptions::default()))
}

fn find_debug_center(snapshot: &InspectSnapshot, debug_name: &str) -> Result<Point> {
    snapshot
        .nodes
        .iter()
        .find(|n| n.debug_name.as_deref() == Some(debug_name))
        .map(|n| rect_center(n.bounds))
        .ok_or_else(|| format!("node `{debug_name}` missing in initial board layout").into())
}

fn rect_center(rect: Rect) -> Point {
    let [left, top, right, bottom] = rect.edges();
    Point::new((left + right) * 0.5, (top + bottom) * 0.5)
}

#[cfg(test)]
mod tests {
    #[test]
    fn record_and_replay_journey_matches_digest() {
        super::run().expect("replay journey should pass");
    }
}
