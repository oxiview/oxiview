//! Headless end-to-end tests for per-frame stage profiling and Chrome trace export.

use oxiview_app::{
    AppRunOptions, HeadlessOutput, ManagedWindow, WindowHost, run_headless_with_options,
};
use oxiview_base::{Color, Point, Size};
use oxiview_core::UiTree;
use oxiview_devtools::trace::chrome_trace_json;
use oxiview_platform::{WindowAttributes, WindowEvent, WindowId};
use oxiview_platform_headless::{Driver, HeadlessPlatform, WaitKind};
use oxiview_style::Style;
use oxiview_window::{
    FrameKind, FrameProfile, FrameStage, FrameSubmission, frame_profiles, frame_profiling_enabled,
    set_frame_profiling,
};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

const INTERVAL: Duration = Duration::from_millis(16);
const WAIT: Duration = Duration::from_secs(5);

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Frame Profiling".into(),
        logical_size: Size::new(64.0, 48.0),
        resize_timeout: ms(100),
    }
}

#[derive(Clone, Default)]
struct CapturedState {
    profiles: Arc<Mutex<Vec<FrameProfile>>>,
    enabled_on_submit: Arc<Mutex<Vec<bool>>>,
    toggle_queue: Arc<Mutex<Vec<Option<usize>>>>,
}

struct ProfilingHost {
    captured: CapturedState,
    box_id: oxiview_core::NodeId,
    moves: u32,
    pointer_ack: mpsc::Sender<()>,
}

impl WindowHost for ProfilingHost {
    #[expect(clippy::unwrap_used, reason = "test fixture locks are never poisoned")]
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut oxiview_app::HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        if matches!(event, WindowEvent::PointerMoved { .. }) {
            let next_toggle = {
                let mut queue = self.captured.toggle_queue.lock().unwrap();
                if queue.is_empty() {
                    None
                } else {
                    Some(queue.remove(0))
                }
            };
            if let Some(capacity) = next_toggle {
                set_frame_profiling(capacity);
            }
            self.moves = self.moves.saturating_add(1);
            let shade = if self.moves.is_multiple_of(2) {
                Color::from_rgba8(0x22, 0x44, 0x66, 0xFF)
            } else {
                Color::from_rgba8(0x66, 0x44, 0x22, 0xFF)
            };
            let style = Style {
                background: shade,
                ..Style::default()
            };
            let _ = tree.set_style(self.box_id, style);
            turn.scheduler.invalidate();
            let _ = self.pointer_ack.send(());
        }
        Ok(())
    }

    #[expect(clippy::unwrap_used, reason = "test fixture locks are never poisoned")]
    fn frame_submitted(&mut self, _tree: &UiTree, _frame: FrameSubmission) {
        self.captured
            .enabled_on_submit
            .lock()
            .unwrap()
            .push(frame_profiling_enabled());
        *self.captured.profiles.lock().unwrap() = frame_profiles();
    }
}

struct SessionHandle {
    driver: Driver,
    id: WindowId,
    output: HeadlessOutput,
    ack_rx: mpsc::Receiver<()>,
}

impl SessionHandle {
    #[expect(
        clippy::unwrap_used,
        reason = "test helper drives one invalidated headless frame"
    )]
    fn drive_frame(&self, point: Point, target_time: Duration, expected_presents: u64) {
        self.driver.pointer_moved(self.id, point, None).unwrap();
        self.ack_rx.recv_timeout(WAIT).unwrap();
        self.driver
            .wait_until_blocked(self.id, WaitKind::Event)
            .unwrap();
        self.driver.advance_to(target_time).unwrap();
        assert_eq!(
            self.output
                .wait_frame_timeout(expected_presents - 1, WAIT)
                .unwrap()
                .unwrap()
                .presents,
            expected_presents
        );
        self.driver
            .wait_until_blocked(self.id, WaitKind::Event)
            .unwrap();
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "headless fixture setup failure fails the test"
)]
fn run_session(
    options: AppRunOptions,
    captured: CapturedState,
    drive: impl FnOnce(SessionHandle) + Send,
) -> WindowId {
    let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (ack_tx, ack_rx) = mpsc::channel();
    let mut observed_id = WindowId::new(0);

    thread::scope(|scope| {
        let driver_handle = scope.spawn(move || {
            let (id, output): (WindowId, HeadlessOutput) = ready_rx.recv_timeout(WAIT).unwrap();
            let cleanup = driver.clone();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                assert_eq!(
                    output
                        .wait_frame_timeout(0, WAIT)
                        .unwrap()
                        .unwrap()
                        .presents,
                    1
                );
                driver.wait_until_blocked(id, WaitKind::Event).unwrap();
                let handle = SessionHandle {
                    driver: driver.clone(),
                    id,
                    output,
                    ack_rx,
                };
                drive(handle);
                driver.request_user_close(id).unwrap();
            }));
            if let Err(panic) = outcome {
                let _ = cleanup.request_user_close(id);
                std::panic::resume_unwind(panic);
            }
            id
        });

        let captured_for_window = captured;
        run_headless_with_options(
            platform,
            options,
            attributes(),
            move || {
                let mut tree = UiTree::new().map_err(oxiview_app::ui_error)?;
                let root = tree.root();
                let box_id = tree
                    .append(root, Default::default())
                    .map_err(oxiview_app::ui_error)?;
                let style = Style {
                    background: Color::from_rgba8(255, 255, 255, 255),
                    ..Style::default()
                };
                tree.set_style(box_id, style)
                    .map_err(oxiview_app::ui_error)?;
                Ok(ManagedWindow::new(
                    tree,
                    Size::new(64.0, 48.0),
                    ProfilingHost {
                        captured: captured_for_window,
                        box_id,
                        moves: 0,
                        pointer_ack: ack_tx,
                    },
                ))
            },
            move |_, id, output| {
                ready_tx.send((id, output)).unwrap();
                Ok(())
            },
        )
        .unwrap();

        observed_id = driver_handle.join().unwrap();
    });

    observed_id
}

#[test]
fn headless_three_driven_frames_produce_ordered_profiles_and_idle_adds_none() {
    let captured = CapturedState::default();
    let options = AppRunOptions::new().with_frame_profiling(Some(16));

    let window_id = run_session(options, captured.clone(), |session| {
        session.drive_frame(Point::new(10.0, 10.0), ms(16), 2);
        session.drive_frame(Point::new(20.0, 20.0), ms(32), 3);

        for _ in 0..10 {
            session.driver.advance_by(INTERVAL).unwrap();
        }
        assert_eq!(session.driver.counters(session.id).unwrap().frames, 2);
        assert_eq!(session.output.snapshot().unwrap().presents, 3);
    });

    let profiles = captured.profiles.lock().unwrap().clone();
    assert_eq!(profiles.len(), 3);
    assert_eq!(
        profiles.iter().map(|p| p.frame_index).collect::<Vec<_>>(),
        vec![0, 1, 2]
    );
    assert_eq!(
        profiles.iter().map(|p| p.frame_kind).collect::<Vec<_>>(),
        vec![FrameKind::Resize, FrameKind::Vsync, FrameKind::Vsync]
    );
    assert_eq!(
        profiles.iter().map(|p| p.frame_start).collect::<Vec<_>>(),
        vec![ms(0), ms(16), ms(32)]
    );

    for profile in &profiles {
        assert_eq!(profile.window_id, window_id);
        assert_eq!(profile.stages.map(|s| s.stage), FrameStage::ALL);
        for pair in profile.stages.windows(2) {
            assert!(pair[0].start <= pair[1].start);
        }
    }

    let json_text = chrome_trace_json(&profiles, &[]);
    let parsed: Value = serde_json::from_str(&json_text).unwrap();
    let events = parsed["traceEvents"].as_array().unwrap();
    assert_eq!(events.len(), 3 * 6);
    assert_eq!(events[0]["tid"], window_id.as_u64());
    assert_eq!(events[0]["ph"], "X");
}

#[test]
fn headless_disabled_profiling_records_no_profiles() {
    let captured = CapturedState::default();
    run_session(AppRunOptions::default(), captured.clone(), |session| {
        session.drive_frame(Point::new(8.0, 8.0), ms(16), 2);
    });

    assert_eq!(
        *captured.enabled_on_submit.lock().unwrap(),
        vec![false, false]
    );
    assert!(captured.profiles.lock().unwrap().is_empty());
}

#[test]
fn headless_runtime_toggle_controls_profiling_and_ring_capacity() {
    let captured = CapturedState::default();
    *captured.toggle_queue.lock().unwrap() = vec![Some(2), Some(2), Some(2), None];

    run_session(AppRunOptions::default(), captured.clone(), |session| {
        for step in 1_u64..=3 {
            session.drive_frame(Point::new((step * 5) as f64, 10.0), ms(step * 16), step + 1);
        }

        let mid_profiles = captured.profiles.lock().unwrap().clone();
        assert_eq!(mid_profiles.len(), 2);
        assert_eq!(
            mid_profiles
                .iter()
                .map(|p| p.frame_index)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );

        session.drive_frame(Point::new(40.0, 10.0), ms(64), 5);
    });

    assert_eq!(
        *captured.enabled_on_submit.lock().unwrap(),
        vec![false, true, true, true, false]
    );
    assert!(captured.profiles.lock().unwrap().is_empty());
}
