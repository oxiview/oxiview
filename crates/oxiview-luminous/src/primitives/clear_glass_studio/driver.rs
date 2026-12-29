//! Animation driver, reactive bindings, and scenic image painting for [`super::ClearGlassStudio`].

use super::StudioState;
use super::scenic::paint_scenic_surfaces;
use super::styles::{
    CLEAR_BLUR_SIGMA, FROSTED_BLUR_SIGMA, SIGMA_LABEL, floating_window_style,
    focus_dim_scrim_style, icon_rail_style, lerp, nav_row_style, sidebar_style,
    sidebar_tint_alpha_for,
};
use oxiview_base::{Affine, Color};
use oxiview_core::{AnimationStatus, NodeId, UiCommandSender, UiError, UiTree};
use oxiview_reactive::{ReactiveError, effect};

use std::{cell::RefCell, rc::Rc, time::Duration};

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
    let (clear_t, focus_t, sigma, win_id, rail_id, side_id, scrim_id, sigma_lbl, lang) = {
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
            g.lang,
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
    let mode = if clear_t >= 0.5 {
        lang.text("Clear", "清透")
    } else {
        lang.text("Frosted", "磨砂")
    };
    SIGMA_LABEL.paint(
        tree,
        sigma_lbl,
        format!("{} σ · {sigma:.0}pt ({mode})", lang.text("Blur", "模糊")),
        Color::from_rgba8(0xEF, 0xF5, 0xFF, 0xFF),
    )
}

// A text or weight replacement invalidates the containing layout, including the
// two expensive scenic layers. All variants already occupy the same grid cell.
pub(super) fn apply_selection(
    tree: &mut UiTree,
    state: &StudioState,
    index: usize,
    active: bool,
) -> Result<(), UiError> {
    if let Some(id) = state.icon_nodes[index].filter(|&id| tree.contains(id)) {
        tree.set_style(id, super::styles::rail_icon_style(active))?;
        tree.set_selected(id, active)?;
    }
    if let Some(id) = state.nav_nodes[index].filter(|&id| tree.contains(id)) {
        tree.set_style(id, nav_row_style(active, state.hovered_nav == Some(index)))?;
        tree.set_selected(id, active)?;
    }
    let [rest, selected] = state.nav_label_nodes[index];
    for (node, visible) in [
        (rest, !active),
        (selected, active),
        (state.breadcrumbs[index], active),
    ] {
        if let Some(id) = node.filter(|&id| tree.contains(id)) {
            tree.set_composite(id, Affine::IDENTITY, if visible { 1.0 } else { 0.0 })?;
        }
    }
    Ok(())
}

pub(super) fn apply_hover(
    tree: &mut UiTree,
    state: &StudioState,
    index: Option<usize>,
    hovered: bool,
) -> Result<(), UiError> {
    if let Some(index) = index
        && index != state.active_nav
        && let Some(id) = state.nav_nodes[index].filter(|&id| tree.contains(id))
    {
        tree.set_style(id, nav_row_style(false, hovered))?;
    }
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
