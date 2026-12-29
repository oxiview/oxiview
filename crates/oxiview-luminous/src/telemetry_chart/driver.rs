//! Pointer interaction, animation driver, and canvas repainting for [`super::LuminousTelemetryChart`].

use super::render::{ChartRenderInput, PLOT_INSET, domain, render_chart, render_scrubber};
use super::styles::{CHART_HEIGHT, SCRUBBER_HEIGHT};
use super::{DataPoint, TelemetryState};
use oxiview_base::Size;
use oxiview_core::{
    AnimationStatus, PointerEventKind, UiCommands, UiError, UiPointerEvent, UiTree,
};
use oxiview_platform::PointerButton;
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) fn handle_canvas_pointer(
    event: &UiPointerEvent,
    tree: &UiTree,
    commands: &mut UiCommands,
    state: &Rc<RefCell<TelemetryState>>,
) {
    let target = event.current_target;
    let Ok(bounds) = tree.bounds(target) else {
        return;
    };
    let w = bounds.size().width().max(1.0);
    let (changed, root_id) = {
        let Ok(mut guard) = state.try_borrow_mut() else {
            return;
        };
        let next = match event.kind {
            PointerEventKind::Enter | PointerEventKind::Move => Some(
                ((event.local_position.x() - PLOT_INSET) / (w - 2.0 * PLOT_INSET).max(1.0))
                    .clamp(0.0, 1.0),
            ),
            PointerEventKind::Leave | PointerEventKind::Cancel => None,
            PointerEventKind::Down | PointerEventKind::Up => guard.hover_ratio,
        };
        let changed = guard.hover_ratio != next;
        guard.hover_ratio = next;
        (changed, guard.root_node)
    };
    if changed {
        let st = Rc::clone(state);
        let at = event.timestamp;
        crate::pointer::update(tree, commands, target, move |tree| {
            paint_telemetry(tree, &st, at)?;
            if let Some(root) = root_id
                && tree.contains(root)
            {
                tree.wake_animation_driver(root)?;
            }
            Ok(())
        });
    }
}

pub(super) fn handle_scrubber_pointer(
    event: &UiPointerEvent,
    tree: &UiTree,
    commands: &mut UiCommands,
    state: &Rc<RefCell<TelemetryState>>,
) {
    let target = event.current_target;
    let Ok(bounds) = tree.bounds(target) else {
        return;
    };
    let ratio = (event.local_position.x() / bounds.size().width().max(1.0)).clamp(0.0, 1.0);
    let updated = {
        let Ok(mut guard) = state.try_borrow_mut() else {
            return;
        };
        match event.kind {
            PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                commands.capture(target);
                guard.dragging_scrubber = true;
                if ratio >= guard.scrub_start && ratio <= guard.scrub_start + guard.scrub_width {
                    guard.drag_anchor_offset = ratio - guard.scrub_start;
                } else {
                    guard.drag_anchor_offset = guard.scrub_width * 0.5;
                    let max_start = (1.0 - guard.scrub_width).max(0.0);
                    guard.scrub_start = (ratio - guard.drag_anchor_offset).clamp(0.0, max_start);
                    guard.recompute_window();
                }
                true
            }
            PointerEventKind::Move if guard.dragging_scrubber => {
                let max_start = (1.0 - guard.scrub_width).max(0.0);
                let next_start = (ratio - guard.drag_anchor_offset).clamp(0.0, max_start);
                if (next_start - guard.scrub_start).abs() > 1e-4 {
                    guard.scrub_start = next_start;
                    guard.recompute_window();
                    true
                } else {
                    false
                }
            }
            PointerEventKind::Up | PointerEventKind::Cancel if guard.dragging_scrubber => {
                if event.kind == PointerEventKind::Up {
                    commands.release_capture(target);
                }
                guard.dragging_scrubber = false;
                false
            }
            _ => false,
        }
    };
    if updated {
        let st = Rc::clone(state);
        let at = event.timestamp;
        commands.update(target, move |tree| paint_telemetry(tree, &st, at));
    }
}

pub(super) fn step_telemetry_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<TelemetryState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let active = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let elapsed = at.saturating_sub(guard.last_tick).as_secs_f64().min(0.05);
        if !reduced
            && guard.live_stream.get().unwrap_or(false)
            && let Some(phase) = guard.wave_phase.as_mut()
        {
            *phase += elapsed * 1.92;
        }
        guard.last_tick = at;
        let morph_active = !reduced
            && guard
                .morph_motion
                .as_ref()
                .is_some_and(|m| m.sample(at).active);
        let live = !reduced && guard.live_stream.get().unwrap_or(false);
        if !morph_active {
            guard.previous = None;
        }
        if live {
            guard.stream_origin.get_or_insert(at);
        }
        morph_active || live
    };
    paint_telemetry(tree, state, at)?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

pub(super) fn paint_telemetry(
    tree: &mut UiTree,
    state: &Rc<RefCell<TelemetryState>>,
    at: Duration,
) -> Result<(), UiError> {
    let (canvas_id, scrubber_id, hud_nodes, palette) = {
        let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        (
            guard.canvas_node,
            guard.scrubber_node,
            (
                guard.hud_frame_node,
                guard.hud_gpu_node,
                guard.hud_encode_node,
            ),
            guard.palette,
        )
    };
    let canvas_size = canvas_id
        .and_then(|id| tree.bounds(id).ok())
        .map_or(Size::new(520.0, CHART_HEIGHT), |r| r.size());
    let scrubber_size = scrubber_id
        .and_then(|id| tree.bounds(id).ok())
        .map_or(Size::new(520.0, SCRUBBER_HEIGHT), |r| r.size());

    let (chart_prims, scrubber_prims, hud, hud_position) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let morph_t = guard
            .morph_motion
            .as_ref()
            .map_or(1.0, |m| m.sample(at).value);
        let live = !tree.reduced_motion() && guard.live_stream.get().unwrap_or(false);
        let (start, span) = domain(&guard.target_gpu_decimated);
        let mut ratio = if guard.wave_phase.is_some() {
            28. / 37.
        } else {
            0.68
        };
        if live && guard.wave_phase.is_none() {
            let origin = *guard.stream_origin.get_or_insert(at);
            ratio = (ratio + at.saturating_sub(origin).as_secs_f64() * 120.0 / span).fract();
        } else {
            guard.stream_origin = None;
        }
        let frame = (start + guard.hover_ratio.unwrap_or(ratio) * span).round() as usize;
        let hud = guard.sample(frame, morph_t);
        let (gpu, enc): (Vec<_>, Vec<_>) = guard
            .target_gpu_decimated
            .iter()
            .map(|point| {
                let sample = guard.sample(point.x as usize, morph_t);
                (
                    DataPoint::new(point.x, sample.gpu_ms),
                    DataPoint::new(point.x, sample.encode_ms),
                )
            })
            .unzip();
        let chart = render_chart(&ChartRenderInput {
            size: canvas_size,
            gpu: &gpu,
            encode: &enc,
            cursor: (live || guard.hover_ratio.is_some() || guard.wave_phase.is_some())
                .then_some(hud),
            pulse_phase: if live { at.as_secs_f64() * 1.4 } else { 0.0 },
            palette,
        });
        let scrub = render_scrubber(
            scrubber_size,
            &guard.mini_waveform,
            guard.scrub_start,
            guard.scrub_width,
            palette,
        );
        guard.hud = hud;
        let width = canvas_size.width();
        let hud_position = guard.hud_node.map(|node| {
            let left = guard
                .hover_ratio
                .map_or(10., |r| (r * width + 16.).min(width - 205.).max(10.));
            (node, left)
        });
        (chart, scrub, hud, hud_position)
    };

    if let Some((id, x)) = hud_position
        && tree.contains(id)
    {
        tree.set_composite(
            id,
            oxiview_base::Affine::new([1., 0., 0., 1., x - 10., 0.]),
            1.,
        )?;
    }
    if let Some(id) = canvas_id
        && tree.contains(id)
    {
        tree.set_content(id, chart_prims)?;
    }
    if let Some(id) = scrubber_id
        && tree.contains(id)
    {
        tree.set_content(id, scrubber_prims)?;
    }
    update_hud(tree, hud_nodes, hud, palette, state.borrow().language)
}

fn update_hud(
    tree: &mut UiTree,
    nodes: (
        Option<oxiview_core::NodeId>,
        Option<oxiview_core::NodeId>,
        Option<oxiview_core::NodeId>,
    ),
    hud: super::TelemetryHudReadout,
    palette: crate::LuminousPalette,
    language: crate::LuminousLanguage,
) -> Result<(), UiError> {
    let prefix = language.text("Frame", "帧");
    let frame = if hud.frame >= 1000 {
        format!("{prefix} #{},{:03}", hud.frame / 1000, hud.frame % 1000)
    } else {
        format!("{prefix} #{}", hud.frame)
    };
    super::FRAME_CELL.paint(tree, nodes.0, frame, palette.text_secondary)?;
    super::DURATION_CELL.paint(
        tree,
        nodes.1,
        format!("{:.2} ms", hud.gpu_ms),
        palette.text_primary,
    )?;
    super::DURATION_CELL.paint(
        tree,
        nodes.2,
        format!("{:.2} ms", hud.encode_ms),
        palette.text_secondary,
    )
}
