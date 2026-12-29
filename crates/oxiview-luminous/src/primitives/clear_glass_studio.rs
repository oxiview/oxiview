//! Dual-rail Frosted Matte Acrylic & Clear Liquid Glass workbench showcase
//! ([`ClearGlassStudio`]) backed by a procedural high-dynamic-range alpine wallpaper.

pub mod backdrop;
mod driver;
mod scenic;
mod sidebar;
mod stage;
mod styles;

pub use backdrop::{ScenicBackdropPreset, render_scenic_backdrop};

use crate::LuminousLanguage;
use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousSprings};
use driver::{
    apply_glass_styles, apply_hover, apply_selection, install_signal_bindings, step_studio_driver,
    wake_root,
};

use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node};
use oxiview_reactive::{Signal, signal};
use oxiview_style::motion::{Easing, Motion, MotionSpec};
use scenic::{ScenicSlot, paint_scenic_surfaces};
use sidebar::{build_glass_sidebar, build_icon_rail};
use stage::build_project_stage;
use std::{cell::RefCell, rc::Rc, time::Duration};
use styles::{
    CLEAR_BLUR_SIGMA, FROSTED_BLUR_SIGMA, backdrop_layer_style, floating_window_style,
    focus_dim_scrim_style, lerp, outer_shell_style, sidebar_rim_alpha_for, sidebar_tint_alpha_for,
};

pub(super) struct StudioState {
    lang: LuminousLanguage,
    pub palette: LuminousPalette,
    pub clear_glass: Signal<bool>,
    pub focus_mode: Signal<bool>,
    pub blur_slider: Signal<f64>,
    pub pan_slider: Signal<f64>,
    pub preset: ScenicBackdropPreset,
    pub active_nav: usize,
    pub hovered_nav: Option<usize>,
    pub pan_x: f64,
    pub pan_y: f64,
    pub clear_motion: Option<Motion>,
    pub focus_motion: Option<Motion>,
    pub current_clear_t: f64,
    pub current_focus_t: f64,
    pub current_sigma: f64,
    clear_target: bool,
    focus_target: bool,
    blur_override: Option<f64>,
    pub settled: bool,
    scenic: [ScenicSlot; 6],
    pixel_budget: Option<usize>,
    pub breadcrumbs: [Option<NodeId>; 5],
    pub icon_nodes: [Option<NodeId>; 5],
    pub min_height: f64,
    pub root_node: Option<NodeId>,
    pub backdrop_node: Option<NodeId>,
    pub scrim_node: Option<NodeId>,
    pub window_node: Option<NodeId>,
    pub icon_rail_node: Option<NodeId>,
    pub sidebar_node: Option<NodeId>,
    pub sigma_label_node: Option<NodeId>,
    pub hero_shot_node: Option<NodeId>,
    pub nav_nodes: [Option<NodeId>; 5],
    pub nav_label_nodes: [[Option<NodeId>; 2]; 5],
    pub thumb_nodes: [Option<NodeId>; 4],
}

impl StudioState {
    fn new(palette: LuminousPalette, min_height: f64) -> Result<Self, Error> {
        Ok(Self {
            palette,
            lang: LuminousLanguage::default(),
            clear_glass: signal(false)?,
            focus_mode: signal(false)?,
            blur_slider: signal(FROSTED_BLUR_SIGMA)?,
            pan_slider: signal(0.0)?,
            preset: ScenicBackdropPreset::AlpinePineRidge,
            active_nav: 1,
            hovered_nav: None,
            pan_x: 0.0,
            pan_y: 0.0,
            clear_motion: Motion::new(0.0).ok(),
            focus_motion: Motion::new(0.0).ok(),
            current_clear_t: 0.0,
            current_focus_t: 0.0,
            current_sigma: FROSTED_BLUR_SIGMA,
            clear_target: false,
            focus_target: false,
            blur_override: None,
            settled: true,
            scenic: Default::default(),
            pixel_budget: None,
            breadcrumbs: [None; 5],
            icon_nodes: [None; 5],
            min_height,
            root_node: None,
            backdrop_node: None,
            scrim_node: None,
            window_node: None,
            icon_rail_node: None,
            sidebar_node: None,
            sigma_label_node: None,
            hero_shot_node: None,
            nav_nodes: [None; 5],
            nav_label_nodes: [[None; 2]; 5],
            thumb_nodes: [None; 4],
        })
    }

    pub(super) fn retarget_clear(&mut self, enabled: bool, at: Duration, reduced: bool) {
        let target = if enabled { 1.0 } else { 0.0 };
        self.clear_target = enabled;
        self.blur_override = None;
        let _ = self.blur_slider.set_if_changed(if enabled {
            CLEAR_BLUR_SIGMA
        } else {
            FROSTED_BLUR_SIGMA
        });
        let spec = optical_motion_spec(reduced);
        if let Some(m) = &mut self.clear_motion {
            let _ = m.retarget(target, spec, at);
        }
        if reduced {
            self.current_clear_t = target;
            self.current_sigma = lerp(FROSTED_BLUR_SIGMA, CLEAR_BLUR_SIGMA, target);
        }
        self.settled = reduced;
    }

    pub(super) fn retarget_focus(&mut self, enabled: bool, at: Duration, reduced: bool) {
        self.focus_target = enabled;
        let target = if enabled { 1.0 } else { 0.0 };
        let spec = optical_motion_spec(reduced);
        if let Some(m) = &mut self.focus_motion {
            let _ = m.retarget(target, spec, at);
        }
        if reduced {
            self.current_focus_t = target;
        }
        self.settled = reduced;
    }
}

fn optical_motion_spec(reduced: bool) -> MotionSpec {
    if reduced {
        MotionSpec::Timed {
            duration: Duration::ZERO,
            easing: Easing::Linear,
        }
    } else {
        MotionSpec::Spring(LuminousSprings::DYNAMIC_ISLAND)
    }
}

/// Handle controlling and inspecting a mounted [`ClearGlassStudio`].
#[derive(Clone)]
#[must_use]
pub struct ClearGlassStudioHandle {
    state: Rc<RefCell<StudioState>>,
}

impl ClearGlassStudioHandle {
    /// Toggles `Clear glass` (`false` = Frosted Matte Acrylic, `true` = Clear Liquid Glass).
    ///
    /// # Errors
    /// Returns a tree error if updating styles or waking the animation driver fails.
    pub fn set_clear_glass(
        &self,
        tree: &mut UiTree,
        enabled: bool,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let root = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let _ = guard.clear_glass.set_if_changed(enabled);
            guard.retarget_clear(enabled, at, reduced);
            guard.root_node
        };
        apply_glass_styles(tree, &self.state)?;
        wake_root(tree, root)
    }

    /// Toggles `Focus mode`, dimming outer scenic wallpaper luminance and chrome distractions.
    ///
    /// # Errors
    /// Returns a tree error if updating styles or waking the animation driver fails.
    pub fn set_focus_mode(
        &self,
        tree: &mut UiTree,
        enabled: bool,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let root = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let _ = guard.focus_mode.set_if_changed(enabled);
            guard.retarget_focus(enabled, at, reduced);
            guard.root_node
        };
        apply_glass_styles(tree, &self.state)?;
        wake_root(tree, root)
    }

    /// Switches the active scenic alpine wallpaper and hero shot preset.
    ///
    /// # Errors
    /// Returns a tree error if repainting the scenic backdrop or thumbnails fails.
    pub fn set_preset(
        &self,
        tree: &mut UiTree,
        preset: ScenicBackdropPreset,
    ) -> Result<(), UiError> {
        {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.preset = preset;
        }
        paint_scenic_surfaces(tree, &self.state)
    }

    /// Sets the active workspace navigation row (`0..5`).
    ///
    /// # Errors
    /// Returns a tree error if updating navigation row styles fails.
    pub fn set_active_nav(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let mut guard = self
            .state
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let next = index.min(4);
        let previous = guard.active_nav;
        if next != previous {
            apply_selection(tree, &guard, previous, false)?;
            apply_selection(tree, &guard, next, true)?;
            guard.active_nav = next;
        }
        Ok(())
    }

    /// Sets the hovered workspace navigation row (`Some(0..5)` illuminates the liquid-glass pill).
    ///
    /// # Errors
    /// Returns a tree error if updating navigation row styles fails.
    pub fn set_hovered_nav(&self, tree: &mut UiTree, index: Option<usize>) -> Result<(), UiError> {
        let mut guard = self
            .state
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let next = index.map(|i| i.min(4));
        if next != guard.hovered_nav {
            apply_hover(tree, &guard, guard.hovered_nav, false)?;
            apply_hover(tree, &guard, next, true)?;
            guard.hovered_nav = next;
        }
        Ok(())
    }

    /// Shifts the scenic alpine backdrop pan offsets (`pan_x`, `pan_y`) and repaints.
    ///
    /// # Errors
    /// Returns a tree error if repainting the backdrop fails.
    pub fn set_backdrop_pan(
        &self,
        tree: &mut UiTree,
        pan_x: f64,
        pan_y: f64,
    ) -> Result<(), UiError> {
        {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.pan_x = if pan_x.is_finite() {
                pan_x.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            guard.pan_y = if pan_y.is_finite() {
                pan_y.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let _ = guard.pan_slider.set_if_changed(guard.pan_x);
        }
        paint_scenic_surfaces(tree, &self.state)
    }

    /// Returns the current interpolated sidebar `backdrop_blur` sigma in logical points.
    #[must_use]
    pub fn sidebar_blur_sigma(&self) -> f64 {
        self.state.borrow().current_sigma
    }

    /// Returns the current interpolated sidebar surface tint alpha (`0.08..=0.58`).
    #[must_use]
    pub fn sidebar_tint_alpha(&self) -> f64 {
        sidebar_tint_alpha_for(self.state.borrow().current_clear_t)
    }

    /// Returns the current interpolated sidebar specular rim alpha (`0.10..=0.26`).
    #[must_use]
    pub fn sidebar_rim_alpha(&self) -> f64 {
        sidebar_rim_alpha_for(self.state.borrow().current_clear_t)
    }

    /// Returns whether `Clear glass` mode is currently enabled.
    #[must_use]
    pub fn is_clear_glass(&self) -> bool {
        self.state.borrow().clear_glass.get().unwrap_or(false)
    }

    /// Returns whether `Focus mode` is currently enabled.
    #[must_use]
    pub fn is_focus_mode(&self) -> bool {
        self.state.borrow().focus_mode.get().unwrap_or(false)
    }

    /// Returns the active [`ScenicBackdropPreset`].
    #[must_use]
    pub fn preset(&self) -> ScenicBackdropPreset {
        self.state.borrow().preset
    }

    /// Returns the active workspace navigation row index (`0..5`).
    #[must_use]
    pub fn active_nav(&self) -> usize {
        self.state.borrow().active_nav
    }

    /// Returns the currently hovered workspace navigation row index, if any.
    #[must_use]
    pub fn hovered_nav(&self) -> Option<usize> {
        self.state.borrow().hovered_nav
    }

    /// Returns whether all optical transition springs have settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        let state = self.state.borrow();
        state.settled && !state.scenic.iter().any(ScenicSlot::pending)
    }

    /// Returns the mounted Tier 2 translucent glass sidebar node identity, if mounted.
    #[must_use]
    pub fn sidebar_node(&self) -> Option<NodeId> {
        self.state.borrow().sidebar_node
    }

    /// Returns the mounted workspace navigation row node identity for `index`, if mounted.
    #[must_use]
    pub fn nav_node(&self, index: usize) -> Option<NodeId> {
        self.state.borrow().nav_nodes.get(index).copied().flatten()
    }
}

/// Dual-rail Frosted Matte Acrylic & Clear Liquid Glass workbench showcase floating over a
/// procedural high-dynamic-range alpine wallpaper.
#[must_use]
pub struct ClearGlassStudio {
    state: Rc<RefCell<StudioState>>,
}

impl ClearGlassStudio {
    /// Creates a new [`ClearGlassStudio`] resting in Frosted Matte Acrylic (`Clear glass = OFF`).
    ///
    /// # Errors
    /// Returns [`Error::Ui`] if reactive signal creation fails.
    pub fn new(palette: LuminousPalette) -> Result<Self, Error> {
        Ok(Self {
            state: Rc::new(RefCell::new(StudioState::new(palette, 640.0)?)),
        })
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(self, lang: LuminousLanguage) -> Self {
        self.state.borrow_mut().lang = lang;
        self
    }

    /// Overrides the minimum logical height of the scenic studio showcase shell.
    pub fn min_height(self, height: f64) -> Self {
        if let Ok(mut guard) = self.state.try_borrow_mut() {
            guard.min_height = height.max(480.0);
        }
        self
    }

    /// Restores a previous studio's preferences into this instance's own signals.
    /// Settles transitions at their selected endpoints and leaves hover and mounted IDs behind.
    pub fn restore_state(self, previous: &ClearGlassStudioHandle) -> Self {
        if let Ok(old) = previous.state.try_borrow()
            && let Ok(mut state) = self.state.try_borrow_mut()
        {
            // A rebuilt view must not subscribe to the old owner's signals.
            let clear =
                oxiview_reactive::untrack(|| old.clear_glass.get()).unwrap_or(old.clear_target);
            let focus =
                oxiview_reactive::untrack(|| old.focus_mode.get()).unwrap_or(old.focus_target);
            let base = if clear {
                CLEAR_BLUR_SIGMA
            } else {
                FROSTED_BLUR_SIGMA
            };
            let blur = oxiview_reactive::untrack(|| old.blur_slider.get())
                .unwrap_or_else(|_| old.blur_override.unwrap_or(base));
            let pan = oxiview_reactive::untrack(|| old.pan_slider.get()).unwrap_or(old.pan_x);
            state.active_nav = old.active_nav;
            state.preset = old.preset;
            state.pan_x = pan;
            state.pan_y = old.pan_y;
            state.clear_target = clear;
            state.focus_target = focus;
            state.current_clear_t = if clear { 1. } else { 0. };
            state.current_focus_t = if focus { 1. } else { 0. };
            state.clear_motion = Motion::new(state.current_clear_t).ok();
            state.focus_motion = Motion::new(state.current_focus_t).ok();
            state.current_sigma = blur;
            state.blur_override = ((blur - base).abs() > 0.01).then_some(blur);
            let _ = state.clear_glass.set_if_changed(clear);
            let _ = state.focus_mode.set_if_changed(focus);
            let _ = state.blur_slider.set_if_changed(blur);
            let _ = state.pan_slider.set_if_changed(pan);
        }
        self
    }

    /// Spreads scenic rasterization across successive frames. A previous studio
    /// can supply completed images when a theme change rebuilds the view.
    /// A cold visible surface shows the same scene at preview resolution until ready.
    pub fn prewarm_scenery(self, previous: Option<&ClearGlassStudioHandle>) -> Self {
        {
            let mut state = self.state.borrow_mut();
            state.pixel_budget = Some(128 * 1024);
            if let Some(previous) = previous.and_then(|h| h.state.try_borrow().ok()) {
                for (slot, old) in state.scenic.iter_mut().zip(&previous.scenic) {
                    slot.reuse(old);
                }
            }
        }
        self
    }

    /// Returns a cloneable handle for controlling and inspecting the studio.
    pub fn handle(&self) -> ClearGlassStudioHandle {
        ClearGlassStudioHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let (palette, min_height, lang, clear_t, focus_t) = {
            let g = self.state.borrow();
            (
                g.palette,
                g.min_height,
                g.lang,
                g.current_clear_t,
                g.current_focus_t,
            )
        };

        let bg_ref = Rc::clone(&self.state);
        // The wallpaper exceeds the glyph atlas. Retain the raster across glass-only frames.
        let backdrop_layer = node()
            .repaint_boundary()
            .style(backdrop_layer_style())
            .on_mount(move |id| {
                if let Ok(mut guard) = bg_ref.try_borrow_mut() {
                    guard.backdrop_node = Some(id);
                }
            });

        let backdrop_layer = if let Some(budget) = self.state.borrow().pixel_budget {
            let work = Rc::clone(&self.state);
            backdrop_layer
                .on_animation_frame(move |tree, _, _| scenic::advance_scenery(tree, &work, budget))
        } else {
            backdrop_layer
        };

        let scrim_ref = Rc::clone(&self.state);
        let focus_scrim = node()
            .style(focus_dim_scrim_style(focus_t))
            .on_mount(move |id| {
                if let Ok(mut guard) = scrim_ref.try_borrow_mut() {
                    guard.scrim_node = Some(id);
                }
            });

        let win_ref = Rc::clone(&self.state);
        let floating_window = node()
            .style(floating_window_style(clear_t))
            .on_mount(move |id| {
                if let Ok(mut guard) = win_ref.try_borrow_mut() {
                    guard.window_node = Some(id);
                }
            })
            .child(build_icon_rail(Rc::clone(&self.state)))
            .child(build_glass_sidebar(palette, Rc::clone(&self.state)))
            .child(build_project_stage(palette, Rc::clone(&self.state)));

        let mount_ref = Rc::clone(&self.state);
        let bind_ref = Rc::clone(&self.state);
        let driver_ref = Rc::clone(&self.state);

        let layout_state = self.state;
        node()
            .on_layout_change(move |tree, _, _| paint_scenic_surfaces(tree, &layout_state))
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Clear Glass Studio Workbench", "玻璃工作台"),
            ))
            .style(outer_shell_style(min_height))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_binding(move |root_id, sender| install_signal_bindings(root_id, sender, bind_ref))
            .on_animation_frame(move |tree, _id, at| step_studio_driver(tree, at, &driver_ref))
            .child(backdrop_layer)
            .child(focus_scrim)
            .child(floating_window)
    }
}

fn preset_action(
    view: View,
    state: &Rc<RefCell<StudioState>>,
    preset: ScenicBackdropPreset,
) -> View {
    let handle = ClearGlassStudioHandle {
        state: Rc::clone(state),
    };
    view.focusable(oxiview_core::FocusPolicy::Tab)
        .on_action(
            oxiview_core::Action::new("studio.preset", preset.localized_label(state.borrow().lang)),
            move |event, _, commands| {
                let handle = handle.clone();
                commands.update(event.target, move |tree| handle.set_preset(tree, preset));
            },
        )
        .activate_with("studio.preset")
}
