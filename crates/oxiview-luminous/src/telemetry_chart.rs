//! 100k-point LTTB streaming telemetry spline chart and interactive [`RangeScrubber`].

mod driver;
mod render;
mod styles;

use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use driver::{
    handle_canvas_pointer, handle_scrubber_pointer, paint_telemetry, step_telemetry_driver,
};
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::motion::{Easing, Motion, MotionSpec};
use oxiview_widgets_extra::DataPoint;
use render::{CHART_DECIMATE_POINTS, SCRUBBER_DECIMATE_POINTS, blend_decimated};
use std::{cell::RefCell, rc::Rc, time::Duration};
use styles::{canvas_style, hud_glass_style, root_style, scrubber_style};

pub use render::{
    DEFAULT_SAMPLE_COUNT, FRAME_BUDGET_MS, MAX_Y_MS, TelemetryHudReadout, TelemetryMode,
    TelemetrySample, decimate_window, generate_telemetry_series,
};

const MODE_MORPH_MS: u64 = 320;
const MIN_SCRUB_WIDTH: f64 = 0.05;

pub(super) struct TelemetryState {
    pub(super) palette: LuminousPalette,
    pub(super) mode: TelemetryMode,
    pub(super) live_stream: Signal<bool>,
    pub(super) sample_count: usize,
    pub(super) gpu_series: Vec<DataPoint>,
    pub(super) encode_series: Vec<DataPoint>,
    pub(super) prev_gpu_decimated: Vec<DataPoint>,
    pub(super) prev_encode_decimated: Vec<DataPoint>,
    pub(super) target_gpu_decimated: Vec<DataPoint>,
    pub(super) target_encode_decimated: Vec<DataPoint>,
    pub(super) mini_waveform: Vec<DataPoint>,
    pub(super) morph_motion: Option<Motion>,
    pub(super) scrub_start: f64,
    pub(super) scrub_width: f64,
    pub(super) dragging_scrubber: bool,
    pub(super) drag_anchor_offset: f64,
    pub(super) hover_ratio: Option<f64>,
    pub(super) stream_origin: Option<Duration>,
    pub(super) last_tick: Duration,
    pub(super) hud: TelemetryHudReadout,
    pub(super) root_node: Option<NodeId>,
    pub(super) canvas_node: Option<NodeId>,
    pub(super) scrubber_node: Option<NodeId>,
    pub(super) hud_frame_node: Option<NodeId>,
    pub(super) hud_gpu_node: Option<NodeId>,
    pub(super) hud_encode_node: Option<NodeId>,
}

impl TelemetryState {
    fn new(palette: LuminousPalette, live_stream: Signal<bool>, sample_count: usize) -> Self {
        let count = sample_count.max(16);
        let (gpu_series, encode_series) = generate_telemetry_series(TelemetryMode::Live, count);
        let (scrub_start, scrub_width) = (0.0, 0.25);
        let target_gpu_decimated =
            decimate_window(&gpu_series, scrub_start, scrub_width, CHART_DECIMATE_POINTS);
        let target_encode_decimated = decimate_window(
            &encode_series,
            scrub_start,
            scrub_width,
            CHART_DECIMATE_POINTS,
        );
        let mini_waveform = decimate_window(&gpu_series, 0.0, 1.0, SCRUBBER_DECIMATE_POINTS);
        Self {
            palette,
            mode: TelemetryMode::Live,
            live_stream,
            sample_count: count,
            gpu_series,
            encode_series,
            prev_gpu_decimated: target_gpu_decimated.clone(),
            prev_encode_decimated: target_encode_decimated.clone(),
            target_gpu_decimated,
            target_encode_decimated,
            mini_waveform,
            morph_motion: Motion::new(1.0).ok(),
            scrub_start,
            scrub_width,
            dragging_scrubber: false,
            drag_anchor_offset: 0.0,
            hover_ratio: None,
            stream_origin: None,
            last_tick: Duration::ZERO,
            hud: TelemetryHudReadout::default(),
            root_node: None,
            canvas_node: None,
            scrubber_node: None,
            hud_frame_node: None,
            hud_gpu_node: None,
            hud_encode_node: None,
        }
    }

    pub(super) fn recompute_window(&mut self) {
        self.target_gpu_decimated = decimate_window(
            &self.gpu_series,
            self.scrub_start,
            self.scrub_width,
            CHART_DECIMATE_POINTS,
        );
        self.target_encode_decimated = decimate_window(
            &self.encode_series,
            self.scrub_start,
            self.scrub_width,
            CHART_DECIMATE_POINTS,
        );
        self.prev_gpu_decimated
            .clone_from(&self.target_gpu_decimated);
        self.prev_encode_decimated
            .clone_from(&self.target_encode_decimated);
    }

    fn switch_mode(&mut self, mode: TelemetryMode, at: Duration, reduced: bool) {
        if self.mode == mode {
            return;
        }
        let now = at.max(self.last_tick);
        self.last_tick = now;
        let t = self
            .morph_motion
            .as_ref()
            .map_or(1.0, |m| m.sample(now).value);
        self.prev_gpu_decimated =
            blend_decimated(&self.prev_gpu_decimated, &self.target_gpu_decimated, t);
        self.prev_encode_decimated = blend_decimated(
            &self.prev_encode_decimated,
            &self.target_encode_decimated,
            t,
        );

        self.mode = mode;
        let (gpu, enc) = generate_telemetry_series(mode, self.sample_count);
        self.gpu_series = gpu;
        self.encode_series = enc;
        self.target_gpu_decimated = decimate_window(
            &self.gpu_series,
            self.scrub_start,
            self.scrub_width,
            CHART_DECIMATE_POINTS,
        );
        self.target_encode_decimated = decimate_window(
            &self.encode_series,
            self.scrub_start,
            self.scrub_width,
            CHART_DECIMATE_POINTS,
        );
        self.mini_waveform = decimate_window(&self.gpu_series, 0.0, 1.0, SCRUBBER_DECIMATE_POINTS);

        if reduced {
            self.morph_motion = Motion::new(1.0).ok();
        } else {
            let mut m = Motion::new(0.0).ok();
            if let Some(motion) = &mut m {
                let spec = MotionSpec::Timed {
                    duration: Duration::from_millis(MODE_MORPH_MS),
                    easing: Easing::EaseOut,
                };
                let _ = motion.retarget(1.0, spec, now);
            }
            self.morph_motion = m;
        }
    }
}

/// Handle controlling a mounted [`LuminousTelemetryChart`].
#[derive(Clone)]
#[must_use]
pub struct TelemetryChartHandle {
    state: Rc<RefCell<TelemetryState>>,
}

impl TelemetryChartHandle {
    /// Switches the active [`TelemetryMode`] with smooth vertex interpolation.
    ///
    /// # Errors
    /// Returns a tree error if the mounted nodes cannot be updated.
    pub fn set_mode(
        &self,
        tree: &mut UiTree,
        mode: TelemetryMode,
        at: Duration,
    ) -> Result<(), UiError> {
        let reduced = tree.reduced_motion();
        let root_id = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.switch_mode(mode, at, reduced);
            guard.root_node
        };
        paint_telemetry(tree, &self.state, at)?;
        if !reduced
            && let Some(root) = root_id
            && tree.contains(root)
        {
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Updates the visible normalized time window `(start, width)` and re-decimates via LTTB.
    ///
    /// # Errors
    /// Returns a tree error if the chart cannot be repainted.
    pub fn set_window(&self, tree: &mut UiTree, start: f64, width: f64) -> Result<(), UiError> {
        let at = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let clamped_w = width.clamp(MIN_SCRUB_WIDTH, 1.0);
            guard.scrub_width = clamped_w;
            guard.scrub_start = start.clamp(0.0, (1.0 - clamped_w).max(0.0));
            guard.recompute_window();
            guard.last_tick
        };
        paint_telemetry(tree, &self.state, at)
    }

    /// Enables or pauses the live streaming animation. When paused, vertex interpolation finishes
    /// and the chart settles to `0.0 FPS`.
    ///
    /// # Errors
    /// Returns a tree error if the animation driver cannot be woken.
    pub fn set_live_stream(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        let root_id = {
            let guard = self.state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
            let _ = guard.live_stream.set_if_changed(enabled);
            guard.root_node
        };
        if let Some(root) = root_id
            && tree.contains(root)
        {
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Returns the active telemetry workload mode.
    #[must_use]
    pub fn mode(&self) -> TelemetryMode {
        self.state.borrow().mode
    }

    /// Returns the active normalized scrubber window `(scrub_start, scrub_width)`.
    #[must_use]
    pub fn window(&self) -> (f64, f64) {
        let guard = self.state.borrow();
        (guard.scrub_start, guard.scrub_width)
    }

    /// Returns the total raw sample count in the ring buffer (default `100,000`).
    #[must_use]
    pub fn total_samples(&self) -> usize {
        self.state.borrow().gpu_series.len()
    }

    /// Returns the current LTTB-decimated point count rendered in the visible window.
    #[must_use]
    pub fn decimated_count(&self) -> usize {
        self.state.borrow().target_gpu_decimated.len()
    }

    /// Returns the latest floating `OpticalGlass` HUD readout values.
    pub fn hud_readout(&self) -> TelemetryHudReadout {
        self.state.borrow().hud
    }

    /// Returns the mounted main chart canvas node identity.
    #[must_use]
    pub fn canvas_node(&self) -> Option<NodeId> {
        self.state.borrow().canvas_node
    }

    /// Returns the mounted range scrubber node identity.
    #[must_use]
    pub fn scrubber_node(&self) -> Option<NodeId> {
        self.state.borrow().scrubber_node
    }
}

/// Interactive mini-waveform range scrubber track controlling `(scrub_start, scrub_width)`.
#[must_use]
pub struct RangeScrubber {
    state: Rc<RefCell<TelemetryState>>,
}

impl RangeScrubber {
    /// Creates a range scrubber coupled to a [`TelemetryChartHandle`].
    pub fn new(handle: &TelemetryChartHandle) -> Self {
        Self {
            state: Rc::clone(&handle.state),
        }
    }

    /// Builds the retained [`View`] for the draggable mini-waveform scrubber.
    pub fn view(self) -> View {
        let palette = self.state.borrow().palette;
        let mount_state = Rc::clone(&self.state);
        let pointer_state = Rc::clone(&self.state);

        node()
            .style(scrubber_style(palette))
            .semantics(NodeSemantics::new(
                SemanticRole::Slider,
                "Telemetry time range scrubber",
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_state.try_borrow_mut() {
                    guard.scrubber_node = Some(id);
                }
            })
            .on_pointer(move |event, tree, commands| {
                handle_scrubber_pointer(event, tree, commands, &pointer_state);
            })
    }
}

/// 100k-point LTTB streaming telemetry spline chart with gradient area fade, `8.33 ms`
/// budget reference line, pulsing 3-ring hover lock halo, floating `OpticalGlass` HUD,
/// and draggable [`RangeScrubber`].
#[must_use]
pub struct LuminousTelemetryChart {
    state: Rc<RefCell<TelemetryState>>,
}

impl LuminousTelemetryChart {
    /// Creates a 100,000-point telemetry chart bound to `live_stream`.
    pub fn new(palette: LuminousPalette, live_stream: Signal<bool>) -> Self {
        Self::with_sample_count(palette, live_stream, DEFAULT_SAMPLE_COUNT)
    }

    /// Creates a telemetry chart with a custom sample count (minimum `16`).
    pub fn with_sample_count(
        palette: LuminousPalette,
        live_stream: Signal<bool>,
        sample_count: usize,
    ) -> Self {
        Self {
            state: Rc::new(RefCell::new(TelemetryState::new(
                palette,
                live_stream,
                sample_count,
            ))),
        }
    }

    /// Returns a cloneable handle for switching modes, scrubbing, or inspecting readouts.
    pub fn handle(&self) -> TelemetryChartHandle {
        TelemetryChartHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.state.borrow().palette;
        let live_stream = self.state.borrow().live_stream;
        let handle = self.handle();

        let mount_root = Rc::clone(&self.state);
        let mount_canvas = Rc::clone(&self.state);
        let pointer_canvas = Rc::clone(&self.state);
        let driver_state = Rc::clone(&self.state);

        let canvas_view = node()
            .style(canvas_style(palette))
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                "GPU frame time telemetry chart",
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_canvas.try_borrow_mut() {
                    guard.canvas_node = Some(id);
                }
            })
            .on_pointer(move |event, tree, commands| {
                handle_canvas_pointer(event, tree, commands, &pointer_canvas);
            })
            .child(build_hud_overlay(&self.state, palette));

        node()
            .style(root_style(palette))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_root.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .on_binding(move |root_id, sender| {
                effect(move || {
                    let _ = live_stream.get()?;
                    sender
                        .wake_animation_driver(root_id)
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_animation_frame(move |tree, _root_id, at| {
                step_telemetry_driver(tree, at, &driver_state)
            })
            .child(canvas_view)
            .child(RangeScrubber::new(&handle).view())
    }
}

fn build_hud_overlay(state: &Rc<RefCell<TelemetryState>>, palette: LuminousPalette) -> View {
    let (f_state, g_state, e_state) = (Rc::clone(state), Rc::clone(state), Rc::clone(state));
    let mono = |color| luminous_text_style(LuminousTypeRole::MonoMeta, color);

    node()
        .style(hud_glass_style(palette))
        .child(
            text("Frame #0 · 120.0 Hz", mono(palette.text_primary)).on_mount(move |id| {
                if let Ok(mut guard) = f_state.try_borrow_mut() {
                    guard.hud_frame_node = Some(id);
                }
            }),
        )
        .child(
            text("GPU Frame 2.40 ms", mono(palette.iris)).on_mount(move |id| {
                if let Ok(mut guard) = g_state.try_borrow_mut() {
                    guard.hud_gpu_node = Some(id);
                }
            }),
        )
        .child(
            text("Scene Encode 0.92 ms", mono(palette.cyan)).on_mount(move |id| {
                if let Ok(mut guard) = e_state.try_borrow_mut() {
                    guard.hud_encode_node = Some(id);
                }
            }),
        )
        .child(text("Budget 8.33 ms", mono(palette.text_secondary)))
}
