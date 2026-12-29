//! Window-owned reactive state, action routing, power policy, and host lifecycle.

mod choreography;
mod language;
#[cfg(any(test, target_arch = "wasm32"))]
mod launch;

use crate::aurora_gpu::{AuroraSurface, SharedAurora};
use crate::retained::{Location, Playback};
use crate::stage_view;
use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey, WindowEvent};
use oxiview::input::{Action, KeyBinding, KeyChord, Keymap, ReducedMotionPolicy, SemanticRole};
use oxiview::luminous::{
    AnimatedBeamHandle, AuroraLightFieldSpec, BlurTextHandle, BorderTrailLabHandle,
    ClearGlassStudioHandle, DEFAULT_ACCENT_HUE_DEG, DynamicIslandHandle, LuminousAppearance,
    LuminousLanguage, LuminousPalette, OdometerHandle, OscilloscopeHandle, PrismLampHandle,
    ProgressiveBlurHandle, SignalDagHandle, TelemetryChartHandle, TextScrambleHandle,
};
use oxiview::style::{AppearanceMode, FlexDirection, LayoutStyle, Length, Style};
#[cfg(not(target_arch = "wasm32"))]
use oxiview::text::TextSystem;
use oxiview::window::{Error, FrameTiming};
use oxiview::{
    FramePolicy, HostTurn, ReactiveError, Scope, Signal, Size, UiError, UiTree, View, WindowHost,
    component, effect, node, signal,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub(crate) use choreography::StudioCommand;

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
        effect(move || {
            let key = read()?;
            let mut prev = last.borrow_mut();
            if prev.as_ref() == Some(&key) {
                return Ok(());
            }
            let build = Rc::clone(&build);
            sender
                .update(id, move |tree| {
                    let location = Location::capture(tree, id)?;
                    while let Some(&child) = tree.children(id)?.last() {
                        tree.remove(child)?;
                    }
                    let view = build(key)?;
                    tree.mount(id, location.restore(view))?;
                    Ok(())
                })
                .map_err(|e| ReactiveError::User(e.to_string()))?;
            *prev = Some(read()?);
            Ok(())
        })
        .map_err(to_ui_err)?;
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
    pub hero: Rc<Cell<Option<oxiview::NodeId>>>,
    pub viewport: Rc<Cell<Option<oxiview::NodeId>>>,
    pub matrix: Rc<Cell<Option<oxiview::NodeId>>>,
    pub inspector_dag: Rc<RefCell<Option<SignalDagHandle>>>,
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
    pub interactive: bool,
    pub active_view: Signal<usize>,
    pub appearance: Signal<LuminousAppearance>,
    pub accent_hue: Signal<f64>,
    pub live_stream: Signal<bool>,
    pub chart_playback: Playback,
    pub border_playback: Playback,
    pub beam_playback: Playback,
    pub reduced_motion: Signal<bool>,
    pub palette_open: Signal<bool>,
    pub flip_open: Signal<bool>,
    pub flip_key: Signal<String>,
    pub matrix_filter: Signal<usize>,
    pub gallery: crate::gallery_view::GalleryState,
    #[cfg(target_arch = "wasm32")]
    pub artwork: Rc<crate::gallery_view::art::Artwork>,
    pub gallery_screen: Signal<usize>,
    pub gallery_render_mode: Signal<usize>,
    pub language: Signal<LuminousLanguage>,
    pub chart_mode: Signal<usize>,
    pub compact: Signal<bool>,
    pub fps_label: Signal<String>,
    pub pending: Rc<Cell<Option<StudioCommand>>>,

    pub commit_label: Signal<String>,
    pub commit_phase: Signal<u8>,
    pub profile: Signal<usize>,
    pub damping: Signal<bool>,
    pub guides: Signal<bool>,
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
            interactive: gpu_enabled,
            active_view: signal(0)?,
            appearance: signal(LuminousAppearance::ObsidianDark)?,
            accent_hue: signal(DEFAULT_ACCENT_HUE_DEG)?,
            live_stream: signal(true)?,
            chart_playback: Playback::new()?,
            border_playback: Playback::new()?,
            beam_playback: Playback::new()?,
            reduced_motion: signal(false)?,
            palette_open: signal(false)?,
            flip_open: signal(false)?,
            flip_key: signal("bento-telemetry".into())?,
            matrix_filter: signal(0)?,
            gallery: crate::gallery_view::GalleryState::new()?,
            #[cfg(target_arch = "wasm32")]
            artwork: Rc::default(),
            gallery_screen: signal(0)?,
            gallery_render_mode: signal(0)?,
            language: signal(LuminousLanguage::default())?,
            chart_mode: signal(0)?,
            compact: signal(false)?,
            fps_label: signal(if gpu_enabled { "— FPS" } else { "SIM FPS" }.into())?,
            pending: Rc::default(),
            commit_label: signal(language::commit_text(LuminousLanguage::default(), 0).to_owned())?,
            commit_phase: signal(0)?,
            profile: signal(0)?,
            damping: signal(true)?,
            guides: signal(true)?,
            tour_active: signal(false)?,
            frame_time_text: signal("2.14".into())?,
            rows_text: signal("100,000".into())?,
            encode_text: signal("420".into())?,
            dag_query: signal("optical_glass".into())?,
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
    pub(crate) fn open_flip(&self, key: &str) {
        let _ = self.flip_key.set_if_changed(key.to_owned());
        let _ = self.flip_open.set_if_changed(true);
    }

    /// Advances the deterministic rolling odometer metrics for the hero strip.
    pub(crate) fn jitter_odometers(&self) {
        const FRAMES: [&str; 4] = ["2.14", "2.89", "4.16", "3.08"];
        const ROWS: [&str; 4] = ["100,000", "124,800", "108,420", "142,900"];
        const ENCODES: [&str; 4] = ["420", "368", "485", "394"];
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
            let _ = self.set_commit_phase(1);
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
    shift_held: bool,
    last_hue: f64,
    measured: Option<FrameStats>,
    submitted: Option<FrameStats>,
    last_replay_nonce: u64,
    last_jitter_step: u64,
    commit_deadline: Option<Duration>,
    tour_deadline: Option<Duration>,
    tour_step: usize,
    intro_deadline: Option<Duration>,
    pulse_deadline: Option<Duration>,
    last_query: String,
    aurora_time_secs: f64,
    last_frame_now: Option<Duration>,
    last_pointer: oxiview::Point,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Interactive,
    #[cfg(not(target_arch = "wasm32"))]
    Preview,
    #[cfg(not(target_arch = "wasm32"))]
    SingleFont,
}

impl Host {
    /// Mounts the same application tree in the live runners and the offline replay.
    pub(crate) fn mount(tree: &mut UiTree, mode: Mode) -> Result<Self, Error> {
        Self::mount_configured(tree, mode, |_| Ok(()))
    }

    fn mount_configured(
        tree: &mut UiTree,
        mode: Mode,
        configure: impl FnOnce(&StudioState) -> Result<(), ReactiveError>,
    ) -> Result<Self, Error> {
        let gpu_enabled = mode == Mode::Interactive;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let deterministic = mode == Mode::SingleFont;
            if deterministic || (mode == Mode::Preview && !cfg!(target_os = "macos")) {
                // Prefer installed CJK faces in exported artwork. The explicit text
                // fixture keeps layout valid even when the host has no font service.
                let mut system = if deterministic {
                    TextSystem::without_system_fonts()
                } else {
                    TextSystem::new()
                };
                system
                    .register_font(
                        include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf")
                            .to_vec(),
                    )
                    .map_err(failure)?;
                tree.set_text_system(Rc::new(RefCell::new(system)));
            }
            if !deterministic {
                let system = tree.text_system();
                for bytes in [
                    include_bytes!("../fonts/Inter.ttf").as_slice(),
                    include_bytes!("../fonts/JetBrainsMono.ttf").as_slice(),
                    include_bytes!("../fonts/LuminousCJK.ttf").as_slice(),
                ] {
                    system
                        .borrow_mut()
                        .register_font(bytes.to_vec())
                        .map_err(failure)?;
                }
            }
        }
        let theme = oxiview::style::Theme::from_toml(include_str!("stage_view/controls.toml"))
            .map_err(failure)?;
        tree.set_theme(theme)?;
        install_root_keymap(tree)?;
        tree.set_state_transitions_enabled(true)?;
        tree.set_appearance_mode(AppearanceMode::Dark)?;
        let scope = Scope::new().map_err(failure)?;
        let state = scope
            .owner()
            .run(|| StudioState::new(gpu_enabled))
            .map_err(failure)?;
        configure(&state).map_err(failure)?;
        let palette_toggle = state.palette_open;
        tree.register_action(
            tree.root(),
            Action::new("luminous.command_palette.toggle", "Toggle Command Palette"),
            move |_event, _tree, _commands| {
                let open = palette_toggle.get().unwrap_or(false);
                let _ = palette_toggle.set(!open);
            },
        )?;
        let theme = state.clone();
        tree.register_action(
            tree.root(),
            Action::new("luminous.theme", "Change appearance"),
            move |_, _, _| theme.toggle_appearance(),
        )?;
        let power = state.clone();
        tree.register_action(
            tree.root(),
            Action::new("luminous.stream", "Pause or resume stream"),
            move |_, _, _| power.toggle_live_stream(),
        )?;
        let view_state = state.clone();
        tree.mount(
            tree.root(),
            component(move || stage_view::root_view(view_state)),
        )?;
        Ok(Self {
            state,
            _scope: scope,
            shift_held: false,
            last_hue: DEFAULT_ACCENT_HUE_DEG,
            submitted: gpu_enabled.then(FrameStats::default),
            measured: (!cfg!(target_arch = "wasm32")
                && gpu_enabled
                && std::env::var_os("OXIVIEW_FRAME_STATS").is_some())
            .then(FrameStats::default),
            last_replay_nonce: u64::MAX,
            last_jitter_step: 0,
            commit_deadline: None,
            tour_deadline: None,
            tour_step: 0,
            intro_deadline: None,
            pulse_deadline: None,
            last_query: "optical_glass".into(),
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
        viewport: Size,
    ) -> Result<(), Error> {
        self.state
            .compact
            .set_if_changed(viewport.width() < 1360.)
            .map_err(failure)?;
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
        let playing = live
            && !tree.reduced_motion()
            && !self.state.flip_open.get().map_err(failure)?
            && !self.state.palette_open.get().map_err(failure)?;
        for playback in [
            &self.state.chart_playback,
            &self.state.border_playback,
            &self.state.beam_playback,
        ] {
            playback
                .update(tree, playing, viewport.height())
                .map_err(failure)?;
        }
        let animate = playing && self.hero_visible(tree);
        let frame_policy = if animate {
            FramePolicy::ContinuousWindow
        } else {
            FramePolicy::OnDemand
        };
        if tree.frame_policy() != frame_policy {
            tree.set_frame_policy(frame_policy);
        }

        let hue = self.state.accent_hue.get().map_err(failure)?;
        if (hue - self.last_hue).abs() > f64::EPSILON {
            self.last_hue = hue;
            if let Some(chart) = self.state.handles.telemetry.borrow().as_ref()
                && chart.canvas_node().is_some_and(|id| tree.contains(id))
            {
                chart.set_iris(tree, self.state.palette().iris)?;
            }
        }
        self.sync_choreography(tree, now, playing)?;
        self.update_aurora_spec(appearance, animate, now, is_frame)?;
        Ok(())
    }

    fn hero_visible(&self, tree: &UiTree) -> bool {
        self.state
            .handles
            .hero
            .get()
            .and_then(|id| tree.bounds(id).ok())
            .is_some_and(|bounds| bounds.edges()[3] > 56.0)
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
            repeat,
            ..
        } = event
        {
            if *code == KeyCode::Shift {
                self.shift_held = *pressed;
                self.sync_loupe(tree, now)?;
            }
            if !pressed || *repeat {
                return Ok(());
            }
            let editing = tree
                .focused_node()
                .and_then(|id| tree.semantics(id).ok().flatten())
                .is_some_and(|s| matches!(s.role, SemanticRole::TextBox | SemanticRole::SearchBox));
            let palette_open = self.state.palette_open.get().map_err(failure)?;
            if !editing
                && !palette_open
                && !self.state.flip_open.get().map_err(failure)?
                && !modifiers.meta
                && !modifiers.control
                && !modifiers.alt
            {
                match code {
                    KeyCode::Digit1 => self.state.navigate(StudioCommand::Gallery(0)),
                    KeyCode::Digit2 => self.state.navigate(StudioCommand::Gallery(1)),
                    KeyCode::Digit3 => self.state.navigate(StudioCommand::Gallery(2)),
                    KeyCode::Digit4 => self.state.navigate(StudioCommand::Glass),
                    KeyCode::KeyM => self.state.navigate(StudioCommand::Matrix),
                    KeyCode::KeyB => self.state.navigate(StudioCommand::Comet),
                    KeyCode::KeyI => self.state.navigate(StudioCommand::Island),
                    KeyCode::KeyA => self.state.navigate(StudioCommand::Tour),
                    KeyCode::KeyR => self.state.navigate(StudioCommand::Replay),
                    KeyCode::KeyP => self.state.navigate(StudioCommand::Pulse),
                    KeyCode::KeyT => self.state.navigate(StudioCommand::Theme),
                    _ => {}
                }
            }
        }
        if let WindowEvent::PointerMoved { position, .. } = event {
            self.last_pointer = *position;
            if self.shift_held {
                self.sync_loupe(tree, now)?;
            }
            if self.hero_visible(tree)
                && let Some(hero) = self.state.handles.hero.get()
                && let Ok(bounds) = tree.bounds(hero)
            {
                let [x, y, right, bottom] = bounds.edges();
                if right > x && bottom > y {
                    let mut spec = self.state.aurora_spec.get();
                    spec.pointer = (
                        ((position.x() - x) / (right - x)).clamp(0., 1.),
                        ((position.y() - y) / (bottom - y)).clamp(0., 1.),
                    );
                    self.state.aurora_spec.set(spec);
                }
            }
        }
        if matches!(
            event,
            WindowEvent::PointerLeft { .. }
                | WindowEvent::PointerInterrupted { .. }
                | WindowEvent::VisibilityChanged { visible: false, .. }
                | WindowEvent::ActivationChanged { active: false, .. }
        ) && self.shift_held
        {
            self.shift_held = false;
            self.sync_loupe(tree, now)?;
        }
        Ok(())
    }

    fn sync_loupe(&self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        let handles = &self.state.handles;
        let inspector = self.state.flip_open.get().map_err(failure)?;
        let dag = if inspector {
            &handles.inspector_dag
        } else {
            &handles.dag
        };
        if let Some(dag) = dag.borrow().as_ref() {
            dag.set_loupe_in_viewport(
                tree,
                self.shift_held && !self.state.palette_open.get().map_err(failure)?,
                self.last_pointer,
                now,
            )?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct FrameStats {
    start: Option<Duration>,
    idle_since: Option<Duration>,
    count: usize,
}

impl WindowHost for Host {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), Error> {
        if matches!(
            event,
            WindowEvent::Resized { .. }
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::VisibilityChanged { .. }
        ) {
            self.last_frame_now = None;
            if let Some(stats) = self.submitted.as_mut() {
                *stats = FrameStats::default();
            }
        }
        let old_deadline = self.next_deadline();
        check_dispatch(turn.dispatch)?;
        self.handle_shortcuts(event, tree, turn.now)?;
        // A command from the gallery can target a stage tile mounted in this turn.
        if self.state.pending.get().is_some() {
            check_dispatch(&tree.flush_updates(turn.viewport, |_, _, _| {})?)?;
            tree.layout(turn.viewport)?;
        }
        self.sync_state(
            tree,
            turn.now,
            matches!(event, WindowEvent::Frame { .. }),
            turn.viewport,
        )?;
        check_dispatch(&tree.flush_updates(turn.viewport, |_, _, _| {})?)?;
        turn.scheduler.set_frame_policy(tree.frame_policy());
        if old_deadline != self.next_deadline() {
            turn.scheduler.cancel_timed_request();
        }
        Ok(())
    }

    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        _viewport: Size,
        _reduced_motion: bool,
        _timing: FrameTiming,
    ) -> Result<(), Error> {
        if self.hero_visible(tree) {
            self.state
                .aurora
                .borrow_mut()
                .render_if_needed()
                .map_err(failure)?;
        }
        Ok(())
    }

    #[expect(
        clippy::print_stderr,
        reason = "explicitly requested diagnostic sample of submitted frames"
    )]
    fn frame_submitted(&mut self, tree: &UiTree, frame: oxiview::window::FrameSubmission) {
        if let Some(stats) = &mut self.submitted {
            if self.state.live_stream.get().unwrap_or(false) && !tree.reduced_motion() {
                let now = frame.submission_timestamp;
                // An on-demand window can sleep for seconds between input
                // bursts. Do not charge that sleep to the next animation.
                if stats
                    .idle_since
                    .is_some_and(|idle| now.saturating_sub(idle) > Duration::from_millis(250))
                {
                    *stats = FrameStats::default();
                }
                stats.idle_since = (!tree.frame_policy().is_continuous()
                    && !tree.frame_demand().needs_frame())
                .then_some(now);
                let since = *stats.start.get_or_insert(now);
                let elapsed = now.saturating_sub(since).as_secs_f64();
                if elapsed >= 1.0 {
                    let fps = stats.count as f64 / elapsed;
                    let _ = self.state.fps_label.set_if_changed(format!("{fps:.1} FPS"));
                    stats.start = Some(now);
                    stats.count = 0;
                }
                stats.count += 1;
            } else {
                *stats = FrameStats::default();
            }
        }
        if let Some(stats) = &mut self.measured {
            let now = frame.submission_timestamp;
            let start = *stats.start.get_or_insert(now);
            let elapsed = now.saturating_sub(start).as_secs_f64();
            if elapsed >= 2.0 {
                eprintln!(
                    "View {} · {:.1} submitted frames/s over {:.2}s · {:.2}ms refresh · {:?}",
                    self.state.active_view.get().unwrap_or_default() + 1,
                    stats.count as f64 / elapsed,
                    elapsed,
                    frame.timing.refresh_interval.as_secs_f64() * 1000.,
                    tree.frame_policy()
                );
                stats.start = Some(now);
                stats.count = 0;
            }
            stats.count += 1;
        }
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
            .chain(self.intro_deadline)
            .chain(self.pulse_deadline)
            .min()
    }
}

fn install_root_keymap(tree: &mut UiTree) -> Result<(), Error> {
    let bindings = [
        ("k", "luminous.command_palette.toggle"),
        ("l", "luminous.theme"),
        ("p", "luminous.stream"),
    ]
    .map(|(key, action)| {
        let modifiers = KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            shift: key != "k",
            ..Default::default()
        };
        KeyBinding::new(
            action,
            [KeyChord::logical(
                LogicalKey::Character(key.into()),
                modifiers,
            )],
        )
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
