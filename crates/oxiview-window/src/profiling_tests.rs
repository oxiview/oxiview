//! Unit tests for `FrameProfileRing` and `WindowProfiler` stage ordering.

use super::{FrameProfile, FrameProfileRing, FrameStage, StageTiming, WindowProfiler};
use crate::FrameKind;
use oxiview_platform::WindowId;
use std::time::Duration;

fn stub_profile(frame_index: u64, start_ms: u64) -> FrameProfile {
    let start = Duration::from_millis(start_ms);
    FrameProfile {
        window_id: WindowId::new(1),
        frame_index,
        frame_kind: FrameKind::Vsync,
        frame_start: start,
        events: Duration::ZERO,
        reactive_flush: Duration::ZERO,
        layout: Duration::ZERO,
        scene_paint: Duration::ZERO,
        render_submit: Duration::ZERO,
        total: Duration::ZERO,
        stages: FrameStage::ALL.map(|stage| StageTiming {
            stage,
            start,
            duration: Duration::ZERO,
        }),
    }
}

#[test]
fn frame_profile_ring_enforces_capacity_and_evicts_oldest() {
    let mut ring = FrameProfileRing::new(2);
    assert!(ring.is_empty());
    ring.push(stub_profile(0, 0));
    ring.push(stub_profile(1, 16));
    ring.push(stub_profile(2, 32));
    assert_eq!(ring.len(), 2);
    let indices: Vec<u64> = ring.snapshot().into_iter().map(|p| p.frame_index).collect();
    assert_eq!(indices, vec![1, 2]);

    ring.set_capacity(1);
    assert_eq!(ring.len(), 1);
    let drained: Vec<u64> = ring.drain().into_iter().map(|p| p.frame_index).collect();
    assert_eq!(drained, vec![2]);
    assert!(ring.is_empty());
}

#[test]
fn frame_profile_ring_zero_capacity_records_nothing() {
    let mut ring = FrameProfileRing::new(0);
    ring.push(stub_profile(0, 0));
    assert!(ring.is_empty());
}

#[test]
fn window_profiler_orders_stages_and_resets_on_abort() {
    let mut profiler = WindowProfiler::default();
    assert!(profiler.configure(Some(4)));
    profiler.record_events(Duration::from_micros(100));
    profiler.begin_frame(Duration::from_micros(1_000));
    profiler.record_stage(
        FrameStage::ReactiveFlush,
        Duration::from_micros(1_100),
        Duration::from_micros(50),
    );
    profiler.record_stage(
        FrameStage::Layout,
        Duration::from_micros(1_150),
        Duration::from_micros(200),
    );
    profiler.record_stage(
        FrameStage::ScenePaint,
        Duration::from_micros(1_350),
        Duration::from_micros(300),
    );
    profiler.record_stage(
        FrameStage::RenderSubmit,
        Duration::from_micros(1_650),
        Duration::from_micros(400),
    );
    profiler.finish_frame(
        WindowId::new(3),
        FrameKind::Vsync,
        Duration::from_micros(2_050),
    );

    // Aborted frame must not be pushed or advance frame_index.
    profiler.begin_frame(Duration::from_micros(17_000));
    profiler.abort_frame();

    let profiles = profiler.snapshot();
    assert_eq!(profiles.len(), 1);
    let frame = &profiles[0];
    assert_eq!(frame.window_id, WindowId::new(3));
    assert_eq!(frame.frame_index, 0);
    assert_eq!(frame.frame_kind, FrameKind::Vsync);
    assert_eq!(frame.frame_start, Duration::from_micros(1_000));
    assert_eq!(frame.events, Duration::from_micros(100));
    assert_eq!(frame.reactive_flush, Duration::from_micros(50));
    assert_eq!(frame.layout, Duration::from_micros(200));
    assert_eq!(frame.scene_paint, Duration::from_micros(300));
    assert_eq!(frame.render_submit, Duration::from_micros(400));
    assert_eq!(frame.total, Duration::from_micros(1_050));
    assert_eq!(frame.stages.map(|stage| stage.stage), FrameStage::ALL);
    for pair in frame.stages.windows(2) {
        assert!(pair[0].start + pair[0].duration <= pair[1].start);
    }
}
