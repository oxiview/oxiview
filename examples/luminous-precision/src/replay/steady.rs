//! After entrance, animated charts, comet halos and pulse arrivals should edit
//! retained draws without remeasuring the full desktop scene.

use super::{FrameKind, FrameTiming, PhysicalSize, Replay, Result, STEP, WindowEvent};
use oxiview::desktop::{ResizeToken, WindowId};

fn stage() -> Result<Replay> {
    let mut replay = Replay::new(false)?;
    replay.send(WindowEvent::Resized {
        display_sync: false,
        physical_size: PhysicalSize {
            width: 2553,
            height: 1322,
        },
        scale_factor: 1.,
        predicted_presentation_timestamp: replay.time + STEP,
        refresh_interval: STEP,
        token: ResizeToken::new(WindowId::new(1), 1),
    })?;
    replay.advance_frames(80)?;
    Ok(replay)
}

fn draw(replay: &mut Replay) -> Result<()> {
    replay.frame()?;
    // Reuse the same CPU texture as a stand-in for the live GPU texture.
    // The other animation drivers still advance on the real window clock.
    let aurora = &replay.window.host().state.aurora_spec;
    let mut spec = aurora.get();
    spec.time_secs = 0.;
    aurora.set(spec);
    let viewport = replay.window.viewport();
    let policy = replay.window.tree().frame_policy();
    let timing = FrameTiming {
        predicted_presentation_timestamp: replay.time,
        refresh_interval: STEP,
        kind: FrameKind::Vsync,
    };
    replay
        .window
        .tree_mut()
        .paint_frame(viewport, 1., timing, policy)?;
    Ok(())
}

#[test]
fn steady_chart_comets_and_dag_arrivals_retain_the_scene() -> Result<()> {
    let mut replay = stage()?;
    draw(&mut replay)?;
    draw(&mut replay)?;
    let state = &replay.window.host().state;
    assert!(state.chart_playback.enabled.get()?);
    assert!(state.border_playback.enabled.get()?);
    let dag = state
        .handles
        .dag
        .borrow()
        .clone()
        .ok_or("Missing live DAG")?;
    let hits = dag.memo_pulse_hits();
    let chart = state
        .handles
        .telemetry
        .borrow()
        .clone()
        .ok_or("Missing live chart")?;
    let hud = chart.hud_readout();

    let before = replay.window.tree().diagnostics();
    // Include a full 3.2s pulse period and both single- and triple-digit FPS.
    for frame in 0..220 {
        if let Some(sample) = match frame {
            30 => Some("9.8 FPS"),
            95 => Some("120.0 FPS"),
            _ => None,
        } {
            replay
                .window
                .host()
                .state
                .fps_label
                .set(sample.to_owned())?;
        }
        draw(&mut replay)?;
    }
    let after = replay.window.tree().diagnostics();
    assert_ne!(chart.hud_readout(), hud);
    assert!(dag.memo_pulse_hits() > hits);
    assert!(after.scene_updates > before.scene_updates);
    assert_eq!(after.layout_passes, before.layout_passes);
    assert_eq!(after.measured_nodes, before.measured_nodes);
    assert_eq!(after.scene_builds, before.scene_builds);
    Ok(())
}

#[test]
fn scrolling_past_beam_keeps_the_scene_and_visible_motion() -> Result<()> {
    let mut replay = Replay::new(false)?;
    replay.advance_frames(80)?;
    let state = replay.window.host().state.clone();
    let beam = replay.region("Animated Beam Hub")?;
    let edge = replay.window.tree().layout_bounds(beam)?.edges()[3] - 56.;
    replay.scroll_stage(edge - 8.)?;
    draw(&mut replay)?;
    draw(&mut replay)?;
    assert!(state.beam_playback.enabled.get()?);
    let before = replay.window.tree().diagnostics();
    for _ in 0..3 {
        for dy in [16., -16.] {
            replay.send(WindowEvent::Wheel {
                position: oxiview::Point::new(550., 700.),
                delta_x: 0.,
                delta_y: dy,
                timestamp: replay.time + STEP,
            })?;
            draw(&mut replay)?;
            draw(&mut replay)?;
            assert_eq!(state.beam_playback.enabled.get()?, dy < 0.);
            assert_eq!(replay.window.tree().frame_demand().style_animation, dy < 0.);
        }
    }
    let after = replay.window.tree().diagnostics();
    assert!(after.scene_updates > before.scene_updates);
    assert_eq!(after.scene_builds, before.scene_builds);
    assert_eq!(after.layout_passes, before.layout_passes);
    assert_eq!(after.measured_nodes, before.measured_nodes);
    Ok(())
}

#[test]
fn glass_stays_idle_after_interacting_with_clipped_matrix_cards() -> Result<()> {
    let mut replay = Replay::new(false)?;
    replay.advance_frames(80)?;
    let state = replay.window.host().state.clone();
    let island = state.handles.island.borrow().clone().ok_or("island")?;
    let log = state
        .handles
        .progressive_blur
        .borrow()
        .clone()
        .ok_or("log")?;
    let beam = state.handles.beam_hub.borrow().clone().ok_or("beam")?;
    let area = replay.region("Clear Glass Studio Workbench")?;
    let studio = replay.window.tree().layout_bounds(area)?.origin().y();
    let panel = replay.region("Dynamic Status Island")?;
    let controls = replay.window.tree().layout_bounds(panel)?.origin().y() - 125.;
    let log_area = replay.region("Render Pass Log")?;
    let log_viewport = replay.window.tree().children(log_area)?[0];
    replay.scroll_stage(controls)?;
    draw(&mut replay)?;
    island.cycle(replay.window.tree_mut(), replay.time)?;
    log.set_auto_scroll(replay.window.tree_mut(), true)?;
    beam.trigger_burst(replay.window.tree_mut(), 0, replay.time)?;
    replay.advance_frames(4)?;
    assert!(!island.is_morph_settled());
    let initial = replay.window.tree().scroll_offset(log_viewport)?;
    assert!(initial.y() > 0.);
    replay.scroll_stage(studio - 380.)?;
    draw(&mut replay)?;
    draw(&mut replay)?;
    let before = replay.window.tree().diagnostics();
    for _ in 0..65 {
        draw(&mut replay)?;
        assert!(!replay.window.tree().frame_demand().style_animation);
    }
    let after = replay.window.tree().diagnostics();
    assert_eq!(before.scene_builds, after.scene_builds);
    assert_eq!(before.scene_updates, after.scene_updates);
    assert_eq!(before.layout_passes, after.layout_passes);
    assert_eq!(initial, replay.window.tree().scroll_offset(log_viewport)?);
    replay.scroll_stage(controls)?;
    replay.advance_frames(4)?;
    assert!(island.is_morph_settled());
    assert!(log.is_auto_scrolling());
    assert!(replay.window.tree().scroll_offset(log_viewport)?.y() > initial.y());
    assert_eq!(beam.burst_count(), 1);
    assert!(!beam.is_hub_flashing());
    Ok(())
}
