//! Animation driver, reactive bindings, and scenic image painting for [`super::ClearGlassStudio`].

use super::StudioState;
use super::backdrop::{ScenicBackdropPreset, render_scenic_backdrop};
use super::styles::{
    CLEAR_BLUR_SIGMA, FROSTED_BLUR_SIGMA, NAV_ITEMS, floating_window_style, focus_dim_scrim_style,
    icon_rail_style, lerp, nav_row_style, porcelain_pill_fg, sidebar_style, sidebar_tint_alpha_for,
    thumb_card_style,
};
use oxiview_base::{Affine, Color, PixelSize, Point, Rect, Size};
use oxiview_core::{AnimationStatus, NodeId, UiCommandSender, UiError, UiTree};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_scene::Primitive;
use oxiview_text::{RichText, TextSpan, TextSpanStyle};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(super) struct ScenicFrame {
    preset: ScenicBackdropPreset,
    size: PixelSize,
    image: oxiview_base::RgbaImage,
    placement: Rect,
}

pub(super) fn install_signal_bindings(
    root_id: NodeId,
    sender: UiCommandSender,
    state: Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let (clear_sig, focus_sig, blur_sig, pan_sig) = {
        let g = state.borrow();
        (g.clear_glass, g.focus_mode, g.blur_slider, g.pan_slider)
    };
    let last_blur = Rc::new(RefCell::new(blur_sig.get().unwrap_or(FROSTED_BLUR_SIGMA)));
    let last_pan = Rc::new(RefCell::new(pan_sig.get().unwrap_or(0.0)));

    effect(move || {
        let clear = clear_sig.get()?;
        let _ = focus_sig.get()?;
        let blur = blur_sig.get()?;
        let pan = pan_sig.get()?;
        let blur_changed = update_if_diff(&last_blur, blur, |a, b| (a - b).abs() > 0.01);
        let pan_changed = update_if_diff(&last_pan, pan, |a, b| (a - b).abs() > 0.005);
        let state_ref = Rc::clone(&state);
        sender
            .update(root_id, move |tree| {
                {
                    let mut guard = state_ref
                        .try_borrow_mut()
                        .map_err(|_| UiError::HandlerBusy)?;
                    if blur_changed {
                        let target = if clear {
                            CLEAR_BLUR_SIGMA
                        } else {
                            FROSTED_BLUR_SIGMA
                        };
                        // Updating the slider to the preset endpoint must not interrupt
                        // the spring that interpolates the displayed blur.
                        guard.blur_override =
                            ((blur - target).abs() > 0.01).then(|| blur.clamp(6.0, 42.0));
                    }
                    if pan_changed {
                        guard.pan_x = pan.clamp(-1.0, 1.0);
                    }
                }
                apply_glass_styles(tree, &state_ref)?;
                apply_nav_styles(tree, &state_ref)?;
                if pan_changed {
                    paint_scenic_surfaces(tree, &state_ref)?;
                }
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
    let active = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        // Start input-driven springs at the wake frame. The previous tick can
        // precede the click by minutes when the studio was settled.
        let clear = guard.clear_glass.get().unwrap_or(false);
        let focus = guard.focus_mode.get().unwrap_or(false);
        if clear != guard.clear_target {
            guard.retarget_clear(clear, at, reduced);
        }
        if focus != guard.focus_target {
            guard.retarget_focus(focus, at, reduced);
        }
        let sc = guard.clear_motion.as_ref().map(|m| m.sample(at));
        let sf = guard.focus_motion.as_ref().map(|m| m.sample(at));
        let clear_target = if clear { 1.0 } else { 0.0 };
        let focus_target = if focus { 1.0 } else { 0.0 };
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
        guard.current_sigma = guard
            .blur_override
            .unwrap_or_else(|| lerp(FROSTED_BLUR_SIGMA, CLEAR_BLUR_SIGMA, guard.current_clear_t));
        let active = !reduced && (sc.is_some_and(|s| s.active) || sf.is_some_and(|s| s.active));
        guard.settled = !active;
        active
    };

    apply_glass_styles(tree, state)?;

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
    let (active_nav, hovered_nav, nav_nodes, label_nodes, icon_nodes) = {
        let g = state.borrow();
        (
            g.active_nav,
            g.hovered_nav,
            g.nav_nodes,
            g.nav_label_nodes,
            g.icon_nodes,
        )
    };
    if let Some(id) = state
        .borrow()
        .breadcrumb_node
        .filter(|&id| tree.contains(id))
    {
        tree.set_text(id, format!("{}  /  Spring launch", NAV_ITEMS[active_nav]))?;
    }
    for idx in 0..5 {
        let is_active = idx == active_nav;
        let is_hovered = !is_active && hovered_nav == Some(idx);
        if let Some(id) = icon_nodes[idx].filter(|&id| tree.contains(id)) {
            tree.set_style(id, super::styles::rail_icon_style(is_active))?;
            tree.set_selected(id, is_active)?;
        }
        if let Some(id) = nav_nodes[idx]
            && tree.contains(id)
        {
            tree.set_style(id, nav_row_style(is_active, is_hovered))?;
            tree.set_selected(id, is_active)?;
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
                        Color::from_rgba8(0xF7, 0xFA, 0xFF, 0xFF)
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
    let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    let preset = guard.preset;
    let pan = Point::new(guard.pan_x, guard.pan_y);
    if let Some(id) = guard.backdrop_node.filter(|&id| tree.contains(id)) {
        paint_frame(tree, id, preset, Some(pan), &mut guard.scenic[0])?;
    }
    if let Some(id) = guard.hero_shot_node.filter(|&id| tree.contains(id)) {
        paint_frame(tree, id, preset, None, &mut guard.scenic[1])?;
    }
    for shot in ScenicBackdropPreset::ALL {
        let idx = shot.index();
        if let Some(id) = guard.thumb_nodes[idx].filter(|&id| tree.contains(id)) {
            tree.set_style(id, thumb_card_style(shot == preset, guard.palette.iris))?;
            paint_frame(tree, id, shot, None, &mut guard.scenic[idx + 2])?;
        }
    }
    Ok(())
}

// Pan outside the repaint boundary. The overscan stays in layer space, so
// moving the wallpaper cannot invalidate its pixels or the separate hero shot.
fn paint_frame(
    tree: &mut UiTree,
    id: NodeId,
    preset: ScenicBackdropPreset,
    pan: Option<Point>,
    slot: &mut Option<ScenicFrame>,
) -> Result<(), UiError> {
    let bounds = tree.bounds(id)?.size();
    if bounds.width() < 2.0 || bounds.height() < 2.0 {
        return Ok(());
    }
    let placement = if let Some(p) = pan {
        let mx = bounds.width() * 0.14;
        let my = bounds.height() * 0.07;
        let shift = Affine::new([1., 0., 0., 1., -mx * p.x(), -my * p.y()]);
        tree.set_composite(id, shift, 1.)?;
        Rect::from_origin_size(
            Point::new(-mx, -my),
            Size::new(bounds.width() + 2.0 * mx, bounds.height() + 2.0 * my),
        )
    } else {
        Rect::from_origin_size(Point::new(0.0, 0.0), bounds)
    };
    let size = placement.size();
    let scale = (4096.0 / size.width().max(size.height())).min(2.0);
    let raster = PixelSize {
        width: (size.width() * scale).ceil() as u32,
        height: (size.height() * scale).ceil() as u32,
    };
    let image = if let Some(cache) = slot
        && cache.size == raster
        && cache.preset == preset
    {
        if cache.placement == placement {
            return Ok(());
        }
        cache.image.clone()
    } else {
        render_scenic_backdrop(preset, raster, 0.0, 0.0)
    };
    tree.set_content(id, vec![Primitive::Image(placement, image.clone())])?;
    *slot = Some(ScenicFrame {
        preset,
        size: raster,
        image,
        placement,
    });
    Ok(())
}

pub(super) fn wake_root(tree: &mut UiTree, root: Option<NodeId>) -> Result<(), UiError> {
    if let Some(id) = root
        && tree.contains(id)
    {
        tree.wake_animation_driver(id)?;
    }
    Ok(())
}
