//! Pointer dragging, multi-hop pulse driver, and repainting for [`super::SignalPulseDag`].

use super::render::{
    ActivePacketSegment, CARD_HEIGHT, CARD_WIDTH, DagNodeId, OpticalLoupe, STAGE_HEIGHT,
    dot_grid_primitives, wire_and_pulse_primitives,
};
use super::styles::{dag_card_style, loupe_overlay_style};
use super::{DagState, FLASH_DURATION_MS, HOP_DURATION_MS};
use crate::palette::{LuminousPalette, LuminousSprings};
use oxiview_base::{Point, Size};
use oxiview_core::{
    AnimationStatus, NodeId, PointerEventKind, UiCommands, UiError, UiPointerEvent, UiTree,
};
use oxiview_style::motion::MotionSpec;
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) fn layout_graph(
    tree: &mut UiTree,
    state: &Rc<RefCell<DagState>>,
    size: Size,
) -> Result<(), UiError> {
    if size.width() < 1.0 {
        return Ok(());
    }
    let (root, at, narrow) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        if guard.stage_width != size.width() {
            guard.stage_width = size.width();
            guard.positions = super::render::initial_positions(size.width());
        }
        (
            guard.root_node,
            guard.last_tick,
            size.width() < super::render::TWO_COLUMN_WIDTH,
        )
    };
    if let Some(id) = root {
        let mut style = tree.style(id)?.clone();
        style.layout.height =
            oxiview_style::Length::Points(if narrow { 464.0 } else { STAGE_HEIGHT });
        tree.set_style(id, style)?;
    }
    paint_dag(tree, state, at)
}

pub(super) fn handle_stage_pointer(
    event: &UiPointerEvent,
    tree: &UiTree,
    commands: &mut UiCommands,
    state: &Rc<RefCell<DagState>>,
) {
    let target = event.current_target;
    let stage_size = tree
        .bounds(target)
        .map_or(Size::new(820.0, STAGE_HEIGHT), |r| r.size());
    let (needs_repaint, wake_root) = {
        let Ok(mut guard) = state.try_borrow_mut() else {
            return;
        };
        let (mut repaint, mut wake) = (false, None);
        match event.kind {
            PointerEventKind::Move => {
                if let Some(drag) = guard.drag {
                    let max_x = (stage_size.width() - CARD_WIDTH - 8.0).max(8.0);
                    let max_y = (stage_size.height() - CARD_HEIGHT - 8.0).max(8.0);
                    let nx = (event.local_position.x() - drag.grab_offset.x()).clamp(8.0, max_x);
                    let ny = (event.local_position.y() - drag.grab_offset.y()).clamp(8.0, max_y);
                    guard.positions[drag.node.index()] = Point::new(nx, ny);
                    repaint = true;
                }
                if guard.loupe_active {
                    let at = event.timestamp.max(guard.last_tick);
                    guard.last_tick = at;
                    if tree.reduced_motion() {
                        guard.loupe_pos = event.local_position;
                        guard.loupe_x =
                            oxiview_style::motion::Motion::new(event.local_position.x()).ok();
                        guard.loupe_y =
                            oxiview_style::motion::Motion::new(event.local_position.y()).ok();
                    }
                    let spec = MotionSpec::Spring(LuminousSprings::LOUPE_FOLLOW);
                    if let Some(mx) = &mut guard.loupe_x {
                        let _ = mx.retarget(event.local_position.x(), spec, at);
                    }
                    if let Some(my) = &mut guard.loupe_y {
                        let _ = my.retarget(event.local_position.y(), spec, at);
                    }
                    wake = guard.root_node;
                }
            }
            PointerEventKind::Up | PointerEventKind::Leave | PointerEventKind::Cancel => {
                guard.drag = None;
            }
            PointerEventKind::Enter | PointerEventKind::Down => {}
        }
        (repaint, wake)
    };
    if needs_repaint || wake_root.is_some() {
        let st = Rc::clone(state);
        let at = event.timestamp;
        commands.update(target, move |tree| {
            if needs_repaint {
                paint_dag(tree, &st, at)?;
            }
            if let Some(root) = wake_root
                && tree.contains(root)
            {
                tree.wake_animation_driver(root)?;
            }
            Ok(())
        });
    }
}

pub(super) fn step_dag_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<DagState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let active = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        advance_packets_and_loupe(&mut guard, at, reduced)
    };
    paint_dag(tree, state, at)?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn advance_packets_and_loupe(guard: &mut DagState, at: Duration, reduced: bool) -> bool {
    let mut any_active = false;
    let hop_ms = HOP_DURATION_MS as f64;
    let total_ms = hop_ms * 3.0;
    let mut arrivals: Vec<(usize, Duration)> = Vec::new();
    let mut memo_arrivals = 0usize;

    for packet in &mut guard.packets {
        if at < packet.launch_at {
            any_active = true;
            continue;
        }
        let elapsed_ms = at.saturating_sub(packet.launch_at).as_secs_f64() * 1000.0;
        for (hop, delivered) in packet.delivered_hops.iter_mut().enumerate() {
            if elapsed_ms >= ((hop + 1) as f64) * hop_ms && !*delivered {
                *delivered = true;
                arrivals.push((hop + 1, at));
                if hop == 0 {
                    memo_arrivals = memo_arrivals.saturating_add(1);
                }
            }
        }
        if elapsed_ms < total_ms {
            any_active = true;
        }
    }
    guard.packets.retain(|p| {
        at < p.launch_at || at.saturating_sub(p.launch_at).as_secs_f64() * 1000.0 < total_ms
    });
    guard.memo_hits = guard.memo_hits.saturating_add(memo_arrivals);
    for (node_idx, arrival) in arrivals {
        guard.node_flashes[node_idx] = Some(arrival);
    }
    for flash in &mut guard.node_flashes {
        if let Some(start) = *flash {
            if reduced
                || at.saturating_sub(start).as_secs_f64() * 1000.0 >= FLASH_DURATION_MS as f64
            {
                *flash = None;
            } else {
                any_active = true;
            }
        }
    }
    if guard.loupe_active && !reduced {
        let sx = guard.loupe_x.as_ref().map(|m| m.sample(at));
        let sy = guard.loupe_y.as_ref().map(|m| m.sample(at));
        guard.loupe_pos = Point::new(
            sx.map_or(guard.loupe_pos.x(), |s| s.value),
            sy.map_or(guard.loupe_pos.y(), |s| s.value),
        );
        any_active |= sx.is_some_and(|s| s.active) || sy.is_some_and(|s| s.active);
    }
    any_active
}

struct DagPaintSnapshot {
    stage_id: Option<NodeId>,
    wires_id: Option<NodeId>,
    card_nodes: [Option<NodeId>; 4],
    memo_text_id: Option<NodeId>,
    table_text_id: Option<NodeId>,
    loupe_overlay_id: Option<NodeId>,
    loupe_ref_id: Option<NodeId>,
    palette: LuminousPalette,
    positions: [Point; 4],
    flashes: [f64; 4],
    packets: Vec<ActivePacketSegment>,
    filtered_count: usize,
    loupe_active: bool,
    loupe_pos: Point,
    loupe: OpticalLoupe,
}

fn snapshot_dag(state: &Rc<RefCell<DagState>>, at: Duration) -> Result<DagPaintSnapshot, UiError> {
    let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
    let hop_ms = HOP_DURATION_MS as f64;
    let mut packets = Vec::new();
    for p in &guard.packets {
        if at >= p.launch_at {
            let elapsed = at.saturating_sub(p.launch_at).as_secs_f64() * 1000.0;
            let hop_idx = (elapsed / hop_ms).floor() as usize;
            if hop_idx < 3 {
                packets.push(ActivePacketSegment {
                    edge_index: hop_idx,
                    progress: ((elapsed - (hop_idx as f64) * hop_ms) / hop_ms).clamp(0.0, 1.0),
                });
            }
        }
    }
    let flashes = guard.node_flashes.map(|slot| {
        slot.map_or(0.0, |start| {
            let elapsed = at.saturating_sub(start).as_secs_f64() * 1000.0;
            (1.0 - elapsed / (FLASH_DURATION_MS as f64)).clamp(0.0, 1.0)
        })
    });
    Ok(DagPaintSnapshot {
        stage_id: guard.stage_content_node,
        wires_id: guard.wires_node,
        card_nodes: guard.card_nodes,
        memo_text_id: guard.memo_text_node,
        table_text_id: guard.table_text_node,
        loupe_overlay_id: guard.loupe_overlay_node,
        loupe_ref_id: guard.loupe_ref_node,
        palette: guard.palette,
        positions: guard.positions,
        flashes,
        packets,
        filtered_count: guard.current_filtered_count(),
        loupe_active: guard.loupe_active,
        loupe_pos: guard.loupe_pos,
        loupe: guard.loupe,
    })
}

pub(super) fn paint_dag(
    tree: &mut UiTree,
    state: &Rc<RefCell<DagState>>,
    at: Duration,
) -> Result<(), UiError> {
    let snap = snapshot_dag(state, at)?;
    if let Some(s_id) = snap.stage_id
        && tree.contains(s_id)
    {
        let size = tree
            .bounds(s_id)
            .map_or(Size::new(820.0, STAGE_HEIGHT), |r| r.size());
        tree.set_content(s_id, dot_grid_primitives(size, snap.palette))?;
    }
    if let Some(w_id) = snap.wires_id
        && tree.contains(w_id)
    {
        tree.set_content(
            w_id,
            wire_and_pulse_primitives(&snap.positions, &snap.packets, snap.palette),
        )?;
    }
    for dag_id in DagNodeId::ALL {
        let idx = dag_id.index();
        if let Some(c_id) = snap.card_nodes[idx]
            && tree.contains(c_id)
        {
            tree.set_style(
                c_id,
                dag_card_style(snap.palette, dag_id, snap.positions[idx], snap.flashes[idx]),
            )?;
        }
    }
    if let Some(id) = snap.memo_text_id
        && tree.contains(id)
    {
        tree.set_text(id, format!("{} rows", snap.filtered_count))?;
    }
    if let Some(id) = snap.table_text_id
        && tree.contains(id)
    {
        tree.set_text(id, format!("{} virtual", snap.filtered_count))?;
    }
    if let Some(ov_id) = snap.loupe_overlay_id
        && tree.contains(ov_id)
    {
        tree.set_style(
            ov_id,
            loupe_overlay_style(snap.loupe_pos, snap.loupe_active),
        )?;
    }
    if let Some(r_id) = snap.loupe_ref_id
        && tree.contains(r_id)
    {
        if snap.loupe_active
            && let Some(s_id) = snap.stage_id
            && tree.contains(s_id)
        {
            tree.set_subtree_reference(
                r_id,
                Some((s_id, snap.loupe.magnification_affine(snap.loupe_pos))),
            )?;
        } else {
            tree.set_subtree_reference(r_id, None)?;
        }
    }
    Ok(())
}
