//! Deterministic virtual-clock tests for Stage 5 Luminous Precision components:
//! `BlurTextHeadline`, `RollingOdometer`, `LuminousTelemetryChart`, `RangeScrubber`,
//! `SpringOscilloscope`, `SignalPulseDag`, and `OpticalLoupe`.

use oxiview_base::{Point, Size};
use oxiview_core::{ReducedMotionPolicy, UiTree};
use oxiview_luminous::{
    BlurTextHeadline, DEFAULT_SAMPLE_COUNT, DagNodeId, KEYBOARD_LOCK_HEADER, LuminousPalette,
    LuminousTelemetryChart, OpticalLoupe, OscilloscopeMode, POINTER_SPRING_HEADER, RollingOdometer,
    SignalPulseDag, SpringOscilloscope, TRACE_CAPACITY, TelemetryMode,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use oxiview_reactive::signal;
use std::time::Duration;

const VIEWPORT: Size = Size::new(960.0, 640.0);

fn step_clock(tree: &mut UiTree, start_ms: u64, end_ms: u64, step_ms: u64) {
    let mut t = start_ms;
    while t <= end_ms {
        let res = tree.advance_style_transitions(Duration::from_millis(t));
        assert!(res.is_ok(), "advance style transitions failed: {res:?}");
        t += step_ms;
    }
}

#[test]
fn blur_text_headline_staggers_replays_and_settles_to_zero_fps() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let headline = BlurTextHeadline::new(palette, "Luminous Precision Optical Engine");
    let handle = headline.handle();

    let root = tree.root();
    tree.mount(root, headline.view()).expect("mount headline");
    tree.layout(VIEWPORT).expect("layout");
    assert_eq!(handle.word_nodes().len(), 4);

    // At t = 0ms, words begin staggered entrance and driver is active.
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("tick 0");
    assert!(tree.frame_demand().style_animation);
    assert!(!handle.is_settled());

    // Mid-flight at t = 120ms: word 0 is partially visible, last word is just starting.
    step_clock(&mut tree, 16, 120, 16);
    assert!(tree.frame_demand().style_animation);

    // After 520ms + 3 * 42ms = 646ms, all words settle to 0.0 FPS.
    step_clock(&mut tree, 136, 800, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);

    // Replay re-wakes the animation driver and settles again.
    handle.replay(&mut tree).expect("replay headline");
    assert!(tree.frame_demand().style_animation);
    step_clock(&mut tree, 816, 1600, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);

    // Under Reduce Motion, replay settles immediately on the first frame.
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .expect("enable reduced motion");
    handle.replay(&mut tree).expect("replay reduced motion");
    tree.advance_style_transitions(Duration::from_millis(1616))
        .expect("tick reduced");
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn rolling_odometer_springs_reels_flashes_and_settles_to_zero_fps() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let odo = RollingOdometer::new(palette, "2.14").unit("ms");
    let handle = odo.handle();

    let root = tree.root();
    tree.mount(root, odo.view()).expect("mount odometer");
    tree.layout(VIEWPORT).expect("layout");

    // Initial tick settles immediately at rest.
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("initial tick");
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(handle.digit_positions(), vec![2.0, 1.0, 4.0]);

    // Burst update triggers spring motion + 360ms cyan flash halo.
    handle
        .set_value(&mut tree, "8.79", Duration::from_millis(20))
        .expect("set_value");
    assert_eq!(handle.value(), "8.79");
    assert!(handle.is_flashing());
    assert!(tree.frame_demand().style_animation);

    // Mid-flight at 100ms: reels are between initial and target values, flash still active.
    step_clock(&mut tree, 36, 100, 16);
    let mid = handle.digit_positions();
    assert!(mid[0] > 2.0 && mid[0] < 8.5, "mid reel[0] = {}", mid[0]);
    assert!(handle.is_flashing());

    // After 1.4s: all springs and 360ms flash settle cleanly to 0.0 FPS.
    step_clock(&mut tree, 116, 1500, 16);
    assert!(handle.is_settled());
    assert!(!handle.is_flashing());
    assert!(!tree.frame_demand().style_animation);
    let final_pos = handle.digit_positions();
    assert!((final_pos[0] - 8.0).abs() < 0.02);
    assert!((final_pos[1] - 7.0).abs() < 0.02);
    assert!((final_pos[2] - 9.0).abs() < 0.02);
}

#[test]
fn telemetry_chart_decimates_100k_points_scrubs_and_idles_when_paused() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let live_stream = signal(true).expect("live_stream signal");
    let chart = LuminousTelemetryChart::new(palette, live_stream);
    let handle = chart.handle();

    assert_eq!(handle.total_samples(), DEFAULT_SAMPLE_COUNT);
    assert!(handle.decimated_count() <= 160 && handle.decimated_count() >= 100);

    let root = tree.root();
    tree.mount(root, chart.view()).expect("mount chart");
    tree.layout(VIEWPORT).expect("layout");

    // While live_stream is true, driver stays active.
    tree.advance_style_transitions(Duration::from_millis(16))
        .expect("tick live");
    assert!(tree.frame_demand().style_animation);

    // Switch mode to Burst and pause live_stream: finishes vertex interpolation then settles to 0.0 FPS.
    handle
        .set_mode(&mut tree, TelemetryMode::Burst, Duration::from_millis(32))
        .expect("burst mode");
    assert_eq!(handle.mode(), TelemetryMode::Burst);
    handle
        .set_live_stream(&mut tree, false)
        .expect("pause stream");

    step_clock(&mut tree, 48, 600, 16);
    assert!(!tree.frame_demand().style_animation);

    // Drag RangeScrubber to move the visible time window.
    let scrubber_id = handle.scrubber_node().expect("scrubber mounted");
    let [sx0, sy0, sx1, sy1] = tree.bounds(scrubber_id).expect("scrubber bounds").edges();
    let mid_y = (sy0 + sy1) * 0.5;
    let start_x = sx0 + (sx1 - sx0) * 0.65;
    let _ = tree
        .dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                position: Point::new(start_x, mid_y),
                timestamp: Duration::from_millis(620),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("scrubber down");
    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: Point::new(sx0 + (sx1 - sx0) * 0.80, mid_y),
                timestamp: Duration::from_millis(640),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("scrubber drag");
    let (win_start, win_width) = handle.window();
    assert!(
        win_start > 0.35,
        "expected scrubbed window > 0.35, got {win_start}"
    );
    assert!((win_width - 0.25).abs() < 1e-6);
}

#[test]
fn spring_oscilloscope_distinguishes_pointer_spring_velocity_from_zero_ms_keyboard_snap() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let osc = SpringOscilloscope::new(palette).expect("oscilloscope");
    let handle = osc.handle();

    let root = tree.root();
    tree.mount(root, osc.view()).expect("mount oscilloscope");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");

    assert_eq!(handle.samples().len(), TRACE_CAPACITY);
    assert!(!tree.frame_demand().style_animation);

    // Pointer-driven transition produces nonzero spring velocity and settles cleanly.
    handle
        .select_pointer(&mut tree, 2, Duration::from_millis(16))
        .expect("pointer select");
    assert_eq!(handle.mode(), OscilloscopeMode::PointerSpring);
    assert_eq!(handle.mode_header(), POINTER_SPRING_HEADER);
    assert!(tree.frame_demand().style_animation);

    tree.advance_style_transitions(Duration::from_millis(48))
        .expect("mid spring");
    assert!(
        handle.velocity_px_per_sec().abs() > 20.0,
        "expected nonzero spring velocity, got {}",
        handle.velocity_px_per_sec()
    );

    step_clock(&mut tree, 64, 1500, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    assert!(handle.velocity_px_per_sec().abs() < 1e-3);

    // Keyboard ArrowLeft on the coupled DualSpeedSegmented snaps in 0ms with zero velocity.
    let seg_id = handle.segmented_node().expect("segmented mounted");
    tree.focus(seg_id).expect("focus segmented");
    let _ = tree
        .dispatch(
            &WindowEvent::Key {
                code: KeyCode::ArrowLeft,
                logical: LogicalKey::Named(KeyCode::ArrowLeft),
                modifiers: KeyModifiers::default(),
                pressed: true,
                repeat: false,
                timestamp: Duration::from_millis(1520),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("arrow left");
    assert_eq!(handle.selected().get().expect("selected"), 1);
    assert_eq!(handle.mode(), OscilloscopeMode::KeyboardArrowLock);
    assert_eq!(handle.mode_header(), KEYBOARD_LOCK_HEADER);
    assert!(handle.velocity_px_per_sec().abs() < 1e-6);
    assert!(handle.is_settled());
}

#[test]
fn signal_pulse_dag_drags_nodes_settles_pulses_and_toggles_optical_loupe_reference() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let dag = SignalPulseDag::with_initial_query(palette, "wgpu").expect("dag");
    let handle = dag.handle();

    let root = tree.root();
    tree.mount(root, dag.view()).expect("mount dag");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");
    assert!(!tree.frame_demand().style_animation);

    // Move node B and verify position updates immediately.
    let new_pos = Point::new(260.0, 110.0);
    handle
        .move_node(&mut tree, DagNodeId::Memo, new_pos)
        .expect("move node");
    assert_eq!(handle.node_position(DagNodeId::Memo), new_pos);

    // Fire 3-packet multi-hop pulse across A->B->C->D.
    let hits_before = handle.memo_pulse_hits();
    handle
        .fire_pulse(&mut tree, Duration::from_millis(20))
        .expect("fire pulse");
    assert!(tree.frame_demand().style_animation);

    // After all 3 staggered packets finish 3 hops + 240ms flash (~1350ms), settles to 0.0 FPS.
    step_clock(&mut tree, 36, 1600, 16);
    assert_eq!(handle.memo_pulse_hits(), hits_before + 3);
    assert!(!tree.frame_demand().style_animation);

    // OpticalLoupe installs NodeKind::Reference via UiTree::set_subtree_reference on activation
    // and clears it on deactivation.
    let ref_node = handle.loupe_reference_node().expect("loupe ref node");
    let stage_node = handle.stage_content_node().expect("stage content node");
    assert_eq!(tree.subtree_reference(ref_node).expect("ref before"), None);

    let focus = Point::new(260.0, 140.0);
    handle
        .set_loupe_active(&mut tree, true, focus, Duration::from_millis(1620))
        .expect("activate loupe");
    assert!(handle.is_loupe_active());
    let installed = tree
        .subtree_reference(ref_node)
        .expect("ref while active")
        .expect("expected subtree reference");
    assert_eq!(installed.0, stage_node);
    assert_eq!(
        installed.1,
        OpticalLoupe::default().magnification_affine(focus)
    );

    handle
        .set_loupe_active(&mut tree, false, focus, Duration::from_millis(1640))
        .expect("deactivate loupe");
    assert!(!handle.is_loupe_active());
    assert_eq!(tree.subtree_reference(ref_node).expect("ref after"), None);
}
