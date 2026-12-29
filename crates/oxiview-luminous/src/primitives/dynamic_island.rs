//! Interruptible spring-morphed hardware status capsule ([`DynamicStatusIsland`])
//! with velocity-preserving mid-flight retargeting and blur-bridged content crossfade.

mod render;

use crate::LuminousLanguage;
use crate::comet::{CometBorderTrail, CometClock, CometFrame, CometTrailOptions};
use crate::controls::{ButtonVariant, LuminousButton};
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, Point, Rect, Size};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_style::{
    Alignment, FlexDirection, LayoutStyle, Length, Style,
    motion::{Easing, Motion, MotionSpec},
};
use render::{
    capsule_style, comet_options, content_style, graphic_box_style, overlay_fill_style, state_copy,
    state_graphic,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const CROSSFADE_MS: u64 = 180;
const CROSSFADE_BLUR: f64 = 6.0;

/// Operating state of [`DynamicStatusIsland`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IslandState {
    /// Resting `152x36` capsule (`0.0 FPS`, comet inactive).
    #[default]
    Idle,
    /// `252x40` active shader compilation capsule with rotating cyan arc and cyan/indigo comet.
    Compiling,
    /// `316x74` expanded frame profiler with 18-bar gradient sparkline and iris/cyan comet.
    Profiler,
    /// `196x38` verification capsule with emerald checkmark and emerald comet.
    Verified,
}

impl IslandState {
    /// Target `(width, height, corner_radius)` in logical points.
    #[must_use]
    pub const fn geometry(self) -> (f64, f64, f64) {
        match self {
            Self::Idle => (152.0, 36.0, 18.0),
            Self::Compiling => (252.0, 40.0, 20.0),
            Self::Profiler => (316.0, 74.0, 16.0),
            Self::Verified => (196.0, 38.0, 19.0),
        }
    }

    /// Returns the next state in the four-state cycle.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Idle => Self::Compiling,
            Self::Compiling => Self::Profiler,
            Self::Profiler => Self::Verified,
            Self::Verified => Self::Idle,
        }
    }
}

struct IslandInner {
    lang: LuminousLanguage,
    palette: LuminousPalette,
    state: IslandState,
    width_motion: Option<Motion>,
    height_motion: Option<Motion>,
    radius_motion: Option<Motion>,
    fade_motion: Option<Motion>,
    current_w: f64,
    current_h: f64,
    current_r: f64,
    morph_settled: bool,
    clock: CometClock,
    last_tick: Duration,
    root_node: Option<NodeId>,
    capsule_node: Option<NodeId>,
    stroke_node: Option<NodeId>,
    content_node: Option<NodeId>,
    graphic_node: Option<NodeId>,
    title_node: Option<NodeId>,
    meta_node: Option<NodeId>,
}

impl IslandInner {
    fn new(palette: LuminousPalette) -> Self {
        let (w, h, r) = IslandState::Idle.geometry();
        Self {
            palette,
            lang: LuminousLanguage::default(),
            state: IslandState::Idle,
            width_motion: Motion::new(w).ok(),
            height_motion: Motion::new(h).ok(),
            radius_motion: Motion::new(r).ok(),
            fade_motion: Motion::new(1.0).ok(),
            current_w: w,
            current_h: h,
            current_r: r,
            morph_settled: true,
            clock: CometClock::default(),
            last_tick: Duration::ZERO,
            root_node: None,
            capsule_node: None,
            stroke_node: None,
            content_node: None,
            graphic_node: None,
            title_node: None,
            meta_node: None,
        }
    }

    fn retarget(&mut self, next: IslandState, at: Duration, reduced: bool) {
        self.state = next;
        self.last_tick = at;
        let (w, h, r) = next.geometry();
        let spec = if reduced {
            MotionSpec::Timed {
                duration: Duration::ZERO,
                easing: Easing::Linear,
            }
        } else {
            MotionSpec::Spring(LuminousSprings::DYNAMIC_ISLAND)
        };
        if let Some(m) = &mut self.width_motion {
            let _ = m.retarget(w, spec, at);
        }
        if let Some(m) = &mut self.height_motion {
            let _ = m.retarget(h, spec, at);
        }
        if let Some(m) = &mut self.radius_motion {
            let _ = m.retarget(r, spec, at);
        }
        self.fade_motion = Motion::new(if reduced { 1.0 } else { 0.0 }).ok();
        if !reduced && let Some(m) = &mut self.fade_motion {
            let _ = m.retarget(
                1.0,
                MotionSpec::Timed {
                    duration: Duration::from_millis(CROSSFADE_MS),
                    easing: Easing::EaseOut,
                },
                at,
            );
        }
        self.morph_settled = reduced;
    }
}

/// Handle controlling a mounted [`DynamicStatusIsland`].
#[derive(Clone)]
#[must_use]
pub struct DynamicIslandHandle {
    inner: Rc<RefCell<IslandInner>>,
}

impl DynamicIslandHandle {
    /// Transitions the island to `state` at `at` with velocity-preserving mid-flight retargeting.
    ///
    /// # Errors
    /// Returns a tree error if updating text or waking the animation driver fails.
    pub fn set_state(
        &self,
        tree: &mut UiTree,
        state: IslandState,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root, title_node, meta_node, lang) = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.retarget(state, at, reduced);
            (
                guard.root_node,
                guard.title_node,
                guard.meta_node,
                guard.lang,
            )
        };
        apply_state_copy(tree, state, lang, title_node, meta_node)?;
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Advances the island to the next [`IslandState`] in the cycle.
    ///
    /// # Errors
    /// Returns a tree error if updating the state fails.
    pub fn cycle(&self, tree: &mut UiTree, at: Duration) -> Result<(), UiError> {
        let next = self.inner.borrow().state.next();
        self.set_state(tree, next, at)
    }

    /// Returns the active [`IslandState`].
    #[must_use]
    pub fn state(&self) -> IslandState {
        self.inner.borrow().state
    }

    /// Returns the current interpolated `(width, height, radius)` in logical points.
    #[must_use]
    pub fn current_dimensions(&self) -> (f64, f64, f64) {
        let guard = self.inner.borrow();
        (guard.current_w, guard.current_h, guard.current_r)
    }

    /// Returns whether the capsule's dimension springs and crossfade have settled.
    #[must_use]
    pub fn is_morph_settled(&self) -> bool {
        self.inner.borrow().morph_settled
    }

    /// Returns the mounted hardware capsule node identity, if mounted.
    #[must_use]
    pub fn capsule_node(&self) -> Option<NodeId> {
        self.inner.borrow().capsule_node
    }
}

/// Centered `#0B0D13` hardware status capsule morphing across [`IslandState`] values via
/// [`LuminousSprings::DYNAMIC_ISLAND`] with mid-flight interruption and blur-bridged crossfade.
#[must_use]
pub struct DynamicStatusIsland {
    inner: Rc<RefCell<IslandInner>>,
}

impl DynamicStatusIsland {
    /// Creates a new [`DynamicStatusIsland`] resting in [`IslandState::Idle`].
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            inner: Rc::new(RefCell::new(IslandInner::new(palette))),
        }
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(self, lang: LuminousLanguage) -> Self {
        self.inner.borrow_mut().lang = lang;
        self
    }

    /// Returns a cloneable handle for controlling and inspecting the island.
    pub fn handle(&self) -> DynamicIslandHandle {
        DynamicIslandHandle {
            inner: Rc::clone(&self.inner),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.inner.borrow().palette;
        let lang = self.inner.borrow().lang;
        let capsule = build_capsule_view(palette, Rc::clone(&self.inner));
        let buttons = build_trigger_buttons(palette, Rc::clone(&self.inner));
        let mount_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);

        node()
            .style(Style {
                border_color: Color::from_rgba8(0, 0, 0, 0),
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    align_items: Alignment::Center,
                    row_gap: Length::Points(14.0),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Dynamic Status Island", "动态状态岛"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .child(
                node()
                    .style(Style {
                        background: palette.well,
                        border_color: palette.border_hairline,
                        border_radii: oxiview_base::CornerRadii::uniform(12.),
                        layout: LayoutStyle {
                            width: Length::Percent(1.),
                            height: Length::Points(156.),
                            justify_content: oxiview_style::ContentAlignment::Center,
                            align_items: Alignment::Center,
                            border_width: oxiview_style::Edges::all(1.),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .child(capsule),
            )
            .child(buttons)
            .on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, _id, at| step_island_driver(tree, at, &driver_ref),
            ))
    }
}

fn build_capsule_view(palette: LuminousPalette, inner: Rc<RefCell<IslandInner>>) -> View {
    let cap_ref = Rc::clone(&inner);
    let stroke_ref = Rc::clone(&inner);
    let content_ref = Rc::clone(&inner);
    let graphic_ref = Rc::clone(&inner);
    let title_ref = Rc::clone(&inner);
    let meta_ref = Rc::clone(&inner);

    let (w, h, r) = IslandState::Idle.geometry();
    let (init_title, init_meta) = state_copy(IslandState::Idle, inner.borrow().lang);

    let stroke = node().style(overlay_fill_style()).on_mount(move |id| {
        if let Ok(mut guard) = stroke_ref.try_borrow_mut() {
            guard.stroke_node = Some(id);
        }
    });

    let graphic = node()
        .style(Style {
            hit_test: false,
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                width: Length::Points(18.0),
                height: Length::Points(18.0),
                flex_shrink: 0.0,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .on_mount(move |id| {
            if let Ok(mut guard) = graphic_ref.try_borrow_mut() {
                guard.graphic_node = Some(id);
            }
        });

    let title_view = text(
        init_title,
        luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_primary),
    )
    .on_mount(move |id| {
        if let Ok(mut guard) = title_ref.try_borrow_mut() {
            guard.title_node = Some(id);
        }
    });

    let meta_view = text(
        init_meta,
        luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
    )
    .on_mount(move |id| {
        if let Ok(mut guard) = meta_ref.try_borrow_mut() {
            guard.meta_node = Some(id);
        }
    });

    let content = node()
        .style(content_style(1.0, 0.0, IslandState::Idle))
        .on_mount(move |id| {
            if let Ok(mut guard) = content_ref.try_borrow_mut() {
                guard.content_node = Some(id);
            }
        })
        .child(graphic)
        .child(title_view)
        .child(meta_view);

    node()
        .style(capsule_style(palette, w, h, r))
        .on_mount(move |id| {
            if let Ok(mut guard) = cap_ref.try_borrow_mut() {
                guard.capsule_node = Some(id);
            }
        })
        .child(content)
        .child(stroke)
}

fn build_trigger_buttons(palette: LuminousPalette, inner: Rc<RefCell<IslandInner>>) -> View {
    let lang = inner.borrow().lang;
    let entries = [
        (
            IslandState::Idle,
            lang.text("Idle · 0.0 FPS", "空闲 · 0.0 FPS"),
        ),
        (
            IslandState::Compiling,
            lang.text("Compiling WGSL", "正在编译 WGSL"),
        ),
        (
            IslandState::Profiler,
            lang.text("Frame Profiler", "帧性能分析"),
        ),
        (IslandState::Verified, lang.text("Verified ✓", "已验证 ✓")),
    ];
    let buttons: Vec<View> = entries
        .into_iter()
        .map(|(target, label)| {
            let handle = DynamicIslandHandle {
                inner: Rc::clone(&inner),
            };
            LuminousButton::new(palette, label)
                .variant(ButtonVariant::Secondary)
                .on_activate(move |tree, at| handle.set_state(tree, target, at))
                .view()
        })
        .collect();

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                column_gap: Length::Points(8.0),
                flex_wrap: oxiview_style::FlexWrap::Wrap,
                row_gap: Length::Points(8.),
                align_items: Alignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .children(buttons)
}

struct IslandFrame {
    lang: LuminousLanguage,
    palette: LuminousPalette,
    state: IslandState,
    w: f64,
    h: f64,
    r: f64,
    fade: f64,
    light: CometFrame,
    options: CometTrailOptions,
    reduced: bool,
    capsule_node: Option<NodeId>,
    stroke_node: Option<NodeId>,
    content_node: Option<NodeId>,
    graphic_node: Option<NodeId>,
    title_node: Option<NodeId>,
    meta_node: Option<NodeId>,
}

fn step_island_driver(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<IslandInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (frame, morph_active) = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        let sw = guard.width_motion.as_ref().map(|m| m.sample(at));
        let sh = guard.height_motion.as_ref().map(|m| m.sample(at));
        let sr = guard.radius_motion.as_ref().map(|m| m.sample(at));
        let sf = guard.fade_motion.as_ref().map(|m| m.sample(at));

        let (tw, th, tr) = guard.state.geometry();
        guard.current_w = sw.map_or(tw, |s| s.value.max(40.0));
        guard.current_h = sh.map_or(th, |s| s.value.max(24.0));
        guard.current_r = sr.map_or(tr, |s| s.value.max(4.0));

        let fade = sf.map_or(1.0, |s| s.value.clamp(0.0, 1.0));
        let morph_active = !reduced
            && (sw.is_some_and(|s| s.active)
                || sh.is_some_and(|s| s.active)
                || sr.is_some_and(|s| s.active)
                || sf.is_some_and(|s| s.active));
        guard.morph_settled = !morph_active;

        let options = comet_options(guard.palette, guard.state, guard.current_r);
        let running = !reduced && guard.state != IslandState::Idle;
        let light = guard.clock.sample(at, &options, running);
        let frame = IslandFrame {
            lang: guard.lang,
            palette: guard.palette,
            state: guard.state,
            w: guard.current_w,
            h: guard.current_h,
            r: guard.current_r,
            fade,
            light,
            options,
            reduced,
            capsule_node: guard.capsule_node,
            stroke_node: guard.stroke_node,
            content_node: guard.content_node,
            graphic_node: guard.graphic_node,
            title_node: guard.title_node,
            meta_node: guard.meta_node,
        };
        (frame, morph_active)
    };

    let comet_active = frame.light.active;
    paint_island_frame(tree, frame)?;
    Ok(if morph_active || comet_active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn paint_island_frame(tree: &mut UiTree, frame: IslandFrame) -> Result<(), UiError> {
    apply_state_copy(
        tree,
        frame.state,
        frame.lang,
        frame.title_node,
        frame.meta_node,
    )?;
    if let Some(id) = frame.capsule_node
        && tree.contains(id)
    {
        tree.set_style(id, capsule_style(frame.palette, frame.w, frame.h, frame.r))?;
    }
    if let Some(id) = frame.content_node
        && tree.contains(id)
    {
        let blur = if frame.reduced {
            0.0
        } else {
            CROSSFADE_BLUR * (1.0 - frame.fade)
        };
        tree.set_style(id, content_style(frame.fade, blur, frame.state))?;
    }
    if let Some(id) = frame.stroke_node
        && tree.contains(id)
    {
        let rect = Rect::from_origin_size(Point::new(0.0, 0.0), Size::new(frame.w, frame.h));
        if frame.state == IslandState::Idle {
            tree.set_content(id, Vec::new())?;
        } else if let Ok(prims) =
            CometBorderTrail::primitives(rect, frame.light, &frame.options, &frame.palette)
        {
            tree.set_content(id, prims)?;
        }
    }
    if let Some(id) = frame.graphic_node
        && tree.contains(id)
    {
        let (gw, gh) = if frame.state == IslandState::Profiler {
            (108.0, 28.0)
        } else {
            (18.0, 18.0)
        };
        tree.set_style(id, graphic_box_style(gw, gh))?;
        tree.set_content(
            id,
            state_graphic(frame.palette, frame.state, frame.light.phase),
        )?;
    }
    Ok(())
}

fn apply_state_copy(
    tree: &mut UiTree,
    state: IslandState,
    lang: LuminousLanguage,
    title_node: Option<NodeId>,
    meta_node: Option<NodeId>,
) -> Result<(), UiError> {
    let (title, meta) = state_copy(state, lang);
    if let Some(id) = title_node
        && tree.contains(id)
    {
        tree.set_text(id, title)?;
    }
    if let Some(id) = meta_node
        && tree.contains(id)
    {
        tree.set_text(id, meta)?;
    }
    Ok(())
}
