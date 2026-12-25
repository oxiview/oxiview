//! Animation driver, reactive bindings, and scenic image painting for [`super::ClearGlassStudio`].

use super::StudioState;
use super::backdrop::{ScenicBackdropPreset, render_scenic_backdrop};
use super::styles::{
    CLEAR_BLUR_SIGMA, FROSTED_BLUR_SIGMA, NAV_ITEMS, floating_window_style, focus_dim_scrim_style,
    icon_rail_style, lerp, nav_row_style, porcelain_pill_fg, sidebar_style, sidebar_tint_alpha_for,
    thumb_card_style,
};
use oxiview_base::{Color, PixelSize, Point, Rect, Size};
use oxiview_core::{AnimationStatus, NodeId, UiCommandSender, UiError, UiTree};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_scene::Primitive;
use oxiview_text::{RichText, TextSpan, TextSpanStyle};
use std::{cell::RefCell, rc::Rc, time::Duration};

const BACKDROP_RASTER_SIZE: PixelSize = PixelSize {
    width: 480,
    height: 300,
};
const HERO_RASTER_SIZE: PixelSize = PixelSize {
    width: 320,
    height: 180,
};
const THUMB_RASTER_SIZE: PixelSize = PixelSize {
    width: 120,
    height: 68,
};

pub(super) fn install_signal_bindings(
    root_id: NodeId,
    sender: UiCommandSender,
    state: Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let (clear_sig, focus_sig, blur_sig, pan_sig) = {
        let g = state.borrow();
        (g.clear_glass, g.focus_mode, g.blur_slider, g.pan_slider)
    };
    let last_clear = Rc::new(RefCell::new(clear_sig.get().unwrap_or(false)));
    let last_focus = Rc::new(RefCell::new(focus_sig.get().unwrap_or(false)));
    let last_blur = Rc::new(RefCell::new(blur_sig.get().unwrap_or(FROSTED_BLUR_SIGMA)));
    let last_pan = Rc::new(RefCell::new(pan_sig.get().unwrap_or(0.0)));

    effect(move || {
        let clear = clear_sig.get()?;
        let focus = focus_sig.get()?;
        let blur = blur_sig.get()?;
        let pan = pan_sig.get()?;
        let clear_changed = update_if_diff(&last_clear, clear, |a, b| a != b);
        let focus_changed = update_if_diff(&last_focus, focus, |a, b| a != b);
        let blur_changed = update_if_diff(&last_blur, blur, |a, b| (a - b).abs() > 0.01);
        let pan_changed = update_if_diff(&last_pan, pan, |a, b| (a - b).abs() > 0.005);
        let state_ref = Rc::clone(&state);
        sender
            .update(root_id, move |tree| {
                let reduced = tree.reduced_motion();
                {
                    let mut guard = state_ref
                        .try_borrow_mut()
                        .map_err(|_| UiError::HandlerBusy)?;
                    let at = guard.last_tick;
                    if clear_changed {
                        guard.retarget_clear(clear, at, reduced);
                    } else if blur_changed {
                        guard.blur_override_active = true;
                        guard.current_sigma = blur.clamp(6.0, 42.0);
                    }
                    if focus_changed {
                        guard.retarget_focus(focus, at, reduced);
                    }
                    if pan_changed {
                        guard.pan_x = pan.clamp(-1.0, 1.0);
                        guard.backdrop_dirty = true;
                    }
                }
                apply_glass_styles(tree, &state_ref)?;
                apply_nav_styles(tree, &state_ref)?;
                paint_scenic_surfaces(tree, &state_ref)?;
                wake_root(tree, Some(root_id))
            })
            .map_err(|error| ReactiveError::User(error.to_string()))
    })
    .map(|_| ())
    .map_err(|error| UiError::Reactive(error.to_string()))
}

fn update_if_diff<T: Copy>(cell: &RefCell<T>, next: T, changed: impl FnOnce(T, T) -> bool) -> bool {
    let mut prev = cell.borrow_mut();
    let diff = changed(*prev, next);
    *prev = next;
    diff
}

pub(super) fn step_studio_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<StudioState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (active, needs_paint) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        let sc = guard.clear_motion.as_ref().map(|m| m.sample(at));
        let sf = guard.focus_motion.as_ref().map(|m| m.sample(at));
        let clear_target = if guard.clear_glass.get().unwrap_or(false) {
            1.0
        } else {
            0.0
        };
        let focus_target = if guard.focus_mode.get().unwrap_or(false) {
            1.0
        } else {
            0.0
        };
        guard.current_clear_t = if reduced {
            clear_target
        } else {
            sc.map_or(clear_target, |s| s.value.clamp(0.0, 1.0))
        };
        guard.current_focus_t = if reduced {
            focus_target
        } else {
            sf.map_or(focus_target, |s| s.value.clamp(0.0, 1.0))
        };
        if !guard.blur_override_active {
            guard.current_sigma = lerp(FROSTED_BLUR_SIGMA, CLEAR_BLUR_SIGMA, guard.current_clear_t);
        }
        let active = !reduced && (sc.is_some_and(|s| s.active) || sf.is_some_and(|s| s.active));
        guard.settled = !active;
        let bg_size = guard
            .backdrop_node
            .and_then(|id| tree.bounds(id).ok())
            .map_or(Size::new(0.0, 0.0), |r| r.size());
        let resized = bg_size.width() > 2.0
            && bg_size.height() > 2.0
            && ((bg_size.width() - guard.last_backdrop_size.width()).abs() > 0.5
                || (bg_size.height() - guard.last_backdrop_size.height()).abs() > 0.5);
        (active, guard.backdrop_dirty || resized)
    };

    apply_glass_styles(tree, state)?;
    apply_nav_styles(tree, state)?;
    if needs_paint {
        paint_scenic_surfaces(tree, state)?;
    }

    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

pub(super) fn apply_glass_styles(
    tree: &mut UiTree,
    state: &Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let (clear_t, focus_t, sigma, win_id, rail_id, side_id, scrim_id, sigma_lbl) = {
        let g = state.borrow();
        (
            g.current_clear_t,
            g.current_focus_t,
            g.current_sigma,
            g.window_node,
            g.icon_rail_node,
            g.sidebar_node,
            g.scrim_node,
            g.sigma_label_node,
        )
    };
    let tint_a = sidebar_tint_alpha_for(clear_t);
    if let Some(id) = win_id
        && tree.contains(id)
    {
        tree.set_style(id, floating_window_style(clear_t))?;
    }
    if let Some(id) = rail_id
        && tree.contains(id)
    {
        tree.set_style(id, icon_rail_style(sigma, clear_t, focus_t))?;
    }
    if let Some(id) = side_id
        && tree.contains(id)
    {
        tree.set_style(id, sidebar_style(sigma, tint_a, clear_t, focus_t))?;
    }
    if let Some(id) = scrim_id
        && tree.contains(id)
    {
        tree.set_style(id, focus_dim_scrim_style(focus_t))?;
    }
    if let Some(id) = sigma_lbl
        && tree.contains(id)
    {
        let mode = if clear_t >= 0.5 { "Clear" } else { "Frosted" };
        tree.set_text(id, format!("Blur σ · {sigma:.0}pt ({mode})"))?;
    }
    Ok(())
}

pub(super) fn apply_nav_styles(
    tree: &mut UiTree,
    state: &Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let (active_nav, hovered_nav, nav_nodes, label_nodes) = {
        let g = state.borrow();
        (g.active_nav, g.hovered_nav, g.nav_nodes, g.nav_label_nodes)
    };
    for idx in 0..5 {
        let is_active = idx == active_nav;
        let is_hovered = !is_active && hovered_nav == Some(idx);
        if let Some(id) = nav_nodes[idx]
            && tree.contains(id)
        {
            tree.set_style(id, nav_row_style(is_active, is_hovered))?;
        }
        if let Some(lbl_id) = label_nodes[idx]
            && tree.contains(lbl_id)
        {
            let label = NAV_ITEMS[idx];
            let span = TextSpan {
                range: 0..label.len(),
                style: TextSpanStyle {
                    color: Some(if is_active {
                        porcelain_pill_fg()
                    } else {
                        Color::from_rgba8(0xF3, 0xF4, 0xF6, 0xEC)
                    }),
                    weight: Some(if is_active { 600 } else { 500 }),
                    ..TextSpanStyle::default()
                },
            };
            if let Ok(rich) = RichText::new(label, vec![span]) {
                tree.set_rich_text(lbl_id, rich)?;
            }
        }
    }
    Ok(())
}

pub(super) fn paint_scenic_surfaces(
    tree: &mut UiTree,
    state: &Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let (palette, preset, pan_x, pan_y, bg_node, hero_node, thumb_nodes) = {
        let mut g = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        if let Some(id) = g.backdrop_node
            && let Ok(bounds) = tree.bounds(id)
            && bounds.size().width() > 2.0
            && bounds.size().height() > 2.0
        {
            g.last_backdrop_size = bounds.size();
            g.backdrop_dirty = false;
        }
        (
            g.palette,
            g.preset,
            g.pan_x,
            g.pan_y,
            g.backdrop_node,
            g.hero_shot_node,
            g.thumb_nodes,
        )
    };

    if let Some(id) = bg_node
        && tree.contains(id)
    {
        let rect = node_rect(tree, id, Size::new(1120.0, 640.0));
        let img = render_scenic_backdrop(preset, BACKDROP_RASTER_SIZE, pan_x, pan_y);
        tree.set_content(id, vec![Primitive::Image(rect, img)])?;
    }

    if let Some(id) = hero_node
        && tree.contains(id)
    {
        let rect = node_rect(tree, id, Size::new(620.0, 216.0));
        let img = render_scenic_backdrop(preset, HERO_RASTER_SIZE, 0.0, 0.0);
        tree.set_content(id, vec![Primitive::Image(rect, img)])?;
    }

    for shot in ScenicBackdropPreset::ALL {
        let idx = shot.index();
        if let Some(id) = thumb_nodes[idx]
            && tree.contains(id)
        {
            tree.set_style(id, thumb_card_style(shot == preset, palette.iris))?;
            let rect = node_rect(tree, id, Size::new(140.0, 68.0));
            let img = render_scenic_backdrop(shot, THUMB_RASTER_SIZE, 0.0, 0.0);
            tree.set_content(id, vec![Primitive::Image(rect, img)])?;
        }
    }
    Ok(())
}

fn node_rect(tree: &UiTree, id: NodeId, fallback: Size) -> Rect {
    let size = tree.bounds(id).ok().map_or(fallback, |r| r.size());
    Rect::from_origin_size(
        Point::new(0.0, 0.0),
        Size::new(size.width().max(1.0), size.height().max(1.0)),
    )
}

pub(super) fn wake_root(tree: &mut UiTree, root: Option<NodeId>) -> Result<(), UiError> {
    if let Some(id) = root
        && tree.contains(id)
    {
        tree.wake_animation_driver(id)?;
    }
    Ok(())
}
