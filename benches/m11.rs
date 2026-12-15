//! Window-free M11 developer tools benchmarks: tree inspection, reactive graph snapshots,
//! trigger-traced flushes, event recording, and deterministic headless replay.

use oxiview_app::replay_headless;
use oxiview_base::{Color, Point, Size};
use oxiview_core::{InspectOptions, UiTree, node};
use oxiview_devtools::recording::{
    EventRecorder, EventRecording, FORMAT_VERSION, RecordedEvent, RecordedEventEntry,
    RecordedPointerButton, RecordedSize, RecordedSystemPreferences, RecordedWindow,
};
use oxiview_platform::{
    PhysicalSize, PointerButton, SystemPreferences, WindowEvent, WindowId, WindowWaker,
};
use oxiview_reactive::{
    Scope, effect, flush, graph_snapshot, memo, set_trigger_trace, signal, take_trigger_trace,
};
use oxiview_style::{Length, Position, Style};
use oxiview_window::{Application, FrameTiming, PaintedScene, Scheduler};
use std::{cell::Cell, rc::Rc, time::Duration};

const VIEWPORT: Size = Size::new(1280.0, 800.0);
const REPLAY_WIDTH: u32 = 160;
const REPLAY_HEIGHT: u32 = 96;
const REPLAY_INTERVAL_US: u64 = 16_000;
const REPLAY_EVENT_COUNT: usize = 1_000;

fn main() {
    divan::main();
}

fn tile_style(x: f64, y: f64, width: f64, height: f64, color: Color) -> Style {
    let mut style = Style {
        background: color,
        ..Default::default()
    };
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(width);
    style.layout.height = Length::Points(height);
    style
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn build_10k_tree() -> UiTree {
    let mut tree = UiTree::new().expect("create ui tree");
    let root = tree.root();
    // 1 root + 99 rows * (1 row + 100 tiles) = 10,000 nodes.
    let tile_color = Color::from_rgba8(61, 77, 107, 255);
    let clear = Color::from_rgba8(0, 0, 0, 0);
    for row_index in 0..99_u32 {
        let row_view = node()
            .debug_name("row")
            .style(tile_style(
                0.0,
                f64::from(row_index) * 8.0,
                1280.0,
                8.0,
                clear,
            ))
            .children((0..100_u32).map(|col_index| {
                node().debug_name("tile").style(tile_style(
                    f64::from(col_index) * 12.0,
                    0.0,
                    10.0,
                    6.0,
                    tile_color,
                ))
            }));
        tree.mount(root, row_view).expect("mount row");
    }
    let _ = tree.paint(VIEWPORT, 1.0).expect("initial committed paint");
    let before = tree.diagnostics();
    let warm = tree.inspect(InspectOptions::default());
    assert_eq!(warm.nodes.len(), 10_000);
    let after = tree.diagnostics();
    assert_eq!(after.layout_passes, before.layout_passes);
    assert_eq!(after.painted_nodes, before.painted_nodes);
    tree
}

#[divan::bench(sample_count = 40, sample_size = 1)]
fn inspect_snapshot_10k_nodes(bencher: divan::Bencher) {
    let tree = build_10k_tree();
    bencher.bench_local(|| divan::black_box(tree.inspect(InspectOptions::default())));
}

#[divan::bench(sample_count = 40, sample_size = 1)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn reactive_graph_snapshot_5k(bencher: divan::Bencher) {
    let scope = Scope::new().expect("create reactive scope");
    scope
        .run(|| {
            // 2,000 signals + 2,000 memos + 1,000 effects = 5,000 reactive nodes.
            let mut memos = Vec::with_capacity(2_000);
            for index in 0..2_000_u64 {
                let sig = signal(index).expect("create signal");
                sig.set_label("bench.signal").expect("label signal");
                let derived =
                    memo(move || sig.get().map(|v| v.wrapping_add(1))).expect("create memo");
                derived.set_label("bench.memo").expect("label memo");
                memos.push(derived);
            }
            let sink = Rc::new(Cell::new(0_u64));
            for derived in memos.into_iter().take(1_000) {
                let sink_ref = Rc::clone(&sink);
                let handle = effect(move || {
                    let value = derived.get()?;
                    sink_ref.set(value);
                    Ok(())
                })
                .expect("create effect");
                handle.set_label("bench.effect").expect("label effect");
            }
            Ok(())
        })
        .expect("populate reactive graph");
    let warm = graph_snapshot().expect("warm graph snapshot");
    assert_eq!(warm.signals.len(), 2_000);
    assert_eq!(warm.computations.len(), 3_000);

    bencher.bench_local(|| divan::black_box(graph_snapshot().expect("graph snapshot")));

    scope.dispose().expect("dispose reactive scope");
}

#[divan::bench(sample_count = 100, sample_size = 100)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn flush_with_trigger_trace(bencher: divan::Bencher) {
    let scope = Scope::new().expect("create trace scope");
    let observed = Rc::new(Cell::new(0_u64));
    let observed_ref = Rc::clone(&observed);
    let source = scope
        .run(|| {
            let src = signal(0_u64).expect("create source signal");
            src.set_label("bench.source").expect("label source");
            let left = memo(move || src.get().map(|v| v.wrapping_mul(2))).expect("left memo");
            left.set_label("bench.left").expect("label left");
            let right = memo(move || src.get().map(|v| v.wrapping_add(3))).expect("right memo");
            right.set_label("bench.right").expect("label right");
            let sum = memo(move || Ok(left.get()?.wrapping_add(right.get()?))).expect("sum memo");
            sum.set_label("bench.sum").expect("label sum");
            let watcher = effect(move || {
                observed_ref.set(sum.get()?);
                Ok(())
            })
            .expect("create watcher effect");
            watcher.set_label("bench.watcher").expect("label watcher");
            Ok(src)
        })
        .expect("build reactive diamond");

    set_trigger_trace(Some(256)).expect("enable trigger trace");
    source.set(1).expect("warm signal write");
    flush().expect("warm flush");
    assert_eq!(observed.get(), 6);
    let warm_trace = take_trigger_trace().expect("take warm trigger trace");
    assert!(!warm_trace.is_empty());

    let mut step = 1_u64;
    bencher.bench_local(|| {
        step = step.wrapping_add(1);
        source.set(step).expect("write source signal");
        flush().expect("flush traced graph");
        divan::black_box(observed.get())
    });

    set_trigger_trace(None).expect("disable trigger trace");
    scope.dispose().expect("dispose trace scope");
}

#[divan::bench(sample_count = 100, sample_size = 256)]
fn record_event(bencher: divan::Bencher) {
    let window_id = WindowId::new(1);
    let size = PhysicalSize {
        width: 1280,
        height: 800,
    };
    let prefs = SystemPreferences::default();
    let mut recorder = EventRecorder::started(window_id, size, 2.0, prefs);
    let event = WindowEvent::PointerMoved {
        position: Point::new(128.5, 64.25),
        timestamp: Duration::from_micros(16_000),
    };
    recorder.observe(&event, Duration::from_micros(16_000));
    assert_eq!(recorder.event_count(), 1);
    recorder.start(window_id, size, 2.0, prefs);

    let mut tick = 0_u64;
    bencher.bench_local(|| {
        tick = tick.wrapping_add(1);
        let fallback = Duration::from_micros(tick);
        recorder.observe(&event, fallback);
        divan::black_box(recorder.event_count())
    });
}

struct ReplayBenchApp {
    tree: UiTree,
    toggle: bool,
}

impl ReplayBenchApp {
    #[expect(
        clippy::expect_used,
        reason = "a failed fixture operation invalidates the benchmark measurement"
    )]
    fn new() -> Self {
        let mut tree = UiTree::new().expect("create replay tree");
        let root = tree.root();
        tree.set_style(
            root,
            Style {
                background: Color::from_rgba8(31, 36, 46, 255),
                ..Default::default()
            },
        )
        .expect("style replay root");
        Self {
            tree,
            toggle: false,
        }
    }
}

impl Application for ReplayBenchApp {
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _waker: &WindowWaker,
    ) -> Result<(), oxiview_window::Error> {
        if matches!(
            event,
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                ..
            }
        ) {
            self.toggle = !self.toggle;
            let color = if self.toggle {
                Color::from_rgba8(82, 107, 199, 255)
            } else {
                Color::from_rgba8(31, 36, 46, 255)
            };
            let root = self.tree.root();
            self.tree
                .set_style(
                    root,
                    Style {
                        background: color,
                        ..Default::default()
                    },
                )
                .map_err(|error| oxiview_window::Error::Application(error.to_string()))?;
            scheduler.invalidate();
        }
        Ok(())
    }

    fn paint(
        &mut self,
        _timing: FrameTiming,
        size: PhysicalSize,
        scale_factor: f64,
    ) -> Result<PaintedScene, oxiview_window::Error> {
        let logical = Size::new(
            f64::from(size.width) / scale_factor,
            f64::from(size.height) / scale_factor,
        );
        self.tree
            .paint(logical, scale_factor)
            .map_err(|error| oxiview_window::Error::Application(error.to_string()))
    }
}

fn build_1k_recording() -> EventRecording {
    let window_id = 1_u64;
    let mut events = Vec::with_capacity(REPLAY_EVENT_COUNT);
    for index in 0..REPLAY_EVENT_COUNT {
        let timestamp_us = (index as u64 + 1) * 1_000;
        let x = 16.0 + f64::from((index % 120) as u32);
        let y = 16.0 + f64::from(((index / 120) % 60) as u32);
        let event = if index % 50 == 49 {
            RecordedEvent::PointerButton {
                button: RecordedPointerButton::Primary,
                pressed: true,
                x,
                y,
            }
        } else {
            RecordedEvent::PointerMoved { x, y }
        };
        events.push(RecordedEventEntry {
            window_id,
            timestamp_us,
            event,
        });
    }
    let duration_us = (REPLAY_EVENT_COUNT as u64 + 1) * 1_000;
    EventRecording {
        format_version: FORMAT_VERSION,
        refresh_interval_us: REPLAY_INTERVAL_US,
        duration_us,
        windows: vec![RecordedWindow {
            id: window_id,
            initial_size: RecordedSize {
                width: REPLAY_WIDTH,
                height: REPLAY_HEIGHT,
            },
            scale_factor: 1.0,
            initial_preferences: RecordedSystemPreferences::from(SystemPreferences::default()),
        }],
        events,
    }
}

#[divan::bench(sample_count = 20, sample_size = 1)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn replay_1k_events(bencher: divan::Bencher) {
    let recording = build_1k_recording();
    let warm = replay_headless(&recording, |_| Ok(ReplayBenchApp::new())).expect("warm replay");
    assert_eq!(warm.events_applied, REPLAY_EVENT_COUNT);
    assert_eq!(warm.unsupported, 0);
    assert!(!warm.final_scene_digests.is_empty());

    bencher.bench_local(|| {
        let report =
            replay_headless(&recording, |_| Ok(ReplayBenchApp::new())).expect("replay 1k events");
        assert_eq!(report.events_applied, REPLAY_EVENT_COUNT);
        divan::black_box(report)
    });
}
