//! Headless multi-window acceptance tests for the in-process Inspector and app wiring.

use super::{
    DevtoolsOptions,
    inspector_host::{TestInspectorProbe, set_test_probe},
};
use crate::{
    AppRunOptions, AppWindow, HeadlessControl, HeadlessOutput, HeadlessPlatform,
    run_headless_multi_window_with_options,
};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{NodeSemantics, PointerEventKind, SemanticRole, UiTree, View, node};
use oxiview_devtools::{
    inspector::InspectorSnapshot,
    recording::{RecordedSize, RecordedSystemAppearance},
};
use oxiview_platform::{
    FilePanelKind, KeyCode, KeyModifiers, LogicalKey, PhysicalSize, PointerButton,
    SystemAppearance, SystemPreferences, WindowAttributes, WindowId,
};
use oxiview_platform_headless::KeyTransition;
use oxiview_reactive::{effect, memo, signal};
use oxiview_style::{Display, LayoutPatch, Length, StylePatch};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

static TEST_SERIAL: Mutex<()> = Mutex::new(());
const STEP: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(5);

struct ProbeGuard {
    probe: Arc<TestInspectorProbe>,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl ProbeGuard {
    fn acquire() -> Self {
        let lock = TEST_SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let probe = Arc::new(TestInspectorProbe {
            inspector_ui: Mutex::new(None),
            received_snapshot: Mutex::new(None),
        });
        set_test_probe(Some(Arc::clone(&probe)));
        Self { probe, _lock: lock }
    }

    fn inspector_ui(&self) -> Option<oxiview_core::InspectSnapshot> {
        self.probe.inspector_ui.lock().ok()?.clone()
    }

    fn received_snapshot(&self) -> Option<InspectorSnapshot> {
        self.probe.received_snapshot.lock().ok()?.clone()
    }
}

impl Drop for ProbeGuard {
    fn drop(&mut self) {
        set_test_probe(None);
    }
}

struct MultiWindowHarness {
    driver: HeadlessControl,
    target_id: WindowId,
    target_output: HeadlessOutput,
    worker: Option<thread::JoinHandle<()>>,
    done: mpsc::Receiver<Result<(), crate::AppError>>,
}

impl MultiWindowHarness {
    fn start(
        options: AppRunOptions,
        build: impl FnOnce(crate::AppContext, &mut UiTree) -> Result<View, oxiview_window::Error>
        + Send
        + 'static,
    ) -> Self {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let attrs = WindowAttributes {
            title: "Target App".to_owned(),
            logical_size: Size::new(480.0, 320.0),
            resize_timeout: Duration::from_millis(50),
        };
        let window = AppWindow::try_view(attrs, build);
        let worker = thread::spawn(move || {
            let (platform, driver) = HeadlessPlatform::new(STEP).unwrap();
            let result = run_headless_multi_window_with_options(
                platform,
                options,
                vec![window],
                move |_, windows| {
                    let _ = ready_tx.send((driver, windows[0].clone()));
                    Ok(())
                },
            );
            let _ = done_tx.send(result);
        });
        let (driver, (target_id, target_output)) = ready_rx.recv_timeout(WAIT).unwrap();
        let harness = Self {
            driver,
            target_id,
            target_output,
            worker: Some(worker),
            done: done_rx,
        };
        harness.driver.advance_by(STEP).unwrap();
        harness.driver.wait_until_idle(harness.target_id).unwrap();
        harness
    }

    fn send_toggle_shortcut(&self) {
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
        self.driver
            .key_transition(
                self.target_id,
                KeyTransition {
                    code: KeyCode::KeyI,
                    logical: LogicalKey::Character("i".to_owned()),
                    modifiers,
                    pressed: true,
                    repeat: false,
                    timestamp: None,
                },
            )
            .unwrap();
        self.driver.wait_until_idle(self.target_id).unwrap();
        self.driver.advance_by(STEP).unwrap();
    }

    fn wait_for_window(&self, id: WindowId) {
        let deadline = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < deadline {
            if self.driver.counters(id).is_ok() {
                self.driver.advance_by(STEP).unwrap();
                let _ = self.driver.wait_until_idle(id);
                return;
            }
            let _ = self.driver.advance_by(STEP);
            std::thread::yield_now();
        }
        panic!("window {id:?} did not open in time");
    }

    fn wait_for_window_closed(&self, id: WindowId) {
        let deadline = std::time::Instant::now() + WAIT;
        while std::time::Instant::now() < deadline {
            if self.driver.wait_until_idle(id).is_err() {
                return;
            }
            let _ = self.driver.advance_by(STEP);
            std::thread::yield_now();
        }
        panic!("window {id:?} did not close in time");
    }

    fn click(&self, window: WindowId, point: Point) {
        self.driver
            .pointer_button(window, PointerButton::Primary, true, point, None)
            .unwrap();
        self.driver
            .pointer_button(window, PointerButton::Primary, false, point, None)
            .unwrap();
        self.driver.advance_by(STEP).unwrap();
        let _ = self.driver.wait_until_idle(window);
    }

    fn finish(mut self) {
        let _ = self.driver.request_user_close(self.target_id);
        let _ = self.driver.advance_by(STEP);
        let result = self.done.recv_timeout(WAIT).unwrap();
        if let Some(worker) = self.worker.take() {
            worker.join().unwrap();
        }
        result.unwrap();
    }
}

fn rect_center(rect: Rect) -> Point {
    let [left, top, right, bottom] = rect.edges();
    Point::new((left + right) * 0.5, (top + bottom) * 0.5)
}

fn find_semantic_center(probe: &ProbeGuard, needle: &str) -> Point {
    let ui = probe.inspector_ui().expect("inspector UI snapshot missing");
    let node = ui
        .nodes
        .iter()
        .find(|n| {
            n.semantic_name
                .as_deref()
                .is_some_and(|name| name.contains(needle))
        })
        .unwrap_or_else(|| panic!("no inspector node with semantic name containing `{needle}`"));
    rect_center(node.bounds)
}

fn build_target_app(
    clicks: Arc<AtomicUsize>,
) -> impl FnOnce(crate::AppContext, &mut UiTree) -> Result<View, oxiview_window::Error> {
    move |_ctx, _tree| {
        let count = signal(0_u32).map_err(|e| oxiview_window::Error::Application(e.to_string()))?;
        let _ = count.set_label("counter");
        let doubled = memo(move || Ok(count.get()? * 2))
            .map_err(|e| oxiview_window::Error::Application(e.to_string()))?;
        let _ = doubled.set_label("doubled_counter");

        Ok(node()
            .debug_name("app-root")
            .semantics(NodeSemantics::new(SemanticRole::Region, "App Root"))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    display: Some(Display::Flex),
                    width: Some(Length::Points(480.0)),
                    height: Some(Length::Points(320.0)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(
                node()
                    .debug_name("increment-button")
                    .semantics(NodeSemantics::new(SemanticRole::Button, "Increment"))
                    .style_patch(StylePatch {
                        layout: LayoutPatch {
                            width: Some(Length::Points(160.0)),
                            height: Some(Length::Points(48.0)),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .on_pointer(move |event, _, _| {
                        if event.kind == PointerEventKind::Down {
                            clicks.fetch_add(1, Ordering::SeqCst);
                            let _ = count.update(|v| *v += 1);
                        }
                    })
                    .child(crate::text("0", crate::TextStyle::default()).on_binding(
                        move |id, sender| {
                            let eff = effect(move || {
                                let value = doubled.get()?;
                                sender
                                    .update(id, move |tree| {
                                        tree.set_text(id, format!("Count: {value}"))
                                    })
                                    .map_err(|e| {
                                        oxiview_reactive::ReactiveError::User(e.to_string())
                                    })
                            })
                            .map_err(|e| oxiview_core::UiError::View(e.to_string()))?;
                            let _ = eff.set_label("render_counter");
                            Ok(())
                        },
                    )),
            ))
    }
}

fn verify_elements_highlight_and_pick(
    harness: &MultiWindowHarness,
    probe: &ProbeGuard,
    inspector_id: WindowId,
    clicks: &AtomicUsize,
) {
    let snap = probe
        .received_snapshot()
        .expect("inspector did not receive initial snapshot");
    assert!(
        snap.ui
            .nodes
            .iter()
            .any(|n| n.debug_name.as_deref() == Some("increment-button")),
        "target node `increment-button` missing from snapshot"
    );
    let inspector_ui = probe.inspector_ui().expect("inspector UI missing");
    assert!(
        inspector_ui
            .nodes
            .iter()
            .any(|n| n.semantic_name.as_deref() == Some("Elements tree")),
        "Elements tree missing in Inspector"
    );

    let before_digest = harness
        .target_output
        .snapshot()
        .unwrap()
        .scene_digest()
        .expect("target initial image missing");
    let row_center = find_semantic_center(probe, "increment-button");
    harness.click(inspector_id, row_center);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    let highlighted_digest = harness
        .target_output
        .snapshot()
        .unwrap()
        .scene_digest()
        .expect("target highlighted image missing");
    assert_ne!(
        before_digest, highlighted_digest,
        "selecting a node in Inspector must paint the highlight overlay in target Scene"
    );

    let pick_center = find_semantic_center(probe, "Pick Element");
    harness.click(inspector_id, pick_center);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    harness.click(harness.target_id, Point::new(40.0, 20.0));
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();
    assert_eq!(
        clicks.load(Ordering::SeqCst),
        0,
        "pick mode must consume pointer press without invoking app pointer handler"
    );
    let picked_snap = probe.received_snapshot().unwrap();
    assert!(!picked_snap.pick_mode, "pick mode should exit after click");
    assert!(
        picked_snap.selected_node.is_some(),
        "pick mode should select the node under the pointer"
    );
}

fn verify_signals_and_trace_export(
    harness: &MultiWindowHarness,
    probe: &ProbeGuard,
    inspector_id: WindowId,
    clicks: &AtomicUsize,
) {
    let signals_tab = find_semantic_center(probe, "Signals");
    harness.click(inspector_id, signals_tab);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let start_trace = find_semantic_center(probe, "Start Trace");
    harness.click(inspector_id, start_trace);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();

    harness.click(harness.target_id, Point::new(40.0, 20.0));
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();
    assert_eq!(clicks.load(Ordering::SeqCst), 1);

    let signals_snap = probe.received_snapshot().unwrap();
    assert!(
        signals_snap
            .graph
            .signals
            .iter()
            .any(|s| s.label.as_deref() == Some("counter")),
        "labeled signal `counter` missing in Signals graph snapshot"
    );
    assert!(
        !signals_snap.trigger_trace.is_empty(),
        "trigger trace should contain events after clicking the target button"
    );

    let perf_tab = find_semantic_center(probe, "Performance");
    harness.click(inspector_id, perf_tab);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let start_prof = find_semantic_center(probe, "Start Profiling");
    harness.click(inspector_id, start_prof);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();

    harness.click(harness.target_id, Point::new(40.0, 20.0));
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let export_btn = find_semantic_center(probe, "Export Trace");
    harness.click(inspector_id, export_btn);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let requests = harness.driver.file_panel_requests(inspector_id).unwrap();
    let save_req = requests
        .last()
        .expect("Export Trace must emit a FilePanelRequest");
    assert!(matches!(save_req.kind, FilePanelKind::Save { .. }));

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask");
    std::fs::create_dir_all(&out_dir).unwrap();
    let trace_path = out_dir.join("m11-inspector-trace-test.json");
    let _ = std::fs::remove_file(&trace_path);

    harness
        .driver
        .file_panel_reply(inspector_id, save_req.id, Ok(Some(trace_path.clone())))
        .unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let raw_json = std::fs::read_to_string(&trace_path).expect("trace JSON file not written");
    let _ = std::fs::remove_file(&trace_path);
    let parsed: serde_json::Value = serde_json::from_str(&raw_json).expect("invalid JSON");
    assert!(
        parsed
            .get("traceEvents")
            .and_then(|v| v.as_array())
            .is_some_and(|arr| !arr.is_empty()),
        "exported Chrome trace must contain non-empty traceEvents"
    );
}

#[test]
fn devtools_shortcut_toggle_elements_highlight_pick_signals_trace_and_idle() {
    let probe = ProbeGuard::acquire();
    let clicks = Arc::new(AtomicUsize::new(0));
    let options = AppRunOptions::new().with_devtools(DevtoolsOptions::new());
    let harness = MultiWindowHarness::start(options, build_target_app(Arc::clone(&clicks)));

    let inspector_id = WindowId::new(2);
    harness.send_toggle_shortcut();
    harness.wait_for_window(inspector_id);
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    verify_elements_highlight_and_pick(&harness, &probe, inspector_id, &clicks);
    verify_signals_and_trace_export(&harness, &probe, inspector_id, &clicks);

    for _ in 0..16 {
        harness.driver.advance_by(STEP).unwrap();
        harness.driver.wait_until_idle(harness.target_id).unwrap();
        harness.driver.wait_until_idle(inspector_id).unwrap();
    }
    let target_frames_idle = harness.driver.counters(harness.target_id).unwrap().frames;
    let inspector_frames_idle = harness.driver.counters(inspector_id).unwrap().frames;
    for _ in 0..10 {
        harness.driver.advance_by(STEP).unwrap();
        harness.driver.wait_until_idle(harness.target_id).unwrap();
        harness.driver.wait_until_idle(inspector_id).unwrap();
    }
    assert_eq!(
        harness.driver.counters(harness.target_id).unwrap().frames,
        target_frames_idle,
        "target window must schedule zero frames when idle"
    );
    assert_eq!(
        harness.driver.counters(inspector_id).unwrap().frames,
        inspector_frames_idle,
        "inspector window must schedule zero frames when idle"
    );

    harness.send_toggle_shortcut();
    harness.wait_for_window_closed(inspector_id);
    harness.finish();
}

#[test]
fn devtools_menu_toggle_and_recording_export() {
    let probe = ProbeGuard::acquire();
    let clicks = Arc::new(AtomicUsize::new(0));
    let options = AppRunOptions::new().with_devtools(DevtoolsOptions::new());
    let harness = MultiWindowHarness::start(options, build_target_app(Arc::clone(&clicks)));

    let inspector_id = WindowId::new(2);
    harness
        .driver
        .menu_activate(harness.target_id, crate::TOGGLE_INSPECTOR_MENU_ID)
        .unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.wait_for_window(inspector_id);
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let rec_tab = find_semantic_center(&probe, "Recording");
    harness.click(inspector_id, rec_tab);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let start_rec = find_semantic_center(&probe, "Start Recording");
    harness.click(inspector_id, start_rec);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();

    harness.click(harness.target_id, Point::new(40.0, 20.0));
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let save_rec = find_semantic_center(&probe, "Save Recording");
    harness.click(inspector_id, save_rec);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let requests = harness.driver.file_panel_requests(inspector_id).unwrap();
    let save_req = requests
        .last()
        .expect("Save Recording must emit a FilePanelRequest");
    assert!(matches!(save_req.kind, FilePanelKind::Save { .. }));

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask");
    std::fs::create_dir_all(&out_dir).unwrap();
    let rec_path = out_dir.join("m11-inspector-recording-test.oxirec.json");
    let _ = std::fs::remove_file(&rec_path);

    harness
        .driver
        .file_panel_reply(inspector_id, save_req.id, Ok(Some(rec_path.clone())))
        .unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let raw_json = std::fs::read_to_string(&rec_path).expect("recording file not written");
    let _ = std::fs::remove_file(&rec_path);
    let recording = oxiview_devtools::recording::EventRecording::from_json(&raw_json)
        .expect("exported recording must parse as valid v1 .oxirec.json");
    assert!(!recording.events.is_empty());

    harness
        .driver
        .menu_activate(harness.target_id, crate::TOGGLE_INSPECTOR_MENU_ID)
        .unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.wait_for_window_closed(inspector_id);
    harness.finish();
}

#[test]
fn inspector_recording_captures_live_resize_scale_and_preferences() {
    let probe = ProbeGuard::acquire();
    let clicks = Arc::new(AtomicUsize::new(0));
    let options = AppRunOptions::new().with_devtools(DevtoolsOptions::new());
    let harness = MultiWindowHarness::start(options, build_target_app(Arc::clone(&clicks)));

    let live_size = PhysicalSize {
        width: 1280,
        height: 720,
    };
    let live_scale = 2.0;
    let live_prefs = SystemPreferences {
        appearance: Some(SystemAppearance::Dark),
        reduced_motion: Some(true),
        ..SystemPreferences::default()
    };
    harness
        .driver
        .resize(harness.target_id, live_size, live_scale)
        .unwrap();
    harness
        .driver
        .preferences_changed(harness.target_id, live_prefs)
        .unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();

    let inspector_id = WindowId::new(2);
    harness.send_toggle_shortcut();
    harness.wait_for_window(inspector_id);
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let rec_tab = find_semantic_center(&probe, "Recording");
    harness.click(inspector_id, rec_tab);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let start_rec = find_semantic_center(&probe, "Start Recording");
    harness.click(inspector_id, start_rec);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let save_rec = find_semantic_center(&probe, "Save Recording");
    harness.click(inspector_id, save_rec);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let requests = harness.driver.file_panel_requests(inspector_id).unwrap();
    let save_req = requests
        .last()
        .expect("Save Recording must emit a FilePanelRequest");
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask");
    std::fs::create_dir_all(&out_dir).unwrap();
    let rec_path = out_dir.join("m11-inspector-live-recording-test.oxirec.json");
    let _ = std::fs::remove_file(&rec_path);

    harness
        .driver
        .file_panel_reply(inspector_id, save_req.id, Ok(Some(rec_path.clone())))
        .unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let raw_json = std::fs::read_to_string(&rec_path).expect("recording file not written");
    let _ = std::fs::remove_file(&rec_path);
    let recording = oxiview_devtools::recording::EventRecording::from_json(&raw_json)
        .expect("exported recording must parse as valid v1 .oxirec.json");
    assert_eq!(recording.windows.len(), 1);
    let win = &recording.windows[0];
    assert_eq!(
        win.initial_size,
        RecordedSize {
            width: 1280,
            height: 720,
        }
    );
    assert_eq!(win.scale_factor, 2.0);
    assert_eq!(
        win.initial_preferences.appearance,
        Some(RecordedSystemAppearance::Dark)
    );
    assert_eq!(win.initial_preferences.reduced_motion, Some(true));

    harness.send_toggle_shortcut();
    harness.wait_for_window_closed(inspector_id);
    harness.finish();
}

#[test]
fn inspector_trigger_trace_honors_devtools_options_capacity() {
    let probe = ProbeGuard::acquire();
    let clicks = Arc::new(AtomicUsize::new(0));
    let options =
        AppRunOptions::new().with_devtools(DevtoolsOptions::new().with_trigger_trace_capacity(3));
    let harness = MultiWindowHarness::start(options, build_target_app(Arc::clone(&clicks)));

    let inspector_id = WindowId::new(2);
    harness.send_toggle_shortcut();
    harness.wait_for_window(inspector_id);
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let signals_tab = find_semantic_center(&probe, "Signals");
    harness.click(inspector_id, signals_tab);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let start_trace = find_semantic_center(&probe, "Start Trace");
    harness.click(inspector_id, start_trace);
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(harness.target_id).unwrap();
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    for _ in 0..5 {
        harness.click(harness.target_id, Point::new(40.0, 20.0));
        harness.driver.advance_by(STEP).unwrap();
        harness.driver.wait_until_idle(harness.target_id).unwrap();
    }
    harness.driver.advance_by(STEP).unwrap();
    harness.driver.wait_until_idle(inspector_id).unwrap();

    let snap = probe.received_snapshot().unwrap();
    assert_eq!(snap.trigger_trace_capacity, Some(3));
    assert_eq!(snap.trigger_trace.len(), 3);

    harness.send_toggle_shortcut();
    harness.wait_for_window_closed(inspector_id);
    harness.finish();
}
