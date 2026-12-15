//! Headless integration tests for `oxiview-app`'s `hot-patch` feature.

#![cfg(feature = "hot-patch")]
#![expect(
    clippy::unwrap_used,
    reason = "integration tests assert scripted driver and channel steps directly"
)]
#![expect(
    clippy::panic,
    reason = "tests intentionally trigger a builder panic to verify hot-patch recovery"
)]

use oxiview_app::{AppWindow, HeadlessOutput, run_headless_multi_window};
use oxiview_base::{Color, Size};
use oxiview_core::{UiTree, View, node};
use oxiview_platform::{PhysicalSize, WindowAttributes, WindowId};
use oxiview_platform_headless::HeadlessPlatform;
use oxiview_reactive::signal;
use oxiview_style::Style;
use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tracing::{Event, Metadata, Subscriber, span};

const WAIT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(16);

fn test_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

struct RebuiltEventCounter {
    count: Arc<AtomicUsize>,
}

impl Subscriber for RebuiltEventCounter {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.name() == "hot_patch.window_rebuilt"
    }

    fn new_span(&self, _span: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _span: &span::Id, _values: &span::Record<'_>) {}

    fn record_follows_from(&self, _span: &span::Id, _follows: &span::Id) {}

    fn event(&self, event: &Event<'_>) {
        if event.metadata().name() == "hot_patch.window_rebuilt" {
            self.count.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn enter(&self, _span: &span::Id) {}

    fn exit(&self, _span: &span::Id) {}
}

fn rebuilt_event_count() -> &'static Arc<AtomicUsize> {
    static COUNTER: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
    COUNTER.get_or_init(|| {
        let count = Arc::new(AtomicUsize::new(0));
        let _ = tracing::subscriber::set_global_default(RebuiltEventCounter {
            count: Arc::clone(&count),
        });
        count
    })
}

fn config(title: &str) -> WindowAttributes {
    WindowAttributes {
        title: title.into(),
        logical_size: Size::new(120.0, 80.0),
        resize_timeout: Duration::from_secs(1),
    }
}

fn solid_view(_tree: &mut UiTree, color: Color) -> View {
    node().style(Style {
        background: color,
        ..Style::default()
    })
}

#[test]
fn simulated_patch_preserves_app_signal_and_settles_to_idle() {
    let _guard = test_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
    let observed = Arc::new(Mutex::new(Vec::<(usize, u32, u32)>::new()));
    let observed_for_window = Arc::clone(&observed);

    let window = AppWindow::hot_view(config("hot-remount"), move |_ctx, _tree| {
        // Owned in the window's root reactive scope: must survive hot patches.
        let app_counter = signal(10_u32)
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
        app_counter
            .set(42)
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;

        let mut mount_count = 0usize;
        let log = Arc::clone(&observed_for_window);
        Ok(move |tree: &mut UiTree| {
            mount_count += 1;
            // Owned in the fresh child view scope: recreated on each patch.
            let view_local = signal(1_u32)
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            let initial_local = view_local
                .get()
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            view_local
                .set(99)
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            let surviving = app_counter
                .get()
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            log.lock()
                .unwrap()
                .push((mount_count, surviving, initial_local));
            let color = if mount_count == 1 {
                Color::from_rgba8(20, 40, 60, 255)
            } else {
                Color::from_rgba8(60, 120, 180, 255)
            };
            Ok(solid_view(tree, color))
        })
    });

    let (ready_tx, ready_rx) = mpsc::channel::<(WindowId, HeadlessOutput)>();
    let driver_thread = thread::spawn(move || {
        let (id, output) = ready_rx.recv_timeout(WAIT).unwrap();
        let token = driver
            .resize(
                id,
                PhysicalSize {
                    width: 120,
                    height: 80,
                },
                1.0,
            )
            .unwrap();
        driver.wait_resize(id, token).unwrap();
        driver.wait_until_idle(id).unwrap();
        let before_patch = output.snapshot().unwrap().presents;
        assert!(before_patch >= 1);

        // Trigger a simulated hot patch: window must wake, remount, paint once, then settle.
        oxiview_app::hot::simulate_patch();
        driver.wait_until_idle(id).unwrap();
        driver.advance_by(INTERVAL).unwrap();
        let second = output
            .wait_frame_timeout(before_patch, WAIT)
            .unwrap()
            .unwrap();
        assert_eq!(second.presents, before_patch + 1);

        // Confirm zero additional frames are requested once settled.
        driver.wait_until_idle(id).unwrap();
        let settled_presents = output.snapshot().unwrap().presents;
        driver.advance_by(INTERVAL * 4).unwrap();
        driver.wait_until_idle(id).unwrap();
        assert_eq!(output.snapshot().unwrap().presents, settled_presents);

        driver.request_user_close(id).unwrap();
    });

    run_headless_multi_window(platform, vec![window], |_ctx, windows| {
        let (id, output) = windows[0].clone();
        ready_tx.send((id, output)).unwrap();
        Ok(())
    })
    .unwrap();
    driver_thread.join().unwrap();

    let records = observed.lock().unwrap().clone();
    assert_eq!(records, vec![(1, 42, 1), (2, 42, 1)]);
}

fn run_rebuild_case(trigger_panic: bool) {
    let _guard = test_lock()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let events_counter = rebuilt_event_count();
    let before_events = events_counter.load(Ordering::Acquire);

    let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
    let setup_calls = Arc::new(AtomicUsize::new(0));
    let setup_calls_for_window = Arc::clone(&setup_calls);
    let (opened_tx, opened_rx) = mpsc::channel::<(WindowId, HeadlessOutput, u32)>();

    let window = AppWindow::hot_view(config("hot-rebuild"), move |ctx, _tree| {
        let instance = setup_calls_for_window.fetch_add(1, Ordering::AcqRel) + 1;
        let state = signal(10_u32)
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
        let initial_state = state
            .get()
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
        state
            .set(77)
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;

        if let Some(output) = ctx.headless_output() {
            let _ = opened_tx.send((ctx.window_id(), output, initial_state));
        }

        let mut build_calls = 0usize;
        Ok(move |tree: &mut UiTree| {
            build_calls += 1;
            if instance == 1 && build_calls == 2 {
                if trigger_panic {
                    panic!("simulated hot-patch builder panic");
                }
                return Err(oxiview_window::Error::Application(
                    "simulated hot-patch builder error".into(),
                ));
            }
            Ok(solid_view(tree, Color::from_rgba8(30, 80, 50, 255)))
        })
    });

    let driver_thread = thread::spawn(move || {
        let (first_id, first_output, first_state) = opened_rx.recv_timeout(WAIT).unwrap();
        assert_eq!(first_state, 10);
        let token = driver
            .resize(
                first_id,
                PhysicalSize {
                    width: 120,
                    height: 80,
                },
                1.0,
            )
            .unwrap();
        driver.wait_resize(first_id, token).unwrap();
        driver.wait_until_idle(first_id).unwrap();
        assert!(first_output.snapshot().unwrap().presents >= 1);

        // Trigger a simulated patch whose view build fails/panics -> window rebuilds.
        oxiview_app::hot::simulate_patch();

        let (rebuilt_id, rebuilt_output, rebuilt_state) = opened_rx.recv_timeout(WAIT).unwrap();
        assert_ne!(rebuilt_id, first_id);
        assert_eq!(rebuilt_state, 10);

        let token = driver
            .resize(
                rebuilt_id,
                PhysicalSize {
                    width: 120,
                    height: 80,
                },
                1.0,
            )
            .unwrap();
        driver.wait_resize(rebuilt_id, token).unwrap();
        driver.wait_until_idle(rebuilt_id).unwrap();
        assert!(rebuilt_output.snapshot().unwrap().presents >= 1);

        driver.request_user_close(rebuilt_id).unwrap();
    });

    run_headless_multi_window(platform, vec![window], |_ctx, _windows| Ok(())).unwrap();
    driver_thread.join().unwrap();

    assert_eq!(setup_calls.load(Ordering::Acquire), 2);
    assert!(
        events_counter.load(Ordering::Acquire) > before_events,
        "expected hot_patch.window_rebuilt tracing event"
    );
}

#[test]
fn failing_builder_error_rebuilds_window_and_emits_tracing_event() {
    run_rebuild_case(false);
}

#[test]
fn panicking_builder_rebuilds_window_and_emits_tracing_event() {
    run_rebuild_case(true);
}
