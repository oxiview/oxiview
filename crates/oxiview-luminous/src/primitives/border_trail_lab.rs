//! Interactive constant-arc-length [`CometBorderTrail`](crate::CometBorderTrail) workbench
//! comparing a `12:1` command capsule and a `3:2` obsidian card across all four comet modes.

mod styles;

use crate::comet::{
    CometMode, CometTrailOptions, HALATION_DIAMETER, REDUCED_MOTION_PHASE, halation_style,
};
use crate::controls::{ButtonVariant, LuminousButton};
use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::{cell::RefCell, rc::Rc, time::Duration};
use styles::{
    build_mode_segmented, build_sliders_row, lab_root_style, overlay_fill_style, paint_specimen,
};

const CAPSULE_RADIUS: f64 = 10.0;
const CARD_RADIUS: f64 = 14.0;
const DEFAULT_TAIL_FRACTION: f64 = 0.175;
const DEFAULT_PERIOD_SECS: f64 = 3.6;
const ONE_SHOT_PERIOD_MS: u64 = 760;

const MODES: [CometMode; 4] = [
    CometMode::SingleComet,
    CometMode::DualFiber,
    CometMode::OneShot,
    CometMode::LegacyPolarCompare,
];

struct SpecimenNodes {
    root: Option<NodeId>,
    stroke: Option<NodeId>,
    halation: Option<NodeId>,
    radius: f64,
}

struct LabState {
    palette: LuminousPalette,
    mode_signal: Signal<usize>,
    live: Option<Signal<bool>>,
    tail_signal: Signal<f64>,
    period_signal: Signal<f64>,
    root_node: Option<NodeId>,
    capsule: SpecimenNodes,
    card: SpecimenNodes,
    origin: Option<Duration>,
    last_tick: Duration,
    one_shot_finished: bool,
    settled: bool,
}

impl LabState {
    fn mode(&self) -> CometMode {
        let idx = self.mode_signal.get().unwrap_or(0);
        MODES.get(idx).copied().unwrap_or(CometMode::SingleComet)
    }

    fn tail_fraction(&self) -> f64 {
        self.tail_signal
            .get()
            .unwrap_or(DEFAULT_TAIL_FRACTION)
            .clamp(0.07, 0.28)
    }

    fn period_secs(&self) -> f64 {
        self.period_signal
            .get()
            .unwrap_or(DEFAULT_PERIOD_SECS)
            .clamp(1.6, 6.5)
    }

    fn comet_options(&self, radius: f64) -> CometTrailOptions {
        let mode = self.mode();
        let period_ms = if mode == CometMode::OneShot {
            ONE_SHOT_PERIOD_MS
        } else {
            (self.period_secs() * 1000.0).round() as u64
        };
        let tail = self.tail_fraction();
        CometTrailOptions::default()
            .mode(mode)
            .tail_fraction(tail)
            .period_ms(period_ms)
            .radius(radius)
    }
}

/// Handle controlling a mounted [`BorderTrailLab`].
#[derive(Clone)]
#[must_use]
pub struct BorderTrailLabHandle {
    state: Rc<RefCell<LabState>>,
}

impl BorderTrailLabHandle {
    /// Switches the active [`CometMode`] and wakes the animation driver.
    ///
    /// # Errors
    /// Returns a tree error if updating the mode signal or waking the driver fails.
    pub fn set_mode(&self, tree: &mut UiTree, mode: CometMode) -> Result<(), UiError> {
        let idx = mode_to_index(mode);
        let root = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let _ = guard.mode_signal.set(idx);
            guard.origin = Some(guard.last_tick);
            guard.one_shot_finished = false;
            guard.settled = false;
            guard.root_node
        };
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Triggers a single-orbit [`CometMode::OneShot`] pulse starting at `at`.
    ///
    /// # Errors
    /// Returns a tree error if waking the animation driver fails.
    pub fn trigger_one_shot(&self, tree: &mut UiTree, at: Duration) -> Result<(), UiError> {
        let root = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let _ = guard.mode_signal.set(mode_to_index(CometMode::OneShot));
            guard.origin = Some(at);
            guard.last_tick = at;
            guard.one_shot_finished = false;
            guard.settled = false;
            guard.root_node
        };
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns the active [`CometMode`].
    #[must_use]
    pub fn mode(&self) -> CometMode {
        self.state.borrow().mode()
    }

    /// Returns the configured tail fraction (`0.07..=0.28`).
    #[must_use]
    pub fn tail_fraction(&self) -> f64 {
        self.state.borrow().tail_fraction()
    }

    /// Returns the configured cycle period in seconds (`1.6..=6.5`).
    #[must_use]
    pub fn period_secs(&self) -> f64 {
        self.state.borrow().period_secs()
    }

    /// Returns whether the lab's animation driver is currently settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.state.borrow().settled
    }

    /// Returns the mounted `12:1` command capsule node identity, if mounted.
    #[must_use]
    pub fn capsule_node(&self) -> Option<NodeId> {
        self.state.borrow().capsule.root
    }

    /// Returns the mounted `3:2` obsidian card node identity, if mounted.
    #[must_use]
    pub fn card_node(&self) -> Option<NodeId> {
        self.state.borrow().card.root
    }
}

/// Interactive workbench pairing a `12:1` command capsule and a `3:2` obsidian card
/// driven by [`CometBorderTrail`](crate::CometBorderTrail) across 4 selectable modes,
/// tail-fraction and cycle-period sliders, and a one-shot pulse trigger.
#[must_use]
pub struct BorderTrailLab {
    state: Rc<RefCell<LabState>>,
}

impl BorderTrailLab {
    /// Creates a new [`BorderTrailLab`] in `SingleComet` mode.
    ///
    /// # Errors
    /// Returns [`Error::Reactive`] if reactive signals cannot be initialized.
    pub fn new(palette: LuminousPalette) -> Result<Self, Error> {
        let mode_signal = signal(0usize)?;
        let tail_signal = signal(DEFAULT_TAIL_FRACTION)?;
        let period_signal = signal(DEFAULT_PERIOD_SECS)?;
        let state = LabState {
            palette,
            mode_signal,
            live: None,
            tail_signal,
            period_signal,
            root_node: None,
            capsule: SpecimenNodes {
                root: None,
                stroke: None,
                halation: None,
                radius: CAPSULE_RADIUS,
            },
            card: SpecimenNodes {
                root: None,
                stroke: None,
                halation: None,
                radius: CARD_RADIUS,
            },
            origin: None,
            last_tick: Duration::ZERO,
            one_shot_finished: false,
            settled: false,
        };
        Ok(Self {
            state: Rc::new(RefCell::new(state)),
        })
    }

    /// Binds continuous orbits to the host's live playback switch. Explicit one-shot
    /// pulses still run to completion while paused.
    pub fn live_stream(self, live: Signal<bool>) -> Self {
        self.state.borrow_mut().live = Some(live);
        self
    }

    /// Returns a cloneable handle for controlling and inspecting the lab.
    pub fn handle(&self) -> BorderTrailLabHandle {
        BorderTrailLabHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let (palette, mode_signal, tail_signal, period_signal, live_stream) = {
            let guard = self.state.borrow();
            (
                guard.palette,
                guard.mode_signal,
                guard.tail_signal,
                guard.period_signal,
                guard.live,
            )
        };

        let segmented_view = build_mode_segmented(palette, mode_signal);
        let controls_row = build_controls_row(palette, segmented_view, Rc::clone(&self.state));
        let specimens = build_specimens_row(palette, Rc::clone(&self.state));

        let mount_state = Rc::clone(&self.state);
        let driver_state = Rc::clone(&self.state);
        let eff_state = Rc::clone(&self.state);

        node()
            .style(lab_root_style(palette))
            .semantics(NodeSemantics::new(SemanticRole::Region, "Border Trail Lab"))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_state.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_binding(move |root_id, sender| {
                let state = Rc::clone(&eff_state);
                effect(move || {
                    let _ = mode_signal.get()?;
                    if let Some(live) = live_stream {
                        let _ = live.get()?;
                    }
                    let _ = tail_signal.get()?;
                    let _ = period_signal.get()?;
                    if let Ok(mut guard) = state.try_borrow_mut() {
                        guard.origin = Some(guard.last_tick);
                        guard.one_shot_finished = false;
                        guard.settled = false;
                    }
                    sender
                        .wake_animation_driver(root_id)
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .child(controls_row)
            .child(specimens)
            .on_animation_frame(move |tree, _id, at| step_lab_driver(tree, at, &driver_state))
    }
}

fn build_specimens_row(palette: LuminousPalette, state: Rc<RefCell<LabState>>) -> View {
    let capsule = build_specimen_view(
        palette,
        Rc::clone(&state),
        true,
        SpecimenSpec {
            height: 40.0,
            radius: CAPSULE_RADIUS,
            title: "◎  Toggle Optical Loupe · 12:1 扁长胶囊等弧长测试",
            subtitle: "",
        },
    );
    let card = build_specimen_view(
        palette,
        state,
        false,
        SpecimenSpec {
            height: 112.,
            radius: CARD_RADIUS,
            title: "Corner Catchlight",
            subtitle: "观察白炽针尖绕过圆角时的自然聚能反光，再切到「旧 Conic 对比」看长边雨刷加速畸变。",
        },
    );

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                row_gap: Length::Points(14.0),
                align_items: Alignment::Stretch,
                padding: Edges::all(Length::Points(14.)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .style_patch(oxiview_style::StylePatch {
            background: Some(palette.well),
            border_radii: Some(CornerRadii::uniform(12.)),
            ..Default::default()
        })
        .child(capsule)
        .child(card)
}

struct SpecimenSpec<'a> {
    height: f64,
    radius: f64,
    title: &'a str,
    subtitle: &'a str,
}

fn build_specimen_view(
    palette: LuminousPalette,
    state: Rc<RefCell<LabState>>,
    is_capsule: bool,
    spec: SpecimenSpec<'_>,
) -> View {
    let root_state = Rc::clone(&state);
    let stroke_state = Rc::clone(&state);
    let hal_state = Rc::clone(&state);

    let halation = node()
        .style(halation_style(
            palette,
            Point::new(-HALATION_DIAMETER, -HALATION_DIAMETER),
        ))
        .on_mount(move |id| {
            if let Ok(mut guard) = hal_state.try_borrow_mut() {
                if is_capsule {
                    guard.capsule.halation = Some(id);
                } else {
                    guard.card.halation = Some(id);
                }
            }
        });

    let stroke = node().style(overlay_fill_style()).on_mount(move |id| {
        if let Ok(mut guard) = stroke_state.try_borrow_mut() {
            if is_capsule {
                guard.capsule.stroke = Some(id);
            } else {
                guard.card.stroke = Some(id);
            }
        }
    });

    let label_layout = if is_capsule {
        LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::SpaceBetween,
            flex_grow: 1.0,
            column_gap: Length::Points(12.0),
            ..LayoutStyle::default()
        }
    } else {
        LayoutStyle {
            flex_direction: FlexDirection::Column,
            justify_content: ContentAlignment::SpaceBetween,
            flex_grow: 1.0,
            row_gap: Length::Points(6.0),
            ..LayoutStyle::default()
        }
    };

    let content = build_labels(palette, &state, &spec, is_capsule, label_layout);
    node()
        .style(Style {
            background: palette.obsidian_core,
            border_radii: CornerRadii::uniform(spec.radius),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.0),
                height: Length::Points(spec.height),
                padding: Edges {
                    top: Length::Points(if is_capsule { 8.0 } else { 16.0 }),
                    right: Length::Points(16.0),
                    bottom: Length::Points(if is_capsule { 8.0 } else { 16.0 }),
                    left: Length::Points(16.0),
                },
                flex_direction: FlexDirection::Row,
                align_items: if is_capsule {
                    Alignment::Center
                } else {
                    Alignment::Stretch
                },
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .on_mount(move |id| {
            if let Ok(mut guard) = root_state.try_borrow_mut() {
                if is_capsule {
                    guard.capsule.root = Some(id);
                } else {
                    guard.card.root = Some(id);
                }
            }
        })
        .child(halation)
        .child(content)
        .child(stroke)
}

fn build_labels(
    p: LuminousPalette,
    state: &RefCell<LabState>,
    spec: &SpecimenSpec<'_>,
    capsule: bool,
    layout: LayoutStyle,
) -> View {
    let labels = node().style(Style {
        layout,
        z_index: Some(2),
        ..Default::default()
    });
    if capsule {
        return labels
            .child(text(
                spec.title,
                luminous_text_style(LuminousTypeRole::Body, p.text_primary),
            ))
            .child(crate::LuminousKeycap::new(p, "⇧⌘L").view());
    }
    let guard = state.borrow();
    let mode = guard.mode_signal;
    let modes = [
        "MODE: CONSTANT ARC-LENGTH COMET (ds/dt = const)",
        "MODE: ANTIPODAL DUAL FIBER",
        "MODE: ONE-SHOT PULSE",
        "MODE: LEGACY POLAR CONIC",
    ];
    let status = node()
        .style(Style {
            layout: LayoutStyle {
                justify_content: ContentAlignment::SpaceBetween,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            text("", luminous_text_style(LuminousTypeRole::MonoMeta, p.cyan))
                .bind_text(move || Ok(modes[mode.get()?.min(3)].to_owned())),
        )
        .child(text(
            spec.title,
            luminous_text_style(LuminousTypeRole::Keycap, p.text_muted),
        ));
    labels
        .child(status)
        .child(text(
            spec.subtitle,
            luminous_text_style(LuminousTypeRole::ControlLabel, p.text_secondary),
        ))
        .child(build_sliders_row(p, guard.tail_signal, guard.period_signal))
}

fn build_controls_row(
    palette: LuminousPalette,
    segmented: View,
    state: Rc<RefCell<LabState>>,
) -> View {
    let handle = BorderTrailLabHandle { state };
    let pulse_button = LuminousButton::new(palette, "⚡ 触发单圈脉冲")
        .variant(ButtonVariant::Secondary)
        .on_activate(move |tree, at| handle.trigger_one_shot(tree, at))
        .view();
    node()
        .style(Style {
            layout: LayoutStyle {
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                flex_wrap: oxiview_style::FlexWrap::Wrap,
                column_gap: Length::Points(8.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(segmented)
        .child(pulse_button)
}

fn step_lab_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<LabState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (palette, capsule_opts, card_opts, phase, status, capsule_nodes, card_nodes) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        let mode = guard.mode();
        let capsule_opts = guard.comet_options(guard.capsule.radius);
        let card_opts = guard.comet_options(guard.card.radius);
        let period_secs = (capsule_opts.period_ms.max(1) as f64) / 1000.0;

        let paused = guard.live.is_some_and(|live| !live.get().unwrap_or(false));
        let (phase, status) = if reduced || (paused && mode != CometMode::OneShot) {
            guard.settled = true;
            (REDUCED_MOTION_PHASE, AnimationStatus::Settled)
        } else {
            let origin = *guard.origin.get_or_insert(at);
            let elapsed = at.saturating_sub(origin).as_secs_f64();
            let raw = elapsed / period_secs;
            if mode == CometMode::OneShot && raw >= 1.0 {
                guard.one_shot_finished = true;
                guard.settled = true;
                (0.0, AnimationStatus::Settled)
            } else {
                guard.settled = false;
                (raw.rem_euclid(1.0), AnimationStatus::Active)
            }
        };
        (
            guard.palette,
            capsule_opts,
            card_opts,
            phase,
            status,
            (
                guard.capsule.root,
                guard.capsule.stroke,
                guard.capsule.halation,
                guard.capsule.radius,
            ),
            (
                guard.card.root,
                guard.card.stroke,
                guard.card.halation,
                guard.card.radius,
            ),
        )
    };

    paint_specimen(tree, palette, phase, &capsule_opts, capsule_nodes)?;
    paint_specimen(tree, palette, phase, &card_opts, card_nodes)?;
    Ok(status)
}

const fn mode_to_index(mode: CometMode) -> usize {
    match mode {
        CometMode::SingleComet => 0,
        CometMode::DualFiber => 1,
        CometMode::OneShot => 2,
        CometMode::LegacyPolarCompare => 3,
    }
}
