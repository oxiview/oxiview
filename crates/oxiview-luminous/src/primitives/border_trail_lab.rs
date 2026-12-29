//! Two differently shaped border specimens share an orbit clock and intensity preset.
//! Changing the controls preserves the phase. Only the pulse trigger requests a restart.

mod styles;

use crate::LuminousLanguage;
use crate::comet::{CometClock, CometMode, CometPreset, CometTrailOptions};
use crate::controls::{ButtonVariant, LuminousButton};
use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii};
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
    build_mode_segmented, build_preset_segmented, build_sliders_row, lab_root_style,
    overlay_fill_style, paint_specimen,
};

const CAPSULE_RADIUS: f64 = 10.0;
const CARD_RADIUS: f64 = 14.0;
const DEFAULT_TAIL_FRACTION: f64 = 0.175;
const DEFAULT_PERIOD_SECS: f64 = 4.6;
const ONE_SHOT_PERIOD_MS: u64 = 760;
const CARD_PHASE_OFFSET: f64 = 0.27;
const PRESETS: [CometPreset; 3] = [
    CometPreset::Subtle,
    CometPreset::Standard,
    CometPreset::Showcase,
];

const MODES: [CometMode; 4] = [
    CometMode::SingleComet,
    CometMode::DualFiber,
    CometMode::OneShot,
    CometMode::LegacyPolarCompare,
];

#[derive(Clone, Copy, Default)]
struct SpecimenNodes {
    root: Option<NodeId>,
    stroke: Option<NodeId>,
}

struct LabState {
    lang: LuminousLanguage,
    palette: LuminousPalette,
    mode_signal: Signal<usize>,
    preset_signal: Signal<usize>,
    live: Option<Signal<bool>>,
    tail_signal: Signal<f64>,
    period_signal: Signal<f64>,
    root_node: Option<NodeId>,
    capsule: SpecimenNodes,
    card: SpecimenNodes,
    clock: CometClock,
    settled: bool,
}

impl LabState {
    fn mode(&self) -> CometMode {
        let idx = self.mode_signal.get().unwrap_or(0);
        MODES.get(idx).copied().unwrap_or(CometMode::SingleComet)
    }

    fn preset(&self) -> CometPreset {
        let index = self.preset_signal.get().unwrap_or(1);
        PRESETS.get(index).copied().unwrap_or(CometPreset::Standard)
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

    fn comet_options(&self) -> CometTrailOptions {
        let mode = self.mode();
        let period_ms = if mode == CometMode::OneShot {
            ONE_SHOT_PERIOD_MS
        } else {
            (self.period_secs() * 1000.0).round() as u64
        };
        CometTrailOptions::default()
            .preset(self.preset())
            .mode(mode)
            .period_ms(period_ms)
            .radius(CAPSULE_RADIUS)
            .tail_fraction(self.tail_fraction())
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
        self.change(tree, |state| state.mode_signal.set(mode_to_index(mode)))
    }

    /// Changes both specimens' intensity while preserving the current orbit.
    ///
    /// # Errors
    /// Returns a tree error if the selection or animation driver cannot be updated.
    pub fn set_preset(&self, tree: &mut UiTree, preset: CometPreset) -> Result<(), UiError> {
        let index = match preset {
            CometPreset::Subtle => 0,
            CometPreset::Standard => 1,
            CometPreset::Showcase => 2,
        };
        self.change(tree, |state| {
            state.preset_signal.set_if_changed(index).map(|_| ())
        })
    }

    /// Starts a new pulse even when the previous single orbit has not finished.
    ///
    /// # Errors
    /// Returns a tree error if the selection or animation driver cannot be updated.
    pub fn trigger_one_shot(&self, tree: &mut UiTree, at: Duration) -> Result<(), UiError> {
        self.change(tree, |state| {
            state
                .mode_signal
                .set_if_changed(mode_to_index(CometMode::OneShot))?;
            state.clock.restart(at);
            Ok(())
        })
    }

    fn change(
        &self,
        tree: &mut UiTree,
        update: impl FnOnce(&mut LabState) -> Result<(), ReactiveError>,
    ) -> Result<(), UiError> {
        let root = {
            let mut state = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            update(&mut state).map_err(|e| UiError::Reactive(e.to_string()))?;
            state.settled = false;
            state.root_node
        };
        if let Some(id) = root.filter(|&id| tree.contains(id)) {
            tree.wake_animation_driver(id)?;
        }
        Ok(())
    }

    /// Returns the current border intensity preset.
    #[must_use]
    pub fn preset(&self) -> CometPreset {
        self.state.borrow().preset()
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

    /// Returns the mounted command capsule node identity, if mounted.
    #[must_use]
    pub fn capsule_node(&self) -> Option<NodeId> {
        self.state.borrow().capsule.root
    }

    /// Returns the mounted obsidian card node identity, if mounted.
    #[must_use]
    pub fn card_node(&self) -> Option<NodeId> {
        self.state.borrow().card.root
    }
}

/// A command capsule and a rounded card driven by one [`CometBorderTrail`](crate::CometBorderTrail)
/// clock. The toolbar selects one of four modes and three intensity presets. The two
/// sliders control tail length and continuous orbit period independently.
#[must_use]
pub struct BorderTrailLab {
    state: Rc<RefCell<LabState>>,
}

impl BorderTrailLab {
    /// Starts a single comet with standard intensity and a 4.6-second orbit.
    ///
    /// # Errors
    /// Returns [`Error::Ui`] if reactive signals cannot be initialized.
    pub fn new(palette: LuminousPalette) -> Result<Self, Error> {
        let mode_signal = signal(0usize)?;
        let tail_signal = signal(DEFAULT_TAIL_FRACTION)?;
        let period_signal = signal(DEFAULT_PERIOD_SECS)?;
        let state = LabState {
            lang: LuminousLanguage::default(),
            palette,
            mode_signal,
            preset_signal: signal(1usize)?,
            live: None,
            tail_signal,
            period_signal,
            root_node: None,
            capsule: SpecimenNodes::default(),
            card: SpecimenNodes::default(),
            clock: CometClock::default(),
            settled: false,
        };
        Ok(Self {
            state: Rc::new(RefCell::new(state)),
        })
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(self, lang: LuminousLanguage) -> Self {
        self.state.borrow_mut().lang = lang;
        self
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
        let (palette, lang, mode_signal, preset_signal, tail_signal, period_signal, live_stream) = {
            let guard = self.state.borrow();
            (
                guard.palette,
                guard.lang,
                guard.mode_signal,
                guard.preset_signal,
                guard.tail_signal,
                guard.period_signal,
                guard.live,
            )
        };

        let controls_row = build_controls_row(
            palette,
            build_mode_segmented(palette, mode_signal, lang),
            build_preset_segmented(palette, preset_signal, lang),
            Rc::clone(&self.state),
        );
        let specimens = build_specimens_row(palette, Rc::clone(&self.state));

        let mount_state = Rc::clone(&self.state);
        let driver_state = Rc::clone(&self.state);
        let eff_state = Rc::clone(&self.state);

        node()
            .style(lab_root_style(palette))
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Border Trail Lab", "边框光迹实验室"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_state.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_binding(move |root_id, sender| {
                let state = Rc::clone(&eff_state);
                effect(move || {
                    let _ = mode_signal.get()?;
                    let _ = preset_signal.get()?;
                    if let Some(live) = live_stream {
                        let _ = live.get()?;
                    }
                    let _ = tail_signal.get()?;
                    let _ = period_signal.get()?;
                    if let Ok(mut guard) = state.try_borrow_mut() {
                        guard.settled = false;
                    }
                    sender
                        .wake_animation_driver(root_id)
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_layout_change(|tree, id, _| tree.wake_animation_driver(id))
            .child(controls_row)
            .child(specimens)
            .on_animation_frame(move |tree, _id, at| step_lab_driver(tree, at, &driver_state))
    }
}

fn build_specimens_row(palette: LuminousPalette, state: Rc<RefCell<LabState>>) -> View {
    let lang = state.borrow().lang;
    let capsule = build_specimen_view(
        palette,
        Rc::clone(&state),
        true,
        SpecimenSpec {
            height: 40.0,
            radius: CAPSULE_RADIUS,
            title: lang.text("◎  Optical loupe · Command bar", "◎  光学放大镜 · 命令栏"),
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
            title: lang.text("Corner Catchlight", "圆角高光"),
            subtitle: lang.text(
                "Watch the tip turn. In Conic mode it speeds up on straight edges.",
                "观察光点绕过圆角时的高光。切换到锥形渐变，比较光点在长边上的加速效果。",
            ),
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
            min_width: Length::Points(0.),
            flex_wrap: oxiview_style::FlexWrap::Wrap,
            row_gap: Length::Points(4.),
            column_gap: Length::Points(12.0),
            ..LayoutStyle::default()
        }
    } else {
        LayoutStyle {
            flex_direction: FlexDirection::Column,
            justify_content: ContentAlignment::SpaceBetween,
            flex_grow: 1.0,
            min_width: Length::Points(0.),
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
                min_height: Length::Points(spec.height),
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
    let lang = guard.lang;
    let modes = [
        lang.text(
            "COMET · CONSTANT ARC SPEED",
            "模式 · 等弧长彗星（ds/dt = 常数）",
        ),
        lang.text("TWIN FIBERS · OPPOSITE TIPS", "模式 · 对向双光纤"),
        lang.text("PULSE · ONE LAP", "模式 · 单圈脉冲"),
        lang.text("CONIC · CONSTANT ANGULAR SPEED", "模式 · 传统锥形渐变"),
    ];
    let status = node()
        .style(Style {
            layout: LayoutStyle {
                justify_content: ContentAlignment::SpaceBetween,
                flex_wrap: oxiview_style::FlexWrap::Wrap,
                row_gap: Length::Points(4.),
                column_gap: Length::Points(8.),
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
        .child(build_sliders_row(
            p,
            guard.tail_signal,
            guard.period_signal,
            lang,
        ))
}

fn build_controls_row(
    palette: LuminousPalette,
    modes: View,
    presets: View,
    state: Rc<RefCell<LabState>>,
) -> View {
    let lang = state.borrow().lang;
    let handle = BorderTrailLabHandle { state };
    let pulse_button = LuminousButton::new(palette, lang.text("⚡ Fire pulse", "⚡ 触发单圈脉冲"))
        .variant(ButtonVariant::Secondary)
        .on_activate(move |tree, at| handle.trigger_one_shot(tree, at))
        .view();
    node()
        .style(Style {
            layout: LayoutStyle {
                // Leave room for the segmented controls' and button's focus rings
                // even when a wrapped line uses the full width.
                padding: Edges::symmetric(Length::Points(2.), Length::Points(0.)),
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                flex_wrap: oxiview_style::FlexWrap::Wrap,
                row_gap: Length::Points(8.),
                column_gap: Length::Points(8.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(modes)
        .child(presets)
        .child(pulse_button)
}

fn step_lab_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<LabState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (palette, options, frame, capsule, card) = {
        let mut state = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let options = state.comet_options();
        let paused = state.live.is_some_and(|live| !live.get().unwrap_or(false));
        let running = !reduced && (!paused || options.mode == CometMode::OneShot);
        let frame = state.clock.sample(at, &options, running);
        state.settled = !frame.active;
        (state.palette, options, frame, state.capsule, state.card)
    };
    paint_specimen(tree, palette, frame, &options, capsule)?;
    paint_specimen(
        tree,
        palette,
        frame.shifted(CARD_PHASE_OFFSET),
        &options.radius(CARD_RADIUS),
        card,
    )?;
    Ok(if frame.active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

const fn mode_to_index(mode: CometMode) -> usize {
    match mode {
        CometMode::SingleComet => 0,
        CometMode::DualFiber => 1,
        CometMode::OneShot => 2,
        CometMode::LegacyPolarCompare => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_base::Size;

    #[test]
    fn changing_orbit_controls_preserves_phase_and_ignores_time_spent_paused() {
        let mut tree = UiTree::new().unwrap();
        let live = signal(true).unwrap();
        let lab = BorderTrailLab::new(LuminousPalette::default())
            .unwrap()
            .live_stream(live);
        let handle = lab.handle();
        let tail = lab.state.borrow().tail_signal;
        let period = lab.state.borrow().period_signal;
        tree.mount(tree.root(), lab.view()).unwrap();
        let sample = |tree: &mut UiTree, ms| {
            tree.flush_updates(Size::new(720., 480.), |_, _, _| {})
                .unwrap();
            tree.advance_style_transitions(Duration::from_millis(ms))
                .unwrap();
            handle.state.borrow().clock.current()
        };
        let initial = sample(&mut tree, 0);
        let before = sample(&mut tree, 1150);
        assert!((before.phase - (initial.phase + 0.25).fract()).abs() < 1e-9);
        handle.set_mode(&mut tree, CometMode::DualFiber).unwrap();
        handle.set_preset(&mut tree, CometPreset::Showcase).unwrap();
        period.set(2.).unwrap();
        tail.set(0.12).unwrap();
        let after = sample(&mut tree, 1350);
        assert!((after.phase - (before.phase + 0.1).fract()).abs() < 1e-9);
        live.set(false).unwrap();
        let paused = sample(&mut tree, 1450);
        assert!(!paused.active);
        assert_eq!(paused.phase, after.phase);
        live.set(true).unwrap();
        let resumed = sample(&mut tree, 9000);
        assert_eq!(resumed.phase, paused.phase);
        assert!(resumed.active);
    }
}
