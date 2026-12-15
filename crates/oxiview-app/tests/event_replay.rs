//! Headless end-to-end tests for event recording (`ManagedWindow::observe`) and
//! deterministic headless replay (`oxiview_app::replay_headless`).

#![cfg(feature = "devtools")]

use oxiview_app::{
    AppRunOptions, HeadlessOutput, HostTurn, ManagedWindow, ReplayError, ReplayOptions, WindowHost,
    replay_headless, replay_headless_with_options, run_headless_with_options, ui_error,
};
use oxiview_base::{Color, Point, Size};
use oxiview_core::{Editable, TextStyle, UiTree, editable_text, node};
use oxiview_devtools::recording::{
    EventRecording, FORMAT_VERSION, RecordedEvent, RecordedEventEntry, RecordedSize,
    RecordedSystemPreferences, RecordedWindow, SceneDigest, from_json, to_json,
};
use oxiview_platform::{
    ClipboardResponse, EditAction, FilePanelKind, FilePanelRequest, KeyCode, PhysicalSize,
    PlatformCommand, PointerButton, RequestId, TextCommitKind, TextInputEdit, TextInputEvent,
    TextInputSession, WindowAttributes, WindowEvent, WindowId,
};
use oxiview_platform_headless::{HeadlessPlatform, KeyAction};
use oxiview_style::Style;
use oxiview_text::EditMode;
use oxiview_window::Application;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

const INTERVAL: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(5);
const FILE_PANEL_REQ: RequestId = RequestId(77);

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Event Replay".into(),
        logical_size: Size::new(160.0, 96.0),
        resize_timeout: ms(500),
    }
}

struct ReplayTestHost {
    accent_box: oxiview_core::NodeId,
    clicks: u8,
    keys: u8,
    file_loaded: bool,
    pending_file_panel: Option<FilePanelRequest>,
}

impl WindowHost for ReplayTestHost {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        let mut visual_changed = false;
        match event {
            WindowEvent::PointerButton { pressed: true, .. } => {
                self.clicks = self.clicks.saturating_add(1);
                visual_changed = true;
            }
            WindowEvent::Key {
                code: KeyCode::KeyO,
                pressed: true,
                ..
            } => {
                self.keys = self.keys.saturating_add(1);
                self.pending_file_panel = Some(FilePanelRequest {
                    id: FILE_PANEL_REQ,
                    kind: FilePanelKind::Open,
                });
                visual_changed = true;
            }
            WindowEvent::Key { pressed: true, .. } => {
                self.keys = self.keys.saturating_add(1);
                visual_changed = true;
            }
            WindowEvent::FilePanel {
                id,
                result: Ok(Some(_)),
            } if *id == FILE_PANEL_REQ => {
                self.file_loaded = true;
                visual_changed = true;
            }
            _ => {}
        }
        if visual_changed {
            let color = Color::from_rgba8(
                40_u8.saturating_add(self.clicks.saturating_mul(40)),
                60_u8.saturating_add(self.keys.saturating_mul(30)),
                if self.file_loaded { 220 } else { 80 },
                255,
            );
            tree.set_style(
                self.accent_box,
                Style {
                    background: color,
                    ..Style::default()
                },
            )
            .map_err(ui_error)?;
            turn.scheduler.invalidate();
        }
        Ok(())
    }

    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        if let Some(request) = self.pending_file_panel.take() {
            commands.push(PlatformCommand::FilePanel(request));
        }
        Ok(())
    }
}

fn build_replay_window(
    sink: Option<Arc<Mutex<Option<EventRecording>>>>,
) -> Result<ManagedWindow<ReplayTestHost>, oxiview_window::Error> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let root = tree.root();
    let editable = Editable::new("", EditMode::SingleLine);
    let view = node()
        .style(Style {
            background: Color::from_rgba8(24, 28, 36, 255),
            ..Style::default()
        })
        .child(editable_text(editable, TextStyle::default()));
    tree.mount(root, view).map_err(ui_error)?;

    let accent_box = tree.append(root, Default::default()).map_err(ui_error)?;
    tree.set_style(
        accent_box,
        Style {
            background: Color::from_rgba8(40, 60, 80, 255),
            ..Style::default()
        },
    )
    .map_err(ui_error)?;

    let mut window = ManagedWindow::new(
        tree,
        Size::new(160.0, 96.0),
        ReplayTestHost {
            accent_box,
            clicks: 0,
            keys: 0,
            file_loaded: false,
            pending_file_panel: None,
        },
    );
    if let Some(sink) = sink {
        window = window.with_recording_sink(sink);
    }
    Ok(window)
}

#[expect(
    clippy::unwrap_used,
    reason = "integration test helper fails the test on driver error"
)]
fn drive_pointer_and_ime(
    driver: &oxiview_platform_headless::Driver,
    id: WindowId,
    output: &HeadlessOutput,
) {
    assert_eq!(
        output
            .wait_frame_timeout(0, WAIT)
            .unwrap()
            .unwrap()
            .presents,
        1
    );
    driver.wait_until_idle(id).unwrap();

    // 1. Pointer motion + click to focus editor and mutate accent color.
    driver
        .pointer_moved(id, Point::new(20.0, 14.0), None)
        .unwrap();
    driver.wait_until_idle(id).unwrap();
    driver
        .pointer_button(
            id,
            PointerButton::Primary,
            true,
            Point::new(20.0, 14.0),
            None,
        )
        .unwrap();
    driver.wait_until_idle(id).unwrap();
    driver
        .pointer_button(
            id,
            PointerButton::Primary,
            false,
            Point::new(20.0, 14.0),
            None,
        )
        .unwrap();
    driver.wait_until_idle(id).unwrap();

    // 2. Advance a frame, then send IME commit into the focused editor.
    driver.advance_to(ms(16)).unwrap();
    driver.wait_until_idle(id).unwrap();
    let snapshot = driver.text_input_snapshot(id).unwrap().unwrap();
    driver
        .text_input(
            id,
            TextInputEvent {
                session: snapshot.session,
                revision: snapshot.revision,
                sequence: 1,
                timestamp: ms(16),
                edit: TextInputEdit::Commit {
                    range: 0..0,
                    text: "hello".into(),
                    kind: TextCommitKind::Composition,
                },
            },
        )
        .unwrap();
    driver.wait_until_idle(id).unwrap();
}

#[expect(
    clippy::unwrap_used,
    reason = "integration test helper fails the test on driver error"
)]
fn drive_resize_clipboard_and_panel(
    driver: &oxiview_platform_headless::Driver,
    id: WindowId,
    output: &HeadlessOutput,
) -> SceneDigest {
    // 3. Resize window and change display scale factor.
    driver.advance_to(ms(32)).unwrap();
    driver.wait_until_idle(id).unwrap();
    let resize_token = driver
        .resize(
            id,
            PhysicalSize {
                width: 400,
                height: 240,
            },
            2.0,
        )
        .unwrap();
    driver.wait_resize(id, resize_token).unwrap();
    driver.wait_until_idle(id).unwrap();

    // 4. Semantic Paste triggering clipboard request + reply.
    driver.advance_to(ms(48)).unwrap();
    driver.wait_until_idle(id).unwrap();
    driver.edit_action(id, EditAction::Paste).unwrap();
    driver.wait_until_idle(id).unwrap();
    let clipboard_reqs = driver.clipboard_requests(id).unwrap();
    assert_eq!(clipboard_reqs.len(), 1);
    driver
        .clipboard_reply(
            id,
            clipboard_reqs[0].id(),
            Ok(ClipboardResponse::Read(Some(" world".into()))),
        )
        .unwrap();
    driver.wait_until_idle(id).unwrap();

    // 5. Key transition triggering file panel request + reply.
    driver.advance_to(ms(64)).unwrap();
    driver.wait_until_idle(id).unwrap();
    driver
        .key(id, KeyCode::KeyO, KeyAction::Press, None)
        .unwrap();
    driver.wait_until_idle(id).unwrap();
    driver
        .key(id, KeyCode::KeyO, KeyAction::Release, None)
        .unwrap();
    driver.wait_until_idle(id).unwrap();
    let panel_reqs = driver.file_panel_requests(id).unwrap();
    assert_eq!(panel_reqs.len(), 1);
    driver
        .file_panel_reply(
            id,
            panel_reqs[0].id,
            Ok(Some(PathBuf::from("/demo/scene.oxirec.json"))),
        )
        .unwrap();
    driver.wait_until_idle(id).unwrap();

    // 6. Final frame so all pending state paints before close.
    driver.advance_to(ms(80)).unwrap();
    driver.wait_until_idle(id).unwrap();
    let digest = output.snapshot().unwrap().scene_digest().unwrap();
    driver.request_user_close(id).unwrap();
    digest
}

#[test]
fn recorded_headless_session_replays_deterministically_with_matching_scene_digest() {
    let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
    let (ready_tx, ready_rx) = mpsc::channel();
    let sink: Arc<Mutex<Option<EventRecording>>> = Arc::new(Mutex::new(None));
    let sink_for_window = Arc::clone(&sink);
    let mut live_id = WindowId::new(0);
    let mut live_digest: Option<SceneDigest> = None;

    thread::scope(|scope| {
        let driver_handle = scope.spawn(move || {
            let (id, output): (WindowId, HeadlessOutput) = ready_rx.recv_timeout(WAIT).unwrap();
            drive_pointer_and_ime(&driver, id, &output);
            let digest = drive_resize_clipboard_and_panel(&driver, id, &output);
            (id, digest)
        });

        run_headless_with_options(
            platform,
            AppRunOptions::new().with_event_recording(true),
            attributes(),
            move || build_replay_window(Some(sink_for_window)),
            move |_, id, output| {
                ready_tx.send((id, output)).unwrap();
                Ok(())
            },
        )
        .unwrap();

        let (id, digest) = driver_handle.join().unwrap();
        live_id = id;
        live_digest = Some(digest);
    });

    let recording = sink.lock().unwrap().take().unwrap();
    assert_eq!(recording.unsupported_count(), 0);
    assert!(recording.events.len() >= 10);

    let json = to_json(&recording).unwrap();
    let decoded = from_json(&json).unwrap();
    assert_eq!(decoded, recording);

    let report_a = replay_headless(&decoded, |_| build_replay_window(None)).unwrap();
    let report_b = replay_headless(&decoded, |_| build_replay_window(None)).unwrap();

    assert_eq!(report_a.events_applied, decoded.events.len());
    assert_eq!(report_a.unsupported, 0);
    assert!(report_a.frames > 0);
    assert_eq!(report_a.final_scene_digests, report_b.final_scene_digests);
    assert_eq!(
        report_a.final_scene_digests.get(&live_id).copied(),
        live_digest
    );
}

#[test]
fn replay_refuses_unsupported_events_unless_allow_partial_is_set() {
    let recording = EventRecording {
        format_version: FORMAT_VERSION,
        refresh_interval_us: 16_000,
        duration_us: 16_000,
        windows: vec![RecordedWindow {
            id: 1,
            initial_size: RecordedSize {
                width: 160,
                height: 96,
            },
            scale_factor: 1.0,
            initial_preferences: RecordedSystemPreferences::default(),
        }],
        events: vec![
            RecordedEventEntry {
                window_id: 1,
                timestamp_us: 0,
                event: RecordedEvent::PointerMoved { x: 10.0, y: 10.0 },
            },
            RecordedEventEntry {
                window_id: 1,
                timestamp_us: 8_000,
                event: RecordedEvent::Unsupported {
                    kind: "Desktop".into(),
                },
            },
        ],
    };

    let err = replay_headless(&recording, |_| build_replay_window(None)).unwrap_err();
    match err {
        ReplayError::UnsupportedEvents { count } => assert_eq!(count, 1),
        other => panic!("expected UnsupportedEvents, got {other:?}"),
    }

    let report = replay_headless_with_options(
        &recording,
        ReplayOptions::new().with_allow_partial(true),
        |_| build_replay_window(None),
    )
    .unwrap();
    assert_eq!(report.events_applied, 1);
    assert_eq!(report.unsupported, 1);
    assert!(report.final_scene_digests.contains_key(&WindowId::new(1)));
}

#[test]
fn managed_window_runtime_recording_toggle_captures_only_while_enabled() {
    struct NoopWake;
    impl oxiview_platform::WindowWake for NoopWake {
        fn wake(&self) -> Result<(), oxiview_platform::Error> {
            Ok(())
        }
    }

    let mut window = build_replay_window(None).unwrap();
    let mut scheduler = oxiview_window::Scheduler::default();
    let waker = oxiview_platform::WindowWaker::new(Arc::new(NoopWake));

    assert!(!window.is_event_recording());
    window
        .event(
            &WindowEvent::PointerMoved {
                position: Point::new(1.0, 2.0),
                timestamp: ms(1),
            },
            &mut scheduler,
            &waker,
        )
        .unwrap();
    assert_eq!(window.event_recorder().event_count(), 0);

    window.start_event_recording();
    assert!(window.is_event_recording());
    window
        .event(
            &WindowEvent::TextInput(TextInputEvent {
                session: TextInputSession(1),
                revision: 1,
                sequence: 1,
                timestamp: ms(5),
                edit: TextInputEdit::Cancel,
            }),
            &mut scheduler,
            &waker,
        )
        .unwrap();
    let recording = window.stop_event_recording();
    assert!(!window.is_event_recording());
    assert_eq!(recording.events.len(), 1);

    window
        .event(
            &WindowEvent::PointerLeft { timestamp: ms(10) },
            &mut scheduler,
            &waker,
        )
        .unwrap();
    assert_eq!(window.event_recorder().event_count(), 1);
}
