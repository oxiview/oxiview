//! Live 140-sample spring displacement & velocity [`SpringOscilloscope`] coupled to
//! [`DualSpeedSegmented`] and [`SquishSwitch`] controls.

mod render;

use crate::controls::{DualSpeedSegmented, LuminousSegmentOption, SquishSwitch};
use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::Size;
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::motion::{Motion, MotionSpec};
use render::{
    CANVAS_HEIGHT, build_trace_primitives, canvas_style, controls_row_style, header_row_style,
    root_style, switch_group_style,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

/// Number of displacement samples retained in the scrolling oscilloscope trace.
pub const TRACE_CAPACITY: usize = 140;

const SEGMENT_POSITIONS: [f64; 3] = [0.0, 120.0, 240.0];

/// Mode banner text when driven by a pointer spring glide.
pub const POINTER_SPRING_HEADER: &str = "LIVE SPRING TRACE · stiffness 320 / damping 22";

/// Mode banner text when driven by `0 ms` keyboard arrow snap.
pub const KEYBOARD_LOCK_HEADER: &str = "KEYBOARD ARROW LOCK · 0ms";

/// Active motion mode displayed by [`SpringOscilloscope`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OscilloscopeMode {
    /// Analytical damped spring glide initiated by pointer input.
    #[default]
    PointerSpring,
    /// Immediate `0 ms` snap initiated by keyboard arrow navigation.
    KeyboardArrowLock,
}

impl OscilloscopeMode {
    /// Returns the display header text for this mode.
    #[must_use]
    pub const fn header(self) -> &'static str {
        match self {
            Self::PointerSpring => POINTER_SPRING_HEADER,
            Self::KeyboardArrowLock => KEYBOARD_LOCK_HEADER,
        }
    }
}

struct OscilloscopeState {
    language: crate::LuminousLanguage,
    palette: LuminousPalette,
    selected: Signal<usize>,
    squish_vsync: Signal<bool>,
    optical_rim: Signal<bool>,
    instant_flag: Rc<Cell<bool>>,
    mode: OscilloscopeMode,
    motion: Option<Motion>,
    target_px: f64,
    current_px: f64,
    velocity_px_s: f64,
    samples: VecDeque<f64>,
    last_tick: Duration,
    initialized: bool,
    pending_selection: Option<usize>,
    settled: bool,
    root_node: Option<NodeId>,
    canvas_node: Option<NodeId>,
    segmented_node: Option<NodeId>,
    header_node: Option<NodeId>,
    velocity_node: Option<NodeId>,
}

impl OscilloscopeState {
    fn new(
        palette: LuminousPalette,
        selected: Signal<usize>,
        squish_vsync: Signal<bool>,
        optical_rim: Signal<bool>,
        instant_flag: Rc<Cell<bool>>,
    ) -> Self {
        let initial_idx = selected.get().unwrap_or(0).min(SEGMENT_POSITIONS.len() - 1);
        let initial_px = SEGMENT_POSITIONS[initial_idx];
        let mut samples = VecDeque::with_capacity(TRACE_CAPACITY);
        // Seed the plot with the same step response used by pointer input.
        let mut preview = Motion::new(0.0).ok();
        if let Some(motion) = &mut preview {
            let _ = motion.retarget(
                initial_px,
                MotionSpec::Spring(LuminousSprings::SEGMENTED_PILL),
                Duration::ZERO,
            );
        }
        for index in 0..TRACE_CAPACITY {
            let at = Duration::from_secs_f64(index.saturating_sub(14) as f64 / 240.0);
            samples.push_back(preview.as_ref().map_or(initial_px, |m| m.sample(at).value));
        }
        Self {
            language: crate::LuminousLanguage::default(),
            palette,
            selected,
            squish_vsync,
            optical_rim,
            instant_flag,
            mode: OscilloscopeMode::PointerSpring,
            motion: Motion::new(initial_px).ok(),
            target_px: initial_px,
            current_px: initial_px,
            velocity_px_s: 0.0,
            samples,
            last_tick: Duration::ZERO,
            initialized: false,
            pending_selection: None,
            settled: true,
            root_node: None,
            canvas_node: None,
            segmented_node: None,
            header_node: None,
            velocity_node: None,
        }
    }

    fn header(&self) -> &'static str {
        let zh = match self.mode {
            OscilloscopeMode::PointerSpring => "弹簧轨迹 · 刚度 320 / 阻尼 22",
            OscilloscopeMode::KeyboardArrowLock => "方向键瞬切 · 0ms",
        };
        self.language.text(self.mode.header(), zh)
    }

    fn push_sample(&mut self, value: f64) {
        if self.samples.len() >= TRACE_CAPACITY {
            let _ = self.samples.pop_front();
        }
        self.samples.push_back(value);
    }

    fn retarget_for_index(
        &mut self,
        index: usize,
        instant: bool,
        at: Duration,
        reduced: bool,
    ) -> bool {
        let clamped = index.min(SEGMENT_POSITIONS.len() - 1);
        let target = SEGMENT_POSITIONS[clamped];
        let now = at.max(self.last_tick);
        self.last_tick = now;
        self.target_px = target;
        self.pending_selection = None;

        if !self.initialized {
            self.initialized = true;
            self.current_px = target;
            self.velocity_px_s = 0.0;
            self.motion = Motion::new(target).ok();
            self.settled = true;
            return false;
        }
        if instant || reduced {
            self.mode = OscilloscopeMode::KeyboardArrowLock;
            self.motion = Motion::new(target).ok();
            self.current_px = target;
            self.velocity_px_s = 0.0;
            self.push_sample(target);
            self.settled = true;
            return false;
        }
        self.mode = OscilloscopeMode::PointerSpring;
        let mut spring = LuminousSprings::SEGMENTED_PILL;
        spring.damping = if self.squish_vsync.get().unwrap_or(true) {
            22.
        } else {
            9.
        };
        if let Some(m) = &mut self.motion {
            let _ = m.retarget(target, MotionSpec::Spring(spring), now);
        }
        self.settled = false;
        true
    }
}

/// Handle controlling and inspecting a mounted [`SpringOscilloscope`].
#[derive(Clone)]
#[must_use]
pub struct OscilloscopeHandle {
    state: Rc<RefCell<OscilloscopeState>>,
}

impl OscilloscopeHandle {
    /// Returns the reactive segment selection signal (`0 = Precision`, `1 = Optical`, `2 = Technical`).
    #[must_use]
    pub fn selected(&self) -> Signal<usize> {
        self.state.borrow().selected
    }

    /// Returns the `Squish VSync` switch signal.
    #[must_use]
    pub fn squish_vsync(&self) -> Signal<bool> {
        self.state.borrow().squish_vsync
    }

    /// Returns the `Optical Rim` switch signal.
    #[must_use]
    pub fn optical_rim(&self) -> Signal<bool> {
        self.state.borrow().optical_rim
    }

    /// Returns the active oscilloscope mode.
    #[must_use]
    pub fn mode(&self) -> OscilloscopeMode {
        self.state.borrow().mode
    }

    /// Returns the active mode header text.
    #[must_use]
    pub fn mode_header(&self) -> &'static str {
        self.state.borrow().header()
    }

    /// Returns the most recent instantaneous velocity in logical `px/s`.
    #[must_use]
    pub fn velocity_px_per_sec(&self) -> f64 {
        self.state.borrow().velocity_px_s
    }

    /// Returns a snapshot of the 140-sample displacement trace.
    #[must_use]
    pub fn samples(&self) -> Vec<f64> {
        self.state.borrow().samples.iter().copied().collect()
    }

    /// Returns whether the spring oscilloscope is currently settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.state.borrow().settled
    }

    /// Returns the mounted `DualSpeedSegmented` track node identity.
    #[must_use]
    pub fn segmented_node(&self) -> Option<NodeId> {
        self.state.borrow().segmented_node
    }

    /// Returns the mounted oscilloscope trace canvas node identity.
    #[must_use]
    pub fn canvas_node(&self) -> Option<NodeId> {
        self.state.borrow().canvas_node
    }

    /// Programmatically triggers a pointer-initiated spring selection at `at`.
    ///
    /// # Errors
    /// Returns a tree error if the oscilloscope cannot be updated.
    pub fn select_pointer(
        &self,
        tree: &mut UiTree,
        index: usize,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let (root_id, wake) = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.instant_flag.set(false);
            let _ = guard.selected.set_if_changed(index.min(2));
            let wake = guard.retarget_for_index(index, false, at, reduced);
            (guard.root_node, wake)
        };
        paint_oscilloscope(tree, &self.state)?;
        if wake
            && let Some(root) = root_id
            && tree.contains(root)
        {
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Programmatically triggers a `0 ms` keyboard-lock selection.
    ///
    /// # Errors
    /// Returns a tree error if the oscilloscope cannot be updated.
    pub fn select_keyboard(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let at = guard.last_tick;
            guard.instant_flag.set(true);
            let _ = guard.selected.set_if_changed(index.min(2));
            let _ = guard.retarget_for_index(index, true, at, reduced);
        }
        paint_oscilloscope(tree, &self.state)
    }
}

/// Live 140-sample scrolling spring displacement and velocity oscilloscope coupled to
/// a [`DualSpeedSegmented`] (`Precision`, `Optical`, `Technical`) and two [`SquishSwitch`]
/// toggles (`Squish VSync`, `Optical Rim`).
#[must_use]
pub struct SpringOscilloscope {
    segmented: DualSpeedSegmented,
    state: Rc<RefCell<OscilloscopeState>>,
}

impl SpringOscilloscope {
    /// Creates a new spring oscilloscope with fresh internal reactive signals.
    ///
    /// # Errors
    /// Returns [`Error::TooFewOptions`] if internal option construction fails.
    pub fn new(palette: LuminousPalette) -> Result<Self, Error> {
        let selected = signal(0usize).map_err(|_| Error::InvalidGeometry)?;
        let squish_vsync = signal(true).map_err(|_| Error::InvalidGeometry)?;
        let optical_rim = signal(true).map_err(|_| Error::InvalidGeometry)?;
        Self::with_signals(palette, selected, squish_vsync, optical_rim)
    }

    /// Creates a spring oscilloscope bound to caller-supplied reactive signals.
    ///
    /// # Errors
    /// Returns [`Error::TooFewOptions`] if segmented options are invalid.
    pub fn with_signals(
        palette: LuminousPalette,
        selected: Signal<usize>,
        squish_vsync: Signal<bool>,
        optical_rim: Signal<bool>,
    ) -> Result<Self, Error> {
        let segmented = DualSpeedSegmented::new(
            palette,
            "Oscilloscope Profile",
            selected,
            vec![
                LuminousSegmentOption::new("precision", "Precision"),
                LuminousSegmentOption::new("optical", "Optical"),
                LuminousSegmentOption::new("technical", "Technical"),
            ],
        )?;
        let instant_flag = segmented.last_transition_instant_flag();
        let state = Rc::new(RefCell::new(OscilloscopeState::new(
            palette,
            selected,
            squish_vsync,
            optical_rim,
            instant_flag,
        )));
        Ok(Self { segmented, state })
    }

    /// Selects the language of the trace and controls.
    pub fn language(mut self, lang: crate::LuminousLanguage) -> Self {
        self.state.borrow_mut().language = lang;
        self.segmented.relabel(
            lang.text("Oscilloscope Profile", "示波器模式"),
            &[
                lang.text("Precision", "精准"),
                lang.text("Optical", "光学"),
                lang.text("Technical", "技术"),
            ],
        );
        self
    }

    /// Returns a cloneable handle for driving or inspecting the oscilloscope.
    pub fn handle(&self) -> OscilloscopeHandle {
        OscilloscopeHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.state.borrow().palette;
        let lang = self.state.borrow().language;
        let selected = self.state.borrow().selected;
        let squish_vsync = self.state.borrow().squish_vsync;
        let optical_rim = self.state.borrow().optical_rim;

        let mount_root = Rc::clone(&self.state);
        let mount_canvas = Rc::clone(&self.state);
        let mount_seg = Rc::clone(&self.state);
        let mount_header = Rc::clone(&self.state);
        let mount_vel = Rc::clone(&self.state);
        let bind_state = Rc::clone(&self.state);
        let driver_state = Rc::clone(&self.state);

        let header_row = node()
            .style(header_row_style())
            .child(
                text(
                    self.state.borrow().header(),
                    luminous_text_style(LuminousTypeRole::Keycap, palette.text_muted),
                )
                .on_mount(move |id| {
                    if let Ok(mut guard) = mount_header.try_borrow_mut() {
                        guard.header_node = Some(id);
                    }
                }),
            )
            .child(
                text(
                    "v = 0.0 px/s",
                    luminous_text_style(LuminousTypeRole::Keycap, palette.cyan),
                )
                .on_mount(move |id| {
                    if let Ok(mut guard) = mount_vel.try_borrow_mut() {
                        guard.velocity_node = Some(id);
                    }
                }),
            );

        let layout_state = Rc::clone(&self.state);
        let canvas_view = node()
            .style(canvas_style())
            .on_layout_change(move |tree, _, _| paint_oscilloscope(tree, &layout_state))
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Spring displacement oscilloscope", "弹簧位移示波器"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_canvas.try_borrow_mut() {
                    guard.canvas_node = Some(id);
                }
            });

        let segmented_view = self.segmented.equal_widths().view().on_mount(move |id| {
            if let Ok(mut guard) = mount_seg.try_borrow_mut() {
                guard.segmented_node = Some(id);
            }
        });

        let switches_row = trace_controls(palette, squish_vsync, optical_rim, lang);

        node()
            .style(root_style())
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_root.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_binding(move |root_id, sender| {
                effect(move || {
                    let idx = selected.get()?;
                    let _ = optical_rim.get()?;
                    let st = Rc::clone(&bind_state);
                    sender
                        .update(root_id, move |tree| {
                            let wake = bind_selection(&st, idx, tree.reduced_motion())?;
                            paint_oscilloscope(tree, &st)?;
                            if wake {
                                tree.wake_animation_driver(root_id)?;
                            }
                            Ok(())
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_animation_frame(move |tree, _root_id, at| {
                step_oscilloscope_driver(tree, at, &driver_state)
            })
            .child(segmented_view)
            .child(
                node()
                    .style(render::well_style(palette))
                    .child(header_row)
                    .child(canvas_view),
            )
            .child(switches_row)
    }
}

fn trace_controls(
    palette: LuminousPalette,
    squish_vsync: Signal<bool>,
    optical_rim: Signal<bool>,
    lang: crate::LuminousLanguage,
) -> View {
    node()
        .style(controls_row_style(palette))
        .child(labeled_switch(
            palette,
            lang.text("Squish VSync", "弹性同步"),
            squish_vsync,
        ))
        .child(labeled_switch(
            palette,
            lang.text("Optical Rim", "光学边缘"),
            optical_rim,
        ))
        .child(node().style(oxiview_style::Style {
            layout: oxiview_style::LayoutStyle {
                flex_grow: 1.,
                ..Default::default()
            },
            ..Default::default()
        }))
        .child(text(
            "120 Hz",
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.emerald),
        ))
}

fn bind_selection(
    state: &RefCell<OscilloscopeState>,
    idx: usize,
    reduced: bool,
) -> Result<bool, UiError> {
    let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    let instant = guard.instant_flag.get();
    if !guard.initialized || instant || reduced {
        let at = guard.last_tick;
        return Ok(guard.retarget_for_index(idx, instant, at, reduced));
    }
    // Start at the next presentation, even after a long idle gap.
    guard.pending_selection = (guard.target_px != SEGMENT_POSITIONS[idx.min(2)]).then_some(idx);
    Ok(guard.pending_selection.is_some())
}

fn labeled_switch(palette: LuminousPalette, label: &str, checked: Signal<bool>) -> View {
    node()
        .style(switch_group_style())
        .child(text(
            label,
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_primary),
        ))
        .child(SquishSwitch::new(palette, label, checked).view())
}

fn step_oscilloscope_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<OscilloscopeState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let active = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        if let Some(idx) = guard.pending_selection.take() {
            guard.retarget_for_index(idx, false, at, reduced);
        }
        if reduced {
            let target = guard.target_px;
            guard.current_px = target;
            guard.velocity_px_s = 0.0;
            guard.push_sample(target);
            guard.settled = true;
            false
        } else if let Some(sample) = guard.motion.as_ref().map(|m| m.sample(at)) {
            guard.current_px = sample.value;
            guard.velocity_px_s = if sample.active { sample.velocity } else { 0.0 };
            guard.push_sample(sample.value);
            guard.settled = !sample.active;
            sample.active
        } else {
            guard.settled = true;
            false
        }
    };
    paint_oscilloscope(tree, state)?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn paint_oscilloscope(
    tree: &mut UiTree,
    state: &Rc<RefCell<OscilloscopeState>>,
) -> Result<(), UiError> {
    let (canvas_id, header_id, vel_id, header_text, vel_text, prims) = {
        let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        let size = guard
            .canvas_node
            .and_then(|id| tree.bounds(id).ok())
            .map_or(Size::new(480.0, CANVAS_HEIGHT), |r| r.size());
        let prims = build_trace_primitives(
            size,
            &guard.samples,
            guard.target_px,
            guard.palette,
            guard.optical_rim.get().unwrap_or(true),
        );
        let vel_text = format!("v = {:.1} px/s", guard.velocity_px_s);
        (
            guard.canvas_node,
            guard.header_node,
            guard.velocity_node,
            guard.header(),
            vel_text,
            prims,
        )
    };

    if let Some(id) = canvas_id
        && tree.contains(id)
    {
        tree.set_content(id, prims)?;
    }
    if let Some(id) = header_id
        && tree.contains(id)
    {
        tree.set_text(id, header_text)?;
    }
    if let Some(id) = vel_id
        && tree.contains(id)
    {
        tree.set_text(id, vel_text)?;
    }
    Ok(())
}
