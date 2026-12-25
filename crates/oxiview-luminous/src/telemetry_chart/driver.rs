//! Pointer interaction, animation driver, and canvas repainting for [`super::LuminousTelemetryChart`].

use super::TelemetryState;
use super::render::{ChartRenderInput, blend_decimated, render_chart, render_scrubber};
use super::styles::{CHART_HEIGHT, SCRUBBER_HEIGHT};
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
            PointerEventKind::Enter | PointerEventKind::Move => {
                Some((event.local_position.x() / w).clamp(0.0, 1.0))
            }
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
        commands.update(target, move |tree| {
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
            PointerEventKind::Up | PointerEventKind::Leave | PointerEventKind::Cancel => {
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
        guard.last_tick = at;
        let morph_active = !reduced
            && guard
                .morph_motion
                .as_ref()
                .is_some_and(|m| m.sample(at).active);
        let live = !reduced && guard.live_stream.get().unwrap_or(false);
        let hovering = !reduced && guard.hover_ratio.is_some();
        if live {
            guard.stream_origin.get_or_insert(at);
        }
        morph_active || live || hovering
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

    let (chart_prims, scrubber_prims, hud) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let morph_t = guard
            .morph_motion
            .as_ref()
            .map_or(1.0, |m| m.sample(at).value);
        let gpu = blend_decimated(
            &guard.prev_gpu_decimated,
            &guard.target_gpu_decimated,
            morph_t,
        );
        let enc = blend_decimated(
            &guard.prev_encode_decimated,
            &guard.target_encode_decimated,
            morph_t,
        );
        let live = !tree.reduced_motion() && guard.live_stream.get().unwrap_or(false);
        let stream_phase = if live {
            let origin = *guard.stream_origin.get_or_insert(at);
            at.saturating_sub(origin).as_secs_f64() * 2.2
        } else {
            0.0
        };
        let pulse_phase = if tree.reduced_motion() {
            0.0
        } else {
            at.as_secs_f64() * 1.4
        };
        let out = render_chart(&ChartRenderInput {
            size: canvas_size,
            gpu: &gpu,
            encode: &enc,
            hover_ratio: guard.hover_ratio,
            pulse_phase,
            stream_phase,
            palette,
        });
        let scrub = render_scrubber(
            scrubber_size,
            &guard.mini_waveform,
            guard.scrub_start,
            guard.scrub_width,
            palette,
        );
        guard.hud = out.hud;
        (out.primitives, scrub, out.hud)
    };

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
    if let Some(id) = hud_nodes.0
        && tree.contains(id)
    {
        tree.set_text(
            id,
            format!("Frame #{} · {:.1} Hz", hud.frame, hud.refresh_hz),
        )?;
    }
    if let Some(id) = hud_nodes.1
        && tree.contains(id)
    {
        tree.set_text(id, format!("GPU Frame {:.2} ms", hud.gpu_ms))?;
    }
    if let Some(id) = hud_nodes.2
        && tree.contains(id)
    {
        tree.set_text(id, format!("Scene Encode {:.2} ms", hud.encode_ms))?;
    }
    Ok(())
}
