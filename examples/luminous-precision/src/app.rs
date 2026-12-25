//! Window-owned reactive state, action routing, power policy, and host lifecycle.

use crate::aurora_gpu::{AuroraSurface, SharedAurora};
use crate::stage_view;
use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey, WindowEvent};
use oxiview::input::{Action, KeyBinding, KeyChord, Keymap, ReducedMotionPolicy, SemanticRole};
use oxiview::luminous::{
    AnimatedBeamHandle, AuroraLightFieldSpec, BlurTextHandle, BorderTrailLabHandle,
    ClearGlassStudioHandle, CometMode, DEFAULT_ACCENT_HUE_DEG, DynamicIslandHandle,
    LuminousAppearance, LuminousPalette, OdometerHandle, OscilloscopeHandle, PrismLampHandle,
    ProgressiveBlurHandle, SignalDagHandle, TelemetryChartHandle, TextScrambleHandle,
};
use oxiview::style::{AppearanceMode, FlexDirection, LayoutStyle, Length, Style};
use oxiview::text::TextSystem;
use oxiview::window::{Error, FrameTiming};
use oxiview::{
    AppContext, FramePolicy, HostTurn, ReactiveError, Scope, Signal, Size, UiError, UiTree, View,
    WindowHost, component, effect, node, signal,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Default logical viewport for the Luminous Precision native showcase (`1440 x 920`).
pub(crate) const SIZE: Size = Size::new(1440.0, 920.0);

pub(crate) fn failure(err: impl std::fmt::Display) -> Error {
    Error::Application(err.to_string())
}

pub(crate) fn to_ui_err(err: impl std::fmt::Display) -> oxiview::UiError {
    oxiview::UiError::Style(err.to_string())
}

/// Mounts a reactive container that rebuilds its single child whenever `read` changes.
pub(crate) fn reactive_slot<K: PartialEq + 'static>(
    style: Style,
    read: impl Fn() -> Result<K, ReactiveError> + 'static,
    build: impl Fn(K) -> Result<View, UiError> + 'static,
) -> View {
    let build = Rc::new(build);
    let last: Rc<RefCell<Option<K>>> = Rc::new(RefCell::new(None));
    node().style(style).on_binding(move |id, sender| {
        let build = Rc::clone(&build);
        let last = Rc::clone(&last);
        let _ = effect(move || {
            let key = read()?;
            let mut prev = last.borrow_mut();
            if prev.as_ref() == Some(&key) {
                return Ok(());
            }
            let build = Rc::clone(&build);
            let _ = sender.update(id, move |tree| {
                while let Some(&child) = tree.children(id)?.last() {
                    tree.remove(child)?;
                }
                let view = build(key)?;
                tree.mount(id, view)?;
                Ok(())
            });
            *prev = Some(read()?);
            Ok(())
        });
        Ok(())
    })
}

/// Convenience wrapper for a full-width flex-column reactive slot.
pub(crate) fn reactive_col<K: PartialEq + 'static>(
    grow: bool,
    read: impl Fn() -> Result<K, ReactiveError> + 'static,
    build: impl Fn(K) -> Result<View, UiError> + 'static,
) -> View {
    reactive_slot(
        Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.0),
                flex_grow: if grow { 1.0 } else { 0.0 },
                min_height: if grow {
                    Length::Points(0.0)
                } else {
                    Length::Auto
                },
                ..LayoutStyle::default()
            },
            ..Style::default()
        },
        read,
        build,
    )
}

/// Optional handles to live Stage-5 and Stage-6 widgets for coordinated replay & power sync.
#[derive(Clone, Default)]
pub(crate) struct StageHandles {
    pub blur_headline: Rc<RefCell<Option<BlurTextHandle>>>,
    pub frame_odometer: Rc<RefCell<Option<OdometerHandle>>>,
    pub rows_odometer: Rc<RefCell<Option<OdometerHandle>>>,
    pub encode_odometer: Rc<RefCell<Option<OdometerHandle>>>,
    pub telemetry: Rc<RefCell<Option<TelemetryChartHandle>>>,
    pub oscilloscope: Rc<RefCell<Option<OscilloscopeHandle>>>,
    pub dag: Rc<RefCell<Option<SignalDagHandle>>>,
    pub border_lab: Rc<RefCell<Option<BorderTrailLabHandle>>>,
    pub island: Rc<RefCell<Option<DynamicIslandHandle>>>,
    pub progressive_blur: Rc<RefCell<Option<ProgressiveBlurHandle>>>,
    pub prism_lamp: Rc<RefCell<Option<PrismLampHandle>>>,
    pub beam_hub: Rc<RefCell<Option<AnimatedBeamHandle>>>,
    pub scramble_lab: Rc<RefCell<Option<TextScrambleHandle>>>,
    pub clear_glass: Rc<RefCell<Option<ClearGlassStudioHandle>>>,
}

/// Shared reactive model for the entire Luminous Precision studio.
#[derive(Clone)]
pub(crate) struct StudioState {
    pub active_view: Signal<usize>,
    pub appearance: Signal<LuminousAppearance>,
    pub accent_hue: Signal<f64>,
    pub live_stream: Signal<bool>,
    pub reduced_motion: Signal<bool>,
    pub palette_open: Signal<bool>,
    pub flip_open: Signal<bool>,
    pub flip_title: Signal<String>,
    pub flip_key: Signal<String>,
    pub matrix_filter: Signal<usize>,
    pub gallery_screen: Signal<usize>,
    pub split_ratio: Signal<f64>,
    pub commit_label: Signal<String>,
    pub commit_phase: Signal<u8>,
    pub tour_active: Signal<bool>,
    pub frame_time_text: Signal<String>,
    pub rows_text: Signal<String>,
    pub encode_text: Signal<String>,
    pub dag_query: Signal<String>,
    pub jitter_step: Signal<u64>,
    pub replay_nonce: Signal<u64>,
    pub aurora_spec: Rc<Cell<AuroraLightFieldSpec>>,
    pub aurora: SharedAurora,
    pub handles: StageHandles,
}

impl StudioState {
    fn new(gpu_enabled: bool) -> Result<Self, oxiview::ReactiveError> {
        let aurora_spec = Rc::new(Cell::new(AuroraLightFieldSpec::default()));
        let aurora = Rc::new(RefCell::new(AuroraSurface::new(
            Rc::clone(&aurora_spec),
            gpu_enabled,
        )));
        Ok(Self {
            active_view: signal(0)?,
            appearance: signal(LuminousAppearance::ObsidianDark)?,
            accent_hue: signal(DEFAULT_ACCENT_HUE_DEG)?,
            live_stream: signal(true)?,
            reduced_motion: signal(false)?,
            palette_open: signal(false)?,
            flip_open: signal(false)?,
            flip_title: signal("Optical Surface Inspector".into())?,
            flip_key: signal("bento-telemetry".into())?,
            matrix_filter: signal(0)?,
            gallery_screen: signal(0)?,
            split_ratio: signal(52.0)?,
            commit_label: signal("⚡ Commit Frame".into())?,
            commit_phase: signal(0)?,
            tour_active: signal(false)?,
            frame_time_text: signal("3.42".into())?,
            rows_text: signal("100000".into())?,
            encode_text: signal("412".into())?,
            dag_query: signal("glass".into())?,
            jitter_step: signal(0)?,
            replay_nonce: signal(0)?,
            aurora_spec,
            aurora,
            handles: StageHandles::default(),
        })
    }

    /// Resolves the current 28-role optical palette.
    pub(crate) fn palette(&self) -> LuminousPalette {
        let appearance = self.appearance.get().unwrap_or_default();
        let hue = self.accent_hue.get().unwrap_or(DEFAULT_ACCENT_HUE_DEG);
        LuminousPalette::for_appearance(appearance, hue)
    }

    /// Toggles between `ObsidianDark` and `PorcelainLight`.
    pub(crate) fn toggle_appearance(&self) {
        let next = match self.appearance.get().unwrap_or_default() {
            LuminousAppearance::ObsidianDark => LuminousAppearance::PorcelainLight,
            LuminousAppearance::PorcelainLight => LuminousAppearance::ObsidianDark,
        };
        let _ = self.appearance.set_if_changed(next);
    }

    /// Toggles between `120.0 FPS · LIVE STREAM` and `0.0 FPS · SETTLED`.
    pub(crate) fn toggle_live_stream(&self) {
        let next = !self.live_stream.get().unwrap_or(true);
        let _ = self.live_stream.set_if_changed(next);
    }

    /// Toggles explicit Reduce Motion override.
    pub(crate) fn toggle_reduced_motion(&self) {
        let next = !self.reduced_motion.get().unwrap_or(false);
        let _ = self.reduced_motion.set_if_changed(next);
    }

    /// Opens the `FlipMorphDialog` from a Bento card shared layout key.
    pub(crate) fn open_flip(&self, key: &str, title: &str) {
        let _ = self.flip_key.set_if_changed(key.to_owned());
        let _ = self.flip_title.set_if_changed(title.to_owned());
        let _ = self.flip_open.set_if_changed(true);
    }

    /// Advances the deterministic rolling odometer metrics for the hero strip.
    pub(crate) fn jitter_odometers(&self) {
        const FRAMES: [&str; 4] = ["3.42", "2.89", "4.16", "3.08"];
        const ROWS: [&str; 4] = ["100000", "124800", "108420", "142900"];
        const ENCODES: [&str; 4] = ["412", "368", "485", "394"];
        let step = self.jitter_step.get().unwrap_or(0).wrapping_add(1);
        let idx = (step as usize) % FRAMES.len();
        let _ = self.jitter_step.set(step);
        let _ = self.frame_time_text.set(FRAMES[idx].to_owned());
        let _ = self.rows_text.set(ROWS[idx].to_owned());
        let _ = self.encode_text.set(ENCODES[idx].to_owned());
    }

    /// Starts the blur-bridged `Commit Frame` state morph sequence.
    pub(crate) fn trigger_commit(&self) {
        let phase = self.commit_phase.get().unwrap_or(0);
        if phase == 0 {
            let _ = self.commit_phase.set(1);
            let _ = self.commit_label.set("Compiling WGSL…".to_owned());
        } else {
            let _ = self.commit_phase.set(0);
            let _ = self.commit_label.set("⚡ Commit Frame".to_owned());
        }
    }

    /// Requests a replay of the hero entrance choreography.
    pub(crate) fn request_replay(&self) {
        let next = self.replay_nonce.get().unwrap_or(0).wrapping_add(1);
        let _ = self.replay_nonce.set(next);
    }
}

/// Window host managing keymaps, frame power policy, GPU Aurora updates, and choreography.
pub(crate) struct Host {
    pub state: StudioState,
    _scope: Scope,
    last_live_stream: bool,
    last_replay_nonce: u64,
    last_jitter_step: u64,
    commit_deadline: Option<Duration>,
    tour_deadline: Option<Duration>,
    tour_step: usize,
    aurora_time_secs: f64,
    last_frame_now: Option<Duration>,
    last_pointer: oxiview::Point,
}

impl Host {
    /// Mounts the Luminous Precision showcase onto `tree`.
    pub(crate) fn mount(
        context: Option<AppContext>,
        tree: &mut UiTree,
        deterministic: bool,
    ) -> Result<Self, Error> {
        if deterministic {
            let mut system = TextSystem::without_system_fonts();
            system
                .register_font(
                    include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf")
                        .to_vec(),
                )
                .map_err(failure)?;
            tree.set_text_system(Rc::new(RefCell::new(system)));
        }
        install_root_keymap(tree)?;
        tree.set_state_transitions_enabled(true)?;
        tree.set_appearance_mode(AppearanceMode::Dark)?;
        let scope = Scope::new().map_err(failure)?;
        let gpu_enabled = context.is_some();
        let state = scope
            .owner()
            .run(|| StudioState::new(gpu_enabled))
            .map_err(failure)?;
        let palette_toggle = state.palette_open;
        tree.register_action(
            tree.root(),
            Action::new("luminous.command_palette.toggle", "Toggle Command Palette"),
            move |_event, _tree, _commands| {
                let open = palette_toggle.get().unwrap_or(false);
                let _ = palette_toggle.set(!open);
            },
        )?;
        let view_state = state.clone();
        tree.mount(
            tree.root(),
            component(move || stage_view::root_view(view_state)),
        )?;
        Ok(Self {
            state,
            _scope: scope,
            last_live_stream: true,
            last_replay_nonce: 0,
            last_jitter_step: 0,
            commit_deadline: None,
            tour_deadline: None,
            tour_step: 0,
            aurora_time_secs: 0.0,
            last_frame_now: None,
            last_pointer: oxiview::Point::new(200.0, 120.0),
        })
    }

    fn sync_state(
        &mut self,
        tree: &mut UiTree,
        now: Duration,
        is_frame: bool,
    ) -> Result<(), Error> {
        let appearance = self.state.appearance.get().map_err(failure)?;
        let mode = match appearance {
            LuminousAppearance::ObsidianDark => AppearanceMode::Dark,
            LuminousAppearance::PorcelainLight => AppearanceMode::Light,
        };
        if tree.appearance_mode() != mode {
            tree.set_appearance_mode(mode)?;
        }

        let reduced = self.state.reduced_motion.get().map_err(failure)?;
        let rm_policy = if reduced {
            ReducedMotionPolicy::Always
        } else {
            ReducedMotionPolicy::System
        };
        if tree.reduced_motion_policy() != rm_policy {
            tree.set_reduced_motion_policy(rm_policy)?;
        }

        let live = self.state.live_stream.get().map_err(failure)?;
        let frame_policy = if live && !tree.reduced_motion() {
            FramePolicy::ContinuousWindow
        } else {
            FramePolicy::OnDemand
        };
        if tree.frame_policy() != frame_policy {
            tree.set_frame_policy(frame_policy);
        }

        if live != self.last_live_stream {
            self.last_live_stream = live;
            self.sync_live_widgets(tree, live)?;
        }

        self.sync_choreography(tree, now)?;
        self.update_aurora_spec(appearance, live && !tree.reduced_motion(), now, is_frame)?;
        Ok(())
    }

    fn sync_live_widgets(&self, tree: &mut UiTree, live: bool) -> Result<(), Error> {
        if let Some(telemetry) = self.state.handles.telemetry.borrow().as_ref() {
            let _ = telemetry.set_live_stream(tree, live);
        }
        if let Some(beam) = self.state.handles.beam_hub.borrow().as_ref() {
            let _ = beam.set_live_stream(tree, live);
        }
        if let Some(lab) = self.state.handles.border_lab.borrow().as_ref() {
            let target_mode = if live {
                CometMode::SingleComet
            } else {
                CometMode::OneShot
            };
            let _ = lab.set_mode(tree, target_mode);
        }
        Ok(())
    }

    fn sync_choreography(&mut self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        let replay_nonce = self.state.replay_nonce.get().map_err(failure)?;
        if replay_nonce != self.last_replay_nonce {
            self.last_replay_nonce = replay_nonce;
            if let Some(headline) = self.state.handles.blur_headline.borrow().as_ref() {
                let _ = headline.replay(tree);
            }
        }

        let jitter = self.state.jitter_step.get().map_err(failure)?;
        if jitter != self.last_jitter_step {
            self.last_jitter_step = jitter;
            for handle_cell in [
                &self.state.handles.frame_odometer,
                &self.state.handles.rows_odometer,
                &self.state.handles.encode_odometer,
            ] {
                if let Some(handle) = handle_cell.borrow().as_ref() {
                    let _ = handle.flash(tree, now);
                }
            }
        }

        let commit_phase = self.state.commit_phase.get().map_err(failure)?;
        if commit_phase == 1 {
            let deadline = self
                .commit_deadline
                .get_or_insert(now + Duration::from_millis(620));
            if now >= *deadline {
                let _ = self.state.commit_phase.set(2);
                let _ = self.state.commit_label.set("✓ Frame Committed".to_owned());
                self.commit_deadline = Some(now + Duration::from_millis(1200));
            }
        } else if commit_phase == 2 {
            if self.commit_deadline.is_some_and(|d| now >= d) {
                let _ = self.state.commit_phase.set(0);
                let _ = self.state.commit_label.set("⚡ Commit Frame".to_owned());
                self.commit_deadline = None;
            }
        } else {
            self.commit_deadline = None;
        }

        if self.state.tour_active.get().map_err(failure)? {
            let deadline = self
                .tour_deadline
                .get_or_insert(now + Duration::from_millis(1600));
            if now >= *deadline {
                self.advance_tour(tree, now);
                self.tour_deadline = Some(now + Duration::from_millis(1800));
            }
        } else {
            self.tour_deadline = None;
        }
        Ok(())
    }

    fn advance_tour(&mut self, tree: &mut UiTree, now: Duration) {
        match self.tour_step % 4 {
            0 => self.state.jitter_odometers(),
            1 => {
                if let Some(island) = self.state.handles.island.borrow().as_ref() {
                    let _ = island.cycle(tree, now);
                }
            }
            2 => {
                if let Some(dag) = self.state.handles.dag.borrow().as_ref() {
                    let _ = dag.fire_pulse(tree, now);
                }
            }
            _ => {
                if let Some(beam) = self.state.handles.beam_hub.borrow().as_ref() {
                    let _ = beam.trigger_burst(tree, self.tour_step % 3, now);
                }
            }
        }
        self.tour_step = self.tour_step.wrapping_add(1);
    }

    fn update_aurora_spec(
        &mut self,
        appearance: LuminousAppearance,
        animate: bool,
        now: Duration,
        is_frame: bool,
    ) -> Result<(), Error> {
        if is_frame {
            if let Some(prev) = self.last_frame_now
                && animate
            {
                let dt = now.saturating_sub(prev).as_secs_f64().min(0.1);
                self.aurora_time_secs += dt;
            }
            self.last_frame_now = Some(now);
        }
        let mut spec = self.state.aurora_spec.get();
        spec.time_secs = self.aurora_time_secs;
        spec.accent_hue_deg = self.state.accent_hue.get().map_err(failure)?;
        spec.appearance = appearance;
        self.state.aurora_spec.set(spec);
        Ok(())
    }

    fn handle_shortcuts(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        now: Duration,
    ) -> Result<(), Error> {
        if let WindowEvent::Key {
            code,
            modifiers,
            pressed,
            ..
        } = event
        {
            if let Some(dag) = self.state.handles.dag.borrow().as_ref() {
                let _ = dag.set_loupe_active(tree, modifiers.shift, self.last_pointer, now);
            }
            if !pressed {
                return Ok(());
            }
            let editing = tree
                .focused_node()
                .and_then(|id| tree.semantics(id).ok().flatten())
                .is_some_and(|s| matches!(s.role, SemanticRole::TextBox | SemanticRole::SearchBox));
            let palette_open = self.state.palette_open.get().map_err(failure)?;
            if !editing && !palette_open && !modifiers.meta && !modifiers.control && !modifiers.alt
            {
                match code {
                    KeyCode::Digit1 => {
                        let _ = self.state.active_view.set_if_changed(0);
                    }
                    KeyCode::Digit2 => {
                        let _ = self.state.active_view.set_if_changed(1);
                    }
                    KeyCode::Digit3 => {
                        let _ = self.state.active_view.set_if_changed(2);
                    }
                    KeyCode::Digit4 => {
                        let _ = self.state.active_view.set_if_changed(3);
                    }
                    _ => {}
                }
            }
        }
        if let WindowEvent::PointerMoved { position, .. } = event {
            self.last_pointer = *position;
            let mut spec = self.state.aurora_spec.get();
            spec.pointer = (
                (position.x() / SIZE.width()).clamp(0.0, 1.0),
                (position.y() / 360.0).clamp(0.0, 1.0),
            );
            self.state.aurora_spec.set(spec);
        }
        Ok(())
    }
}

impl WindowHost for Host {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), Error> {
        let old_deadline = self.next_deadline();
        check_dispatch(turn.dispatch)?;
        self.handle_shortcuts(event, tree, turn.now)?;
        self.sync_state(tree, turn.now, matches!(event, WindowEvent::Frame { .. }))?;
        check_dispatch(&tree.flush_updates(turn.viewport, |_, _, _| {})?)?;
        turn.scheduler.set_frame_policy(tree.frame_policy());
        if old_deadline != self.next_deadline() {
            turn.scheduler.cancel_timed_request();
        }
        Ok(())
    }

    fn before_paint(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _reduced_motion: bool,
        _timing: FrameTiming,
    ) -> Result<(), Error> {
        let _ = self.state.aurora.borrow_mut().render_if_needed();
        Ok(())
    }

    fn destroyed(&mut self, tree: &mut UiTree) {
        tree.set_frame_policy(FramePolicy::OnDemand);
        self.commit_deadline = None;
        self.tour_deadline = None;
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.commit_deadline
            .into_iter()
            .chain(self.tour_deadline)
            .min()
    }
}

fn install_root_keymap(tree: &mut UiTree) -> Result<(), Error> {
    let bindings = [true, false].map(|meta| {
        let modifiers = KeyModifiers {
            meta,
            control: !meta,
            ..Default::default()
        };
        let chord = KeyChord::logical(LogicalKey::Character("k".into()), modifiers);
        KeyBinding::new("luminous.command_palette.toggle", [chord])
    });
    tree.set_keymap(tree.root(), Keymap::new(bindings).map_err(failure)?)?;
    Ok(())
}

fn check_dispatch(dispatch: &oxiview::input::UiDispatchResult) -> Result<(), Error> {
    for report in &dispatch.reports {
        for outcome in &report.outcomes {
            if let Err(error) = &outcome.result {
                return Err(failure(error));
            }
        }
    }
    Ok(())
}
