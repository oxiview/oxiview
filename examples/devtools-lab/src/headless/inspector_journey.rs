//! Multi-window headless Inspector journey: shortcut open, Elements highlight,
//! pick mode, Signals trigger trace, Performance Chrome trace export, and idle settlement.

use crate::{
    Result,
    headless::JourneyCheck,
    host::{HeadlessProbeState, build_app_window},
};
use oxiview::{
    AppError, AppRunOptions, Point, Rect, Size, UiTree,
    desktop::{FilePanelKind, KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowId},
    devtools::{
        DevtoolsOptions,
        inspector::{InspectorSnapshot, InspectorTab, InspectorView},
    },
    headless::{
        HeadlessControl, HeadlessOutput, HeadlessPlatform, run_headless_multi_window_with_options,
    },
    input::{InspectOptions, InspectSnapshot},
    reactive::signal,
};
use oxiview_platform_headless::KeyTransition;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(10);
const INSPECTOR_SIZE: Size = Size::new(960.0, 640.0);

struct Session {
    driver: HeadlessControl,
    target_id: WindowId,
    target_output: HeadlessOutput,
    probe: Arc<Mutex<HeadlessProbeState>>,
    worker: Option<thread::JoinHandle<()>>,
    done: mpsc::Receiver<std::result::Result<(), AppError>>,
}

impl Session {
    fn start() -> Result<Self> {
        let probe = Arc::new(Mutex::new(HeadlessProbeState::default()));
        let probe_for_window = Arc::clone(&probe);
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        let options = AppRunOptions::new()
            .with_devtools(DevtoolsOptions::new().with_inspector_size(INSPECTOR_SIZE));
        let window = build_app_window(Some(probe_for_window));

        let worker = thread::spawn(move || {
            let result = match HeadlessPlatform::new(STEP) {
                Ok((platform, driver)) => run_headless_multi_window_with_options(
                    platform,
                    options,
                    vec![window],
                    move |_, windows| {
                        let _ = ready_tx.send((driver, windows[0].clone()));
                        Ok(())
                    },
                ),
                Err(error) => Err(AppError::Platform(error.into())),
            };
            let _ = done_tx.send(result);
        });

        let (driver, (target_id, target_output)) = ready_rx
            .recv_timeout(WAIT)
            .map_err(|_| "headless session failed to start target window")?;
        driver.advance_by(STEP)?;
        driver.wait_until_idle(target_id)?;

        Ok(Self {
            driver,
            target_id,
            target_output,
            probe,
            worker: Some(worker),
            done: done_rx,
        })
    }

    fn toggle_inspector(&self) -> Result<()> {
        #[cfg(target_os = "macos")]
        let modifiers = KeyModifiers {
            meta: true,
            alt: true,
            control: false,
            shift: false,
        };
        #[cfg(not(target_os = "macos"))]
        let modifiers = KeyModifiers {
            meta: false,
            alt: false,
            control: true,
            shift: true,
        };
        self.driver.key_transition(
            self.target_id,
            KeyTransition {
                code: KeyCode::KeyI,
                logical: LogicalKey::Character("i".to_owned()),
                modifiers,
                pressed: true,
                repeat: false,
                timestamp: None,
            },
        )?;
        self.driver.wait_until_idle(self.target_id)?;
        self.driver.advance_by(STEP)?;
        Ok(())
    }

    fn wait_for_window(&self, id: WindowId) -> Result<()> {
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if self.driver.counters(id).is_ok() {
                self.driver.advance_by(STEP)?;
                let _ = self.driver.wait_until_idle(id);
                return Ok(());
            }
            let _ = self.driver.advance_by(STEP);
            thread::yield_now();
        }
        Err(format!("window {id:?} did not open in time").into())
    }

    fn wait_for_window_closed(&self, id: WindowId) -> Result<()> {
        let deadline = Instant::now() + WAIT;
        while Instant::now() < deadline {
            if self.driver.wait_until_idle(id).is_err() {
                return Ok(());
            }
            let _ = self.driver.advance_by(STEP);
            thread::yield_now();
        }
        Err(format!("window {id:?} did not close in time").into())
    }

    fn click(&self, window: WindowId, point: Point) -> Result<()> {
        self.driver.pointer_moved(window, point, None)?;
        self.driver
            .pointer_button(window, PointerButton::Primary, true, point, None)?;
        self.driver
            .pointer_button(window, PointerButton::Primary, false, point, None)?;
        self.driver.advance_by(STEP)?;
        let _ = self.driver.wait_until_idle(window);
        Ok(())
    }

    fn sync_both(&self, inspector_id: WindowId) -> Result<()> {
        self.driver.advance_by(STEP)?;
        self.driver.wait_until_idle(self.target_id)?;
        self.driver.advance_by(STEP)?;
        self.driver.wait_until_idle(inspector_id)?;
        Ok(())
    }

    fn probe_state(&self) -> Result<HeadlessProbeState> {
        self.probe
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| "probe lock poisoned".into())
    }

    fn finish(mut self) -> Result<()> {
        let _ = self.driver.request_user_close(self.target_id);
        let _ = self.driver.advance_by(STEP);
        let result = self
            .done
            .recv_timeout(WAIT)
            .map_err(|_| "headless session timed out on shutdown")?;
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "headless session worker thread panicked")?;
        }
        result?;
        Ok(())
    }
}

/// Executes the Inspector multi-window journey and returns the verified check list.
pub(crate) fn run() -> Result<Vec<JourneyCheck>> {
    let mut checks = Vec::new();
    let session = Session::start()?;
    let inspector_id = WindowId::new(2);

    session.toggle_inspector()?;
    session.wait_for_window(inspector_id)?;
    session.sync_both(inspector_id)?;
    checks.push(JourneyCheck::pass(
        "inspector-open",
        format!("opened Inspector window ({inspector_id:?}) via shortcut"),
    ));

    let target_ui = session
        .probe_state()?
        .ui
        .ok_or("target UI snapshot missing")?;

    checks.push(verify_elements_highlight(
        &session,
        inspector_id,
        &target_ui,
    )?);
    checks.push(verify_pick_mode(&session, inspector_id, &target_ui)?);
    checks.push(verify_signals_and_trace_export(
        &session,
        inspector_id,
        &target_ui,
    )?);
    checks.push(verify_idle_settlement(&session, inspector_id)?);

    session.toggle_inspector()?;
    session.wait_for_window_closed(inspector_id)?;
    session.finish()?;
    Ok(checks)
}

fn verify_elements_highlight(
    session: &Session,
    inspector_id: WindowId,
    target_ui: &InspectSnapshot,
) -> Result<JourneyCheck> {
    let before_digest = session
        .target_output
        .snapshot()?
        .scene_digest()
        .ok_or("target initial Scene digest missing")?;

    let inspector_layout = layout_inspector_tab(target_ui, InspectorTab::Elements)?;
    let row_center = find_semantic_center(&inspector_layout, "board-header")?;
    session.click(inspector_id, row_center)?;
    session.sync_both(inspector_id)?;

    let highlighted_digest = session
        .target_output
        .snapshot()?
        .scene_digest()
        .ok_or("target highlighted Scene digest missing")?;

    if before_digest == highlighted_digest {
        return Err(
            "selecting node in Elements did not paint highlight overlay in target Scene".into(),
        );
    }
    Ok(JourneyCheck::pass(
        "elements-highlight",
        "selected `board-header` in Elements and verified target Scene highlight digest change",
    ))
}

fn verify_pick_mode(
    session: &Session,
    inspector_id: WindowId,
    target_ui: &InspectSnapshot,
) -> Result<JourneyCheck> {
    let inspector_layout = layout_inspector_tab(target_ui, InspectorTab::Elements)?;
    let pick_btn = find_exact_semantic_center(&inspector_layout, "Pick Element")?;
    session.click(inspector_id, pick_btn)?;
    session.sync_both(inspector_id)?;

    let before_clicks = session.probe_state()?.clicks;
    let toggle_center = find_debug_center(target_ui, "toggle-task-2")?;
    session.click(session.target_id, toggle_center)?;
    session.sync_both(inspector_id)?;

    let after_clicks = session.probe_state()?.clicks;
    if after_clicks != before_clicks {
        return Err(format!(
            "pick mode invoked app pointer handler (clicks {before_clicks} -> {after_clicks})"
        )
        .into());
    }
    Ok(JourneyCheck::pass(
        "pick-mode",
        "clicked `toggle-task-2` under Pick Mode without invoking app pointer handler (clicks=0)",
    ))
}

fn verify_signals_and_trace_export(
    session: &Session,
    inspector_id: WindowId,
    target_ui: &InspectSnapshot,
) -> Result<JourneyCheck> {
    let elements_layout = layout_inspector_tab(target_ui, InspectorTab::Elements)?;
    let signals_tab_pt = find_exact_semantic_center(&elements_layout, "Signals")?;
    session.click(inspector_id, signals_tab_pt)?;
    session.sync_both(inspector_id)?;

    let signals_layout = layout_inspector_tab(target_ui, InspectorTab::Signals)?;
    let start_trace_pt = find_exact_semantic_center(&signals_layout, "Start Trace")?;
    session.click(inspector_id, start_trace_pt)?;
    session.sync_both(inspector_id)?;

    // Toggle task 2 to emit reactive trigger trace events with causing-signal attribution.
    let toggle_center = find_debug_center(target_ui, "toggle-task-2")?;
    session.click(session.target_id, toggle_center)?;
    session.sync_both(inspector_id)?;
    let after_toggle = session.probe_state()?;
    if after_toggle.clicks == 0 || after_toggle.completed < 2 {
        return Err(format!(
            "task toggle did not update board state (clicks={}, completed={})",
            after_toggle.clicks, after_toggle.completed
        )
        .into());
    }

    // Switch to Performance, enable profiling, trigger a frame, and export Chrome trace JSON.
    let perf_tab_pt = find_exact_semantic_center(&signals_layout, "Performance")?;
    session.click(inspector_id, perf_tab_pt)?;
    session.sync_both(inspector_id)?;

    let perf_layout = layout_inspector_tab(target_ui, InspectorTab::Performance)?;
    let start_prof_pt = find_exact_semantic_center(&perf_layout, "Start Profiling")?;
    session.click(inspector_id, start_prof_pt)?;
    session.sync_both(inspector_id)?;

    let add_center = find_debug_center(target_ui, "add-task-button")?;
    session.click(session.target_id, add_center)?;
    session.sync_both(inspector_id)?;

    let export_pt = find_exact_semantic_center(&perf_layout, "Export Trace")?;
    session.click(inspector_id, export_pt)?;
    session.sync_both(inspector_id)?;

    let trace_path = export_and_validate_chrome_trace(session, inspector_id)?;
    Ok(JourneyCheck::pass(
        "signals-and-chrome-trace",
        format!(
            "recorded reactive triggers with causing signals and exported valid Chrome trace to {}",
            trace_path.display()
        ),
    ))
}

fn export_and_validate_chrome_trace(session: &Session, inspector_id: WindowId) -> Result<PathBuf> {
    let requests = session.driver.file_panel_requests(inspector_id)?;
    let save_req = requests
        .last()
        .ok_or("Export Trace did not emit a FilePanelRequest")?;
    if !matches!(save_req.kind, FilePanelKind::Save { .. }) {
        return Err("Export Trace did not request a Save file panel".into());
    }

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask");
    std::fs::create_dir_all(&out_dir)?;
    let trace_path = out_dir.join("devtools-lab-trace.json");
    let _ = std::fs::remove_file(&trace_path);

    session
        .driver
        .file_panel_reply(inspector_id, save_req.id, Ok(Some(trace_path.clone())))?;
    session.sync_both(inspector_id)?;

    let raw = std::fs::read_to_string(&trace_path)?;
    let parsed: serde_json::Value = serde_json::from_str(&raw)?;
    let events = parsed
        .get("traceEvents")
        .and_then(|v| v.as_array())
        .ok_or("Chrome trace JSON missing `traceEvents` array")?;
    let frame_events = events
        .iter()
        .filter(|e| e.get("cat").and_then(|v| v.as_str()) == Some("oxiview.frame"))
        .count();
    let reactive_with_cause = events
        .iter()
        .filter(|e| {
            e.get("cat").and_then(|v| v.as_str()) == Some("oxiview.reactive")
                && e.get("args")
                    .and_then(|a| a.get("causes"))
                    .and_then(|c| c.as_array())
                    .is_some_and(|arr| !arr.is_empty())
        })
        .count();

    if frame_events == 0 {
        return Err("Chrome trace JSON contained zero `oxiview.frame` events".into());
    }
    if reactive_with_cause == 0 {
        return Err("Chrome trace JSON contained zero reactive events with causing signals".into());
    }
    Ok(trace_path)
}

fn verify_idle_settlement(session: &Session, inspector_id: WindowId) -> Result<JourneyCheck> {
    // Allow the 180 ms progress-bar transition and pending snapshot push to finish.
    for _ in 0..20 {
        session.driver.advance_by(STEP)?;
        session.driver.wait_until_idle(session.target_id)?;
        session.driver.wait_until_idle(inspector_id)?;
    }

    let target_before = session.driver.counters(session.target_id)?.frames;
    let inspector_before = session.driver.counters(inspector_id)?.frames;
    for _ in 0..10 {
        session.driver.advance_by(STEP)?;
        session.driver.wait_until_idle(session.target_id)?;
        session.driver.wait_until_idle(inspector_id)?;
    }
    let target_after = session.driver.counters(session.target_id)?.frames;
    let inspector_after = session.driver.counters(inspector_id)?.frames;

    if target_after != target_before || inspector_after != inspector_before {
        return Err(format!(
            "windows did not settle to 0 idle frames (target +{t}, inspector +{i})",
            t = target_after.saturating_sub(target_before),
            i = inspector_after.saturating_sub(inspector_before),
        )
        .into());
    }
    Ok(JourneyCheck::pass(
        "idle-settlement",
        "target and Inspector windows both scheduled 0 frames across 10 idle intervals",
    ))
}

/// Computes exact Inspector UI layout bounds using `InspectorView` at `INSPECTOR_SIZE`.
fn layout_inspector_tab(target_ui: &InspectSnapshot, tab: InspectorTab) -> Result<InspectSnapshot> {
    let mut tree = UiTree::new()?;
    let mut snap = InspectorSnapshot::empty(WindowId::new(1));
    snap.ui = target_ui.clone();
    let snap_sig = signal(snap)?;
    let tab_sig = signal(tab)?;
    let view = InspectorView::new(snap_sig).active_tab(tab_sig).view();
    let root = tree.root();
    tree.mount(root, view)?;
    tree.flush_updates(INSPECTOR_SIZE, |_, _, _| {})?;
    tree.layout(INSPECTOR_SIZE)?;
    Ok(tree.inspect(InspectOptions::default()))
}

fn rect_center(rect: Rect) -> Point {
    let [left, top, right, bottom] = rect.edges();
    Point::new((left + right) * 0.5, (top + bottom) * 0.5)
}

fn find_exact_semantic_center(snapshot: &InspectSnapshot, exact: &str) -> Result<Point> {
    snapshot
        .nodes
        .iter()
        .find(|n| n.semantic_name.as_deref() == Some(exact))
        .map(|n| rect_center(n.bounds))
        .ok_or_else(|| format!("node with exact semantic name `{exact}` not found").into())
}

fn find_semantic_center(snapshot: &InspectSnapshot, needle: &str) -> Result<Point> {
    snapshot
        .nodes
        .iter()
        .find(|n| {
            n.semantic_name
                .as_deref()
                .is_some_and(|name| name.contains(needle))
        })
        .map(|n| rect_center(n.bounds))
        .ok_or_else(|| format!("node with semantic name containing `{needle}` not found").into())
}

fn find_debug_center(snapshot: &InspectSnapshot, debug_name: &str) -> Result<Point> {
    snapshot
        .nodes
        .iter()
        .find(|n| n.debug_name.as_deref() == Some(debug_name))
        .map(|n| rect_center(n.bounds))
        .ok_or_else(|| format!("node with debug_name `{debug_name}` not found").into())
}
