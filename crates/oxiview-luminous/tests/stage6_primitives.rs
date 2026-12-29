//! Hermetic headless `UiTree` tests for Stage 6 Luminous Precision advanced optical and kinetic
//! primitive components (Cases 01–08).

use oxiview_base::{Point, Size};
use oxiview_core::{ReducedMotionPolicy, UiTree};
use oxiview_luminous::{
    AnimatedBeamHub, BlurEdgeMode, BorderTrailLab, CometMode, CursorGlowingGrid,
    DynamicStatusIsland, IslandState, LampTemperature, LuminousPalette, MultiPlaneParallaxCard,
    PrismLampHeader, ProgressiveBlurScroll, TextScrambleLab, TextTransitionMode,
};
use oxiview_platform::{PointerButton, WindowEvent};
use oxiview_reactive::signal;
use oxiview_scene::{NodeKind, Primitive, Scene};
use oxiview_style::BackgroundGradient;
use std::time::Duration;

const VIEWPORT: Size = Size::new(960.0, 640.0);

fn count_masked_backdrop_blurs(scene: &Scene) -> usize {
    let mut stack: Vec<_> = scene.roots().to_vec();
    let mut count = 0usize;
    while let Some(id) = stack.pop() {
        if let Ok(NodeKind::Draw(Primitive::MaskedBackdropBlur { .. })) = scene.content(id) {
            count += 1;
        }
        if let Ok(children) = scene.children(Some(id)) {
            stack.extend_from_slice(children);
        }
    }
    count
}

fn step_clock(tree: &mut UiTree, start_ms: u64, end_ms: u64, step_ms: u64) {
    let mut t = start_ms;
    while t <= end_ms {
        let res = tree.advance_style_transitions(Duration::from_millis(t));
        assert!(res.is_ok(), "advance style transitions failed: {res:?}");
        t += step_ms;
    }
}

#[test]
fn border_trail_lab_switches_modes_and_settles_one_shot_pulse() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let lab = BorderTrailLab::new(palette).expect("border trail lab");
    let handle = lab.handle();

    let root = tree.root();
    tree.mount(root, lab.view()).expect("mount lab");
    tree.layout(VIEWPORT).expect("layout");
    assert!(handle.capsule_node().is_some());
    assert!(handle.card_node().is_some());

    // Default SingleComet runs continuously.
    tree.advance_style_transitions(Duration::from_millis(16))
        .expect("tick single");
    assert_eq!(handle.mode(), CometMode::SingleComet);
    assert!(tree.frame_demand().style_animation);

    // Switch through DualFiber and LegacyPolarCompare.
    handle
        .set_mode(&mut tree, CometMode::DualFiber)
        .expect("dual fiber");
    assert_eq!(handle.mode(), CometMode::DualFiber);
    tree.advance_style_transitions(Duration::from_millis(48))
        .expect("tick dual");
    assert!(tree.frame_demand().style_animation);

    handle
        .set_mode(&mut tree, CometMode::LegacyPolarCompare)
        .expect("legacy polar");
    assert_eq!(handle.mode(), CometMode::LegacyPolarCompare);

    // Trigger One-Shot pulse and verify it settles to 0.0 FPS after ~720ms.
    handle
        .trigger_one_shot(&mut tree, Duration::from_millis(100))
        .expect("trigger one shot");
    assert_eq!(handle.mode(), CometMode::OneShot);
    tree.advance_style_transitions(Duration::from_millis(200))
        .expect("mid one shot");
    assert!(!handle.is_settled());
    assert!(tree.frame_demand().style_animation);

    step_clock(&mut tree, 220, 960, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn cursor_glow_grid_illuminates_all_four_tiles_across_seam_at_zero_fps() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let grid = CursorGlowingGrid::new(palette);
    let probe = grid.clone();

    let root = tree.root();
    tree.mount(root, grid.view()).expect("mount grid");
    tree.layout(VIEWPORT).expect("layout");

    let tiles = probe.tile_nodes();
    assert!(tiles.iter().all(Option::is_some));
    assert!(!tree.frame_demand().style_animation);

    // Move pointer to the exact center seam between all 4 tiles.
    let container_id = probe.container_node().expect("container mounted");
    let [x0, y0, x1, y1] = tree.bounds(container_id).expect("grid bounds").edges();
    let seam_center = Point::new((x0 + x1) * 0.5, (y0 + y1) * 0.5);

    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: seam_center,
                timestamp: Duration::from_millis(16),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer move seam");

    // All 4 tiles simultaneously receive distinct local radial border_gradient & background_gradient.
    let mut centers = Vec::new();
    for tile_id in tiles.into_iter().flatten() {
        let style = tree.style(tile_id).expect("tile style");
        assert!(
            style.background_gradient.is_some(),
            "expected interior radial tint on tile"
        );
        match &style.border_gradient {
            Some(BackgroundGradient::Radial { start_center, .. }) => {
                centers.push(*start_center);
            }
            other => panic!("expected radial border_gradient, got {other:?}"),
        }
    }
    assert_eq!(centers.len(), 4);
    assert_ne!(centers[0], centers[1]);
    assert_ne!(centers[0], centers[2]);
    // Zero-FPS discipline: no animation driver woken.
    assert!(!tree.frame_demand().style_animation);

    // Leaving the grid clears all 4 tile gradients.
    let _ = tree
        .dispatch(
            &WindowEvent::PointerLeft {
                timestamp: Duration::from_millis(32),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer leave");
    for tile_id in probe.tile_nodes().into_iter().flatten() {
        let style = tree.style(tile_id).expect("tile style after leave");
        assert!(style.border_gradient.is_none());
        assert!(style.background_gradient.is_none());
    }
}

#[test]
fn dynamic_status_island_handles_mid_flight_interruption_and_settles_idle() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let island = DynamicStatusIsland::new(palette);
    let handle = island.handle();

    let root = tree.root();
    tree.mount(root, island.view()).expect("mount island");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");
    assert_eq!(handle.state(), IslandState::Idle);
    assert!(!tree.frame_demand().style_animation);

    // Start morphing Idle (152x36) -> Profiler (316x74).
    handle
        .set_state(&mut tree, IslandState::Profiler, Duration::from_millis(16))
        .expect("to profiler");
    step_clock(&mut tree, 32, 96, 16);
    let (mid_w, mid_h, _) = handle.current_dimensions();
    assert!(mid_w > 165.0 && mid_w < 316.0, "mid_w = {mid_w}");
    assert!(mid_h > 40.0 && mid_h < 74.0, "mid_h = {mid_h}");
    assert!(!handle.is_morph_settled());

    // Interrupt mid-flight back to Idle (152x36) and verify smooth settling to 0.0 FPS.
    handle
        .set_state(&mut tree, IslandState::Idle, Duration::from_millis(100))
        .expect("interrupt to idle");
    step_clock(&mut tree, 116, 1600, 16);
    assert!(handle.is_morph_settled());
    assert!(!tree.frame_demand().style_animation);
    let (final_w, final_h, final_r) = handle.current_dimensions();
    assert!((final_w - 152.0).abs() < 0.5, "final_w = {final_w}");
    assert!((final_h - 36.0).abs() < 0.5, "final_h = {final_h}");
    assert!((final_r - 18.0).abs() < 0.5, "final_r = {final_r}");

    // Cycle advances Idle -> Compiling.
    handle
        .cycle(&mut tree, Duration::from_millis(1620))
        .expect("cycle");
    assert_eq!(handle.state(), IslandState::Compiling);
}

#[test]
fn progressive_blur_scroll_toggles_optical_masked_blur_and_legacy_fade() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let log = ProgressiveBlurScroll::new(palette);
    let handle = log.handle();

    let root = tree.root();
    tree.mount(root, log.view()).expect("mount blur scroll");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");

    assert_eq!(handle.row_count(), 22);
    assert_eq!(handle.edge_mode(), BlurEdgeMode::OpticalProgressive);
    assert!(!handle.is_auto_scrolling());
    assert!(!tree.frame_demand().style_animation);

    // OpticalProgressive emits 4 MaskedBackdropBlur bands on top + 4 on bottom = 8 total.
    assert!(handle.top_overlay_node().is_some());
    assert!(handle.bottom_overlay_node().is_some());
    let painted_optical = tree.paint(VIEWPORT, 1.0).expect("paint optical");
    assert_eq!(count_masked_backdrop_blurs(&painted_optical.scene), 8);

    // Toggle to LegacyDarkFade -> 0 MaskedBackdropBlur primitives in the painted scene.
    handle
        .set_edge_mode(&mut tree, BlurEdgeMode::LegacyDarkFade)
        .expect("legacy fade");
    assert_eq!(handle.edge_mode(), BlurEdgeMode::LegacyDarkFade);
    let painted_legacy = tree.paint(VIEWPORT, 1.0).expect("paint legacy");
    assert_eq!(count_masked_backdrop_blurs(&painted_legacy.scene), 0);

    // Enable and disable auto-scroll stream.
    handle
        .set_auto_scroll(&mut tree, true)
        .expect("enable auto scroll");
    tree.advance_style_transitions(Duration::from_millis(16))
        .expect("tick auto");
    assert!(tree.frame_demand().style_animation);

    handle
        .set_auto_scroll(&mut tree, false)
        .expect("disable auto scroll");
    tree.advance_style_transitions(Duration::from_millis(32))
        .expect("tick settle");
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn prism_lamp_header_switches_temperature_and_steers_horizontally_by_spring() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let lamp = PrismLampHeader::new(palette);
    let handle = lamp.handle();

    let root = tree.root();
    tree.mount(root, lamp.view()).expect("mount lamp");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");

    assert_eq!(handle.temperature(), LampTemperature::Cyan6500K);
    assert!((handle.steer_ratio() - 0.50).abs() < 1e-3);
    assert!(!tree.frame_demand().style_animation);

    // Switch color temperature.
    handle
        .set_temperature(&mut tree, LampTemperature::Emerald5000K)
        .expect("set temp");
    assert_eq!(handle.temperature(), LampTemperature::Emerald5000K);

    // Move pointer near the right edge of the stage -> spring steers ratio toward 0.76 clamp.
    let stage_id = handle.stage_node().expect("stage mounted");
    let [sx0, sy0, sx1, sy1] = tree.bounds(stage_id).expect("stage bounds").edges();
    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: Point::new(sx0 + (sx1 - sx0) * 0.95, (sy0 + sy1) * 0.5),
                timestamp: Duration::from_millis(16),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer move right");

    step_clock(&mut tree, 32, 1400, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    assert!(
        (handle.steer_ratio() - 0.76).abs() < 0.02,
        "expected clamped 0.76 ratio, got {}",
        handle.steer_ratio()
    );
}

#[test]
fn animated_beam_hub_fires_node_burst_increments_counter_and_idles_when_paused() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let live_stream = signal(false).expect("live_stream signal");
    let hub = AnimatedBeamHub::new(palette, live_stream);
    let handle = hub.handle();

    let root = tree.root();
    tree.mount(root, hub.view()).expect("mount beam hub");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");
    assert_eq!(handle.burst_count(), 0);
    assert!(!tree.frame_demand().style_animation);

    // Click platform node 0 ("AppKit 120Hz") to launch a burst packet.
    let node0 = handle.node_id(0).expect("node 0 mounted");
    let [x0, y0, x1, y1] = tree.bounds(node0).expect("node0 bounds").edges();
    let center = Point::new((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let _ = tree
        .dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                position: center,
                timestamp: Duration::from_millis(16),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("node0 down");
    let _ = tree
        .dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                position: center,
                timestamp: Duration::from_millis(24),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("node0 up");

    assert!(handle.active_packet_count() >= 1);
    assert!(tree.frame_demand().style_animation);

    // After burst transit (460ms + 230ms relay + 260ms hub flash), burst count increments & settles.
    step_clock(&mut tree, 40, 1200, 16);
    assert_eq!(handle.burst_count(), 1);
    assert_eq!(handle.active_packet_count(), 0);
    assert!(!handle.is_hub_flashing());
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn text_scramble_lab_decodes_deterministically_and_settles_instantly_under_reduced_motion() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let lab = TextScrambleLab::new(palette);
    let handle = lab.handle();

    let root = tree.root();
    tree.mount(root, lab.view()).expect("mount text lab");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);

    // Trigger preset 1 ("120.0 FPS · 0.00 Hitch") in CryptographicScramble mode.
    handle
        .trigger_preset(&mut tree, 1, Duration::from_millis(20))
        .expect("trigger preset 1");
    assert_eq!(handle.target_text(), "120.0 FPS · 0.00 Hitch");
    tree.advance_style_transitions(Duration::from_millis(180))
        .expect("mid decode");
    let mid_text = handle.displayed_text();
    assert_ne!(mid_text, handle.target_text());
    assert!(!handle.is_settled());

    // After 480ms, decode finishes cleanly to exact target and 0.0 FPS.
    step_clock(&mut tree, 196, 600, 16);
    assert!(handle.is_settled());
    assert_eq!(handle.displayed_text(), "120.0 FPS · 0.00 Hitch");
    assert!(!tree.frame_demand().style_animation);

    // Switch to GraphemeBlurMorph and verify it also settles to 0.0 FPS.
    handle
        .set_mode(
            &mut tree,
            TextTransitionMode::GraphemeBlurMorph,
            Duration::from_millis(620),
        )
        .expect("grapheme morph");
    step_clock(&mut tree, 636, 1500, 16);
    assert!(handle.is_settled());
    assert_eq!(handle.displayed_text(), "120.0 FPS · 0.00 Hitch");
    assert!(!tree.frame_demand().style_animation);

    // Under Reduce Motion, triggering preset 2 settles immediately on the same turn.
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .expect("enable reduced motion");
    handle
        .trigger_preset(&mut tree, 2, Duration::from_millis(1520))
        .expect("reduced preset 2");
    tree.advance_style_transitions(Duration::from_millis(1520))
        .expect("tick reduced");
    assert!(handle.is_settled());
    assert_eq!(handle.displayed_text(), "OKLCH(0.72, 0.16, 238°)");
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn multi_plane_parallax_card_translates_four_depth_planes_and_respects_reduced_motion() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let card = MultiPlaneParallaxCard::new(palette);
    let probe = card.clone();

    let root = tree.root();
    tree.mount(root, card.view()).expect("mount parallax card");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");
    assert!(probe.is_settled());
    assert!(!tree.frame_demand().style_animation);

    let card_id = probe.card_node().expect("card mounted");
    let [x0, y0, x1, y1] = tree.bounds(card_id).expect("card bounds").edges();
    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: Point::new(x0 + (x1 - x0) * 0.9, y0 + (y1 - y0) * 0.8),
                timestamp: Duration::from_millis(16),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer move card");

    step_clock(&mut tree, 32, 1600, 16);
    assert!(probe.is_settled());
    assert!(!tree.frame_demand().style_animation);

    // Plane depths increase monotonically: Z=0 < Z=+12 < Z=+26 < Z=+42.
    let offsets = probe.current_plane_offsets();
    assert!(offsets[0].0.abs() < 1e-6);
    assert!(offsets[1].0 > 1.0);
    assert!(offsets[2].0 > offsets[1].0);
    assert!(offsets[3].0 > offsets[2].0);

    // Pointer leave returns all 4 planes to identity and settles to 0.0 FPS.
    let _ = tree
        .dispatch(
            &WindowEvent::PointerLeft {
                timestamp: Duration::from_millis(1620),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer leave");
    step_clock(&mut tree, 1636, 3200, 16);
    assert!(probe.is_settled());
    assert!(!tree.frame_demand().style_animation);
    for (dx, dy) in probe.current_plane_offsets() {
        assert!(dx.abs() < 0.05 && dy.abs() < 0.05);
    }

    // Under Reduce Motion, pointer movement produces zero translation.
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .expect("enable reduced motion");
    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: Point::new(x0 + (x1 - x0) * 0.9, y0 + (y1 - y0) * 0.8),
                timestamp: Duration::from_millis(3220),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("pointer move reduced");
    for (dx, dy) in probe.current_plane_offsets() {
        assert!(dx.abs() < 1e-6 && dy.abs() < 1e-6);
    }
}

fn activate_button(
    tree: &mut UiTree,
    name: &str,
    ms: u64,
    keyboard: bool,
) -> Result<(), oxiview_core::UiError> {
    use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
    tree.layout(VIEWPORT)?;
    let mut stack = vec![tree.root()];
    let button = loop {
        let id = stack
            .pop()
            .ok_or_else(|| oxiview_core::UiError::View(format!("missing button {name}")))?;
        if tree
            .semantics(id)?
            .is_some_and(|s| s.label == name && s.role == oxiview_core::SemanticRole::Button)
        {
            break id;
        }
        stack.extend_from_slice(tree.children(id)?);
    };
    let [x, y, x1, y1] = tree.bounds(button)?.edges();
    let position = Point::new((x + x1) * 0.5, (y + y1) * 0.5);
    if keyboard {
        tree.focus(button)?;
    }
    for pressed in [true, false] {
        let timestamp = Duration::from_millis(ms + u64::from(!pressed));
        let event = if keyboard {
            WindowEvent::Key {
                code: KeyCode::Enter,
                logical: LogicalKey::Named(KeyCode::Enter),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp,
            }
        } else {
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                timestamp,
            }
        };
        tree.dispatch(&event, VIEWPORT, |_, _, _| {})?;
    }
    Ok(())
}

#[test]
fn island_buttons_after_idle_update_visible_capsule_and_settle() {
    let mut tree = UiTree::new().unwrap();
    let island = DynamicStatusIsland::new(LuminousPalette::default());
    let handle = island.handle();
    tree.mount(tree.root(), island.view()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    activate_button(&mut tree, "Frame Profiler", 5000, false).expect("activate");
    step_clock(&mut tree, 5060, 5060, 16);
    let w = handle.current_dimensions().0;
    assert!((153.0..315.0).contains(&w), "{w}");
    step_clock(&mut tree, 5100, 6900, 100);
    tree.layout(VIEWPORT).unwrap();
    assert_eq!(
        tree.bounds(handle.capsule_node().unwrap()).unwrap().size(),
        Size::new(316.0, 74.0)
    );
    activate_button(&mut tree, "Idle · 0.0 FPS", 7000, true).expect("activate");
    step_clock(&mut tree, 7050, 8500, 50);
    assert_eq!(handle.current_dimensions(), IslandState::Idle.geometry());
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn scramble_and_blur_controls_repaint_when_activated_after_idle() {
    let mut tree = UiTree::new().unwrap();
    let lab = TextScrambleLab::new(LuminousPalette::default());
    let handle = lab.handle();
    tree.mount(tree.root(), lab.view()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    activate_button(&mut tree, "120Hz Zero-Drop", 5000, false).expect("activate");
    step_clock(&mut tree, 5100, 5100, 16);
    assert_ne!(handle.displayed_text(), handle.target_text());
    step_clock(&mut tree, 5200, 5800, 100);
    assert_eq!(handle.displayed_text(), "120.0 FPS · 0.00 Hitch");
    assert!(!tree.frame_demand().style_animation);
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .unwrap();
    activate_button(&mut tree, "OKLCH Gamut", 6000, true).expect("activate");
    assert_eq!(handle.displayed_text(), "OKLCH(0.72, 0.16, 238°)");

    let mut tree = UiTree::new().unwrap();
    let log = ProgressiveBlurScroll::new(LuminousPalette::default());
    tree.mount(tree.root(), log.view()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    activate_button(&mut tree, "Legacy Dark Fade", 5000, false).expect("activate");
    assert_eq!(
        count_masked_backdrop_blurs(&tree.paint(VIEWPORT, 1.0).unwrap().scene),
        0
    );
    activate_button(&mut tree, "Optical Progressive", 5100, true).expect("activate");
    assert_eq!(
        count_masked_backdrop_blurs(&tree.paint(VIEWPORT, 1.0).unwrap().scene),
        8
    );
    activate_button(&mut tree, "Auto-Scroll Stream", 5200, true).expect("activate");
    assert!(tree.frame_demand().style_animation);
    activate_button(&mut tree, "Auto-Scroll Stream", 5300, true).expect("activate");
    step_clock(&mut tree, 5400, 5500, 100);
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn border_lab_paused_mount_and_live_toggle_respect_frame_demand() {
    let mut tree = UiTree::new().unwrap();
    let live = signal(false).unwrap();
    let lab = BorderTrailLab::new(LuminousPalette::default())
        .unwrap()
        .live_stream(live);
    tree.mount(tree.root(), lab.view()).unwrap();
    for (ms, active) in [(0, false), (100, true), (200, false)] {
        live.set(active).unwrap();
        tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
        tree.advance_style_transitions(Duration::from_millis(ms))
            .unwrap();
        assert_eq!(tree.frame_demand().style_animation, active);
    }
}

#[test]
fn chinese_readouts_keep_their_language_after_mode_changes_and_preserve_custom_text() {
    use oxiview_luminous::LuminousLanguage;
    let mut tree = UiTree::new().unwrap();
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .unwrap();
    let lab = TextScrambleLab::new(LuminousPalette::default()).language(LuminousLanguage::Chinese);
    let handle = lab.handle();
    tree.mount(tree.root(), lab.view()).unwrap();
    assert_eq!(handle.displayed_text(), "0x8F4A · 渲染管线就绪");
    activate_button(&mut tree, "120Hz 零丢帧", 20, true).unwrap();
    assert_eq!(handle.displayed_text(), "120.0 FPS · 卡顿 0.00");
    handle
        .set_text(&mut tree, "Main render pass", Duration::from_millis(40))
        .unwrap();
    activate_button(&mut tree, "切换模式", 60, true).unwrap();
    tree.advance_style_transitions(Duration::from_millis(80))
        .unwrap();
    assert_eq!(handle.mode(), TextTransitionMode::GraphemeBlurMorph);
    assert_eq!(handle.displayed_text(), "Main render pass");
}

#[test]
fn narrow_border_lab_keeps_both_localized_selectors_and_the_pulse_button_in_view() {
    use oxiview_core::SemanticRole;
    use oxiview_luminous::{CometPreset, LuminousLanguage};
    use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};

    let viewport = Size::new(360., 560.);
    for lang in [LuminousLanguage::English, LuminousLanguage::Chinese] {
        let mut tree = UiTree::new().unwrap();
        let lab = BorderTrailLab::new(LuminousPalette::default())
            .unwrap()
            .language(lang);
        let handle = lab.handle();
        tree.mount(tree.root(), lab.view()).unwrap();
        tree.flush_updates(viewport, |_, _, _| {}).unwrap();
        assert_eq!(handle.preset(), CometPreset::Standard);
        assert!((handle.period_secs() - 4.6).abs() < 1e-9);

        let mut stack = vec![tree.root()];
        let mut presets = None;
        let mut options = Vec::new();
        let mut pulse = false;
        while let Some(id) = stack.pop() {
            stack.extend_from_slice(tree.children(id).unwrap());
            let Some(sem) = tree.semantics(id).unwrap() else {
                continue;
            };
            if sem.role == SemanticRole::RadioGroup
                && sem.label == lang.text("Trail intensity", "光迹强度")
            {
                presets = Some(id);
            }
            match sem.role {
                SemanticRole::Radio => options.push(sem.label.clone()),
                SemanticRole::Button => pulse = true,
                _ => continue,
            }
            let [left, top, right, bottom] = tree.bounds(id).unwrap().edges();
            assert!(
                left >= 0.
                    && right <= viewport.width()
                    && top >= 0.
                    && bottom <= viewport.height()
                    && left < right
                    && top < bottom,
                "clipped control {} in {lang:?} at [{left}, {top}, {right}, {bottom}]",
                sem.label
            );
        }
        assert!(pulse);
        assert_eq!(options.len(), 7);
        for label in [
            lang.text("Subtle", "柔和"),
            lang.text("Standard", "标准"),
            lang.text("Showcase", "展示"),
        ] {
            assert!(options.iter().any(|option| option == label));
        }
        tree.focus(presets.unwrap()).unwrap();
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::ArrowRight,
                logical: LogicalKey::Named(KeyCode::ArrowRight),
                modifiers: KeyModifiers::default(),
                pressed: true,
                repeat: false,
                timestamp: Duration::from_millis(10),
            },
            viewport,
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(handle.preset(), CometPreset::Showcase);
        assert_eq!(handle.mode(), CometMode::SingleComet);
    }
}

#[test]
fn paused_border_lab_allows_one_orbit_and_only_explicit_replay_restarts_it() {
    use oxiview_luminous::CometPreset;
    let mut tree = UiTree::new().unwrap();
    let lab = BorderTrailLab::new(LuminousPalette::default())
        .unwrap()
        .live_stream(signal(false).unwrap());
    let handle = lab.handle();
    tree.mount(tree.root(), lab.view()).unwrap();
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    assert!(handle.is_settled());
    handle.set_mode(&mut tree, CometMode::OneShot).unwrap();
    step_clock(&mut tree, 1000, 1600, 100);
    assert!(!handle.is_settled());
    handle.set_preset(&mut tree, CometPreset::Subtle).unwrap();
    tree.advance_style_transitions(Duration::from_millis(1770))
        .unwrap();
    assert!(handle.is_settled());
    activate_button(&mut tree, "⚡ Fire pulse", 2000, true).unwrap();
    tree.advance_style_transitions(Duration::from_millis(2500))
        .unwrap();
    assert!(!handle.is_settled());
    activate_button(&mut tree, "⚡ Fire pulse", 2600, true).unwrap();
    tree.advance_style_transitions(Duration::from_millis(2900))
        .unwrap();
    assert!(!handle.is_settled());
    step_clock(&mut tree, 3000, 3600, 100);
    assert!(handle.is_settled());
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .unwrap();
    handle
        .trigger_one_shot(&mut tree, Duration::from_millis(4000))
        .unwrap();
    tree.advance_style_transitions(Duration::from_millis(4016))
        .unwrap();
    assert!(handle.is_settled());
}
