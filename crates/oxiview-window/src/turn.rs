//! Executes one window thread's input, resize, and presentation pipeline. Only
//! successful submissions clear dirty work and acknowledge the pending resize.

use crate::{
    Application, Error, FrameKind, FrameStage, FrameSubmission, FrameTiming, PresentationOutcome,
    Presenter, Scheduler, WindowRunOptions, window_runtime,
};
use oxiview_platform::{
    PhysicalSize, PlatformCommand, ResizeToken, WindowEndpoint, WindowEvent, WindowId, WindowWaker,
};
use std::{task::Poll, time::Duration};

pub(super) struct Turn<'a> {
    pub(super) endpoint: &'a mut dyn WindowEndpoint,
    pub(super) application: &'a mut dyn Application,
    pub(super) presenter: &'a mut dyn Presenter,
    pub(super) runtime: &'a window_runtime::WindowRuntime,
    pub(super) waker: &'a WindowWaker,
}

#[cfg(test)]
pub(super) fn window_loop(
    endpoint: &mut dyn WindowEndpoint,
    application: &mut impl Application,
    presenter: &mut impl Presenter,
) -> Result<(), Error> {
    let runtime = window_runtime::WindowRuntime::new(endpoint.waker(), Default::default())?;
    runtime.configure_profiling(endpoint.clock(), None);
    let waker = endpoint.waker();
    runtime.enter(|| {
        let mut state = WindowLoop::new(endpoint, application, &runtime)?;
        runtime.finish(state.run_blocking(
            &mut Turn {
                endpoint,
                application,
                presenter,
                runtime: &runtime,
                waker: &waker,
            },
            WindowRunOptions::default(),
        ))
    })
}

pub(super) struct WindowLoop {
    id: WindowId,
    scheduler: Scheduler,
    size: PhysicalSize,
    scale: f64,
    has_native_views: bool,
    underlay: crate::underlay::WindowUnderlay,
    pending_resize: Option<ResizeToken>,
    waiting_frame: Option<FrameTiming>,
    closing: bool,
}

impl WindowLoop {
    pub(super) fn new(
        endpoint: &mut dyn WindowEndpoint,
        application: &mut dyn Application,
        runtime: &window_runtime::WindowRuntime,
    ) -> Result<Self, Error> {
        let mut scheduler = runtime.scheduler();
        runtime.set_window_id(endpoint.id());
        let size = PhysicalSize {
            width: 0,
            height: 0,
        };
        scheduler.resize(size);
        if endpoint.capabilities().desktop.pointer_cursor {
            runtime.enable_pointer_cursor();
        }
        application.initialize_preferences(endpoint.preferences())?;
        runtime.poll_ready()?;
        let closing = flush_platform(endpoint, application, runtime, false)?;
        Ok(Self {
            id: endpoint.id(),
            scheduler,
            size,
            scale: 1.0,
            has_native_views: false,
            underlay: Default::default(),
            pending_resize: None,
            waiting_frame: None,
            closing,
        })
    }

    pub(super) fn schedule(
        &mut self,
        endpoint: &mut dyn WindowEndpoint,
        runtime: &window_runtime::WindowRuntime,
    ) -> Result<Option<Duration>, Error> {
        if !self.closing {
            self.sync_policy(endpoint)?;
        }
        let output = self.scheduler.schedule_if_available(
            self.waiting_frame.is_none() && !self.closing,
            runtime.refresh_frame_demand().needs_frame(),
        );
        if output.request_frame {
            match endpoint.request_frame() {
                Err(oxiview_platform::Error::WindowDestroyed) => {
                    self.closing = true;
                    self.scheduler.cancel_timed_request();
                    return Ok(None);
                }
                result => result?,
            }
        }
        Ok(output.deadline)
    }

    fn sync_policy(&mut self, endpoint: &mut dyn WindowEndpoint) -> Result<(), Error> {
        self.scheduler.sync_policy(endpoint)?;
        if self.waiting_frame.is_some() && !self.scheduler.wants_paint() {
            // A pending drawable for an automatic frame can become ready after the clock stops.
            self.waiting_frame = None;
        }
        Ok(())
    }

    pub(super) fn deadline_reached(&mut self, deadline: Duration) {
        self.scheduler.deadline_reached(deadline);
    }

    pub(super) fn run_blocking(
        &mut self,
        turn: &mut Turn<'_>,
        options: WindowRunOptions,
    ) -> Result<(), Error> {
        loop {
            let deadline = self.schedule(turn.endpoint, turn.runtime)?;
            let event = if let Some(deadline) = deadline {
                match turn.endpoint.wait_event_until(deadline)? {
                    Some(event) => event,
                    None => {
                        self.scheduler.deadline_reached(deadline);
                        continue;
                    }
                }
            } else {
                turn.endpoint.wait_event()?
            };
            if !options.scope(|| self.event(turn, event))? {
                return Ok(());
            }
            // The endpoint returns queued events before an expired deadline.
            // Match shared turns so continuous input cannot starve a timed frame.
            if let Some(at) = deadline.filter(|at| turn.endpoint.now() >= *at) {
                self.scheduler.deadline_reached(at);
            }
        }
    }

    pub(super) fn event(&mut self, turn: &mut Turn<'_>, event: WindowEvent) -> Result<bool, Error> {
        let _turn = tracing::debug_span!("window.turn", window_id = self.id.as_u64()).entered();
        if event == WindowEvent::Destroyed {
            turn.application
                .event(&event, &mut self.scheduler, turn.waker)?;
            return Ok(false);
        }
        if self.closing {
            return Ok(true);
        }

        self.dispatch_event(turn, &event)?;
        let close_requested =
            event == WindowEvent::CloseRequested && turn.application.should_close();
        if flush_platform(
            turn.endpoint,
            turn.application,
            turn.runtime,
            close_requested,
        )? {
            self.waiting_frame = None;
            self.begin_close();
            return Ok(true);
        }

        self.sync_policy(turn.endpoint)?;
        if self.paint_for_event(turn, event)?
            && flush_platform(turn.endpoint, turn.application, turn.runtime, false)?
        {
            self.begin_close();
        }
        Ok(true)
    }

    fn begin_close(&mut self) {
        self.closing = true;
        self.scheduler.cancel_timed_request();
    }

    fn dispatch_event(&mut self, turn: &mut Turn<'_>, event: &WindowEvent) -> Result<(), Error> {
        let profiling = turn.runtime.is_profiling_enabled();
        turn.runtime.observe_pointer(event);
        if *event == WindowEvent::Wake {
            // Bindings must be ready for application Wake handling and its UI flush.
            let start = profiling.then(|| turn.endpoint.now());
            turn.runtime.poll_ready()?;
            if let Some(start) = start {
                let end = turn.endpoint.now();
                turn.runtime.record_stage(
                    FrameStage::ReactiveFlush,
                    start,
                    end.saturating_sub(start),
                );
            }
            if self.underlay.fallback_changed() {
                self.scheduler.invalidate();
            }
        }
        match event {
            WindowEvent::RedrawRequested => self.scheduler.redraw(),
            WindowEvent::ScaleFactorChanged { scale_factor } => self.scale = *scale_factor,
            _ => {}
        }
        if *event != WindowEvent::PresentationReady {
            let start = profiling.then(|| turn.endpoint.now());
            turn.application
                .event(event, &mut self.scheduler, turn.waker)?;
            if let Some(start) = start {
                let end = turn.endpoint.now();
                turn.runtime.record_events(end.saturating_sub(start));
            }
        }
        let demand = turn.runtime.refresh_frame_demand();
        if demand.needs_paint
            || (matches!(event, WindowEvent::Frame { .. }) && demand.needs_frame())
        {
            // Retain the work even if painting settles the motion and presentation skips.
            self.scheduler.invalidate();
        }
        if let Some(timestamp) = input_timestamp(event) {
            self.scheduler.input(timestamp);
        }
        Ok(())
    }

    fn paint_for_event(&mut self, turn: &mut Turn<'_>, event: WindowEvent) -> Result<bool, Error> {
        match event {
            WindowEvent::Resized {
                display_sync,
                physical_size,
                scale_factor,
                token,
                predicted_presentation_timestamp,
                refresh_interval,
            } => self.resize(
                turn,
                ResizeFrame {
                    display_sync,
                    size: physical_size,
                    scale: scale_factor,
                    token,
                    timing: FrameTiming {
                        predicted_presentation_timestamp,
                        refresh_interval,
                        kind: FrameKind::Resize,
                    },
                },
            ),
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            } if self.scheduler.frame() => {
                self.waiting_frame = Some(FrameTiming {
                    predicted_presentation_timestamp,
                    refresh_interval,
                    kind: FrameKind::Vsync,
                });
                self.paint_waiting(turn, FrameAttempt::New)
            }
            WindowEvent::PresentationReady | WindowEvent::Wake => {
                self.paint_waiting(turn, FrameAttempt::Resumed)
            }
            _ => Ok(false),
        }
    }

    fn resize(&mut self, turn: &mut Turn<'_>, resize: ResizeFrame) -> Result<bool, Error> {
        let _span = tracing::debug_span!("window.resize", window_id = self.id.as_u64()).entered();
        // Configure retires the old acquisition before changing the surface.
        self.waiting_frame = None;
        self.size = resize.size;
        self.scale = resize.scale;
        turn.presenter
            .configure(self.size, self.scale, resize.display_sync)?;
        self.pending_resize = Some(resize.token);
        let painted = self.scheduler.resize(self.size);
        if !painted {
            if self.has_native_views {
                turn.endpoint.set_native_child_views(&Default::default())?;
                self.has_native_views = false;
            }
            self.underlay.sync(turn.endpoint, None)?;
        }
        // Zero size suspends without requiring a drawable.
        if !painted || self.produce(turn, resize.timing)? == PresentationOutcome::Presented {
            acknowledge_pending(turn.endpoint, &mut self.pending_resize)?;
        }
        Ok(painted)
    }

    fn paint_waiting(&mut self, turn: &mut Turn<'_>, attempt: FrameAttempt) -> Result<bool, Error> {
        let Some(timing) = self.waiting_frame else {
            return Ok(false);
        };
        let Poll::Ready(accepted) = turn.presenter.prepare_frame_for(turn.waker, timing)? else {
            return Ok(false);
        };
        self.waiting_frame = None;
        if !accepted {
            return Ok(false);
        }
        if matches!(attempt, FrameAttempt::Resumed)
            && !timing.refresh_interval.is_zero()
            && turn
                .endpoint
                .now()
                .saturating_sub(timing.predicted_presentation_timestamp)
                >= timing.refresh_interval
        {
            // A drawable delayed past an entire interval can serve the next slot.
            // Preserve the invalidation and original input time.
            return Ok(false);
        }
        if self.produce(turn, timing)? == PresentationOutcome::Presented {
            acknowledge_pending(turn.endpoint, &mut self.pending_resize)?;
        }
        Ok(true)
    }

    fn produce(
        &mut self,
        turn: &mut Turn<'_>,
        timing: FrameTiming,
    ) -> Result<PresentationOutcome, Error> {
        let profiling = turn.runtime.is_profiling_enabled();
        let frame_start = profiling.then(|| {
            let start = turn.endpoint.now();
            turn.runtime.begin_frame_profile(start);
            start
        });
        let outcome = produce_frame(
            |scene| {
                let submit_start = frame_start.map(|start| {
                    let paint_end = turn.endpoint.now();
                    turn.runtime
                        .finish_paint_fallback(start, paint_end.saturating_sub(start));
                    paint_end
                });
                self.underlay.sync(turn.endpoint, scene.underlay.as_ref())?;
                if self.has_native_views || !scene.native_views.placements.is_empty() {
                    turn.endpoint.set_native_child_views(&scene.native_views)?;
                    self.has_native_views = !scene.native_views.placements.is_empty();
                }
                let outcome = turn.presenter.present(scene)?;
                if outcome == PresentationOutcome::Presented
                    && let Some(underlay) = &scene.underlay
                {
                    // A skipped UI frame must not advance the native producer to uncommitted geometry.
                    underlay.publish_extent();
                }
                let presented_now =
                    (outcome == PresentationOutcome::Presented).then(|| turn.endpoint.now());
                if let Some(submit_start) = submit_start {
                    if let Some(submit_end) = presented_now {
                        turn.runtime.record_stage(
                            FrameStage::RenderSubmit,
                            submit_start,
                            submit_end.saturating_sub(submit_start),
                        );
                        turn.runtime
                            .finish_frame_profile(self.id, timing.kind, submit_end);
                    } else {
                        turn.runtime.abort_frame_profile();
                    }
                }
                Ok((outcome, presented_now))
            },
            turn.application,
            &mut self.scheduler,
            Frame {
                window_id: self.id,
                timing,
                size: self.size,
                scale: self.scale,
            },
        );
        if outcome.is_err() && frame_start.is_some() {
            turn.runtime.abort_frame_profile();
        }
        outcome
    }
}

enum FrameAttempt {
    New,
    Resumed,
}

struct ResizeFrame {
    display_sync: bool,
    size: PhysicalSize,
    scale: f64,
    token: ResizeToken,
    timing: FrameTiming,
}

fn input_timestamp(event: &WindowEvent) -> Option<Duration> {
    match event {
        WindowEvent::PointerMoved { timestamp, .. }
        | WindowEvent::PointerButton { timestamp, .. }
        | WindowEvent::PointerLeft { timestamp }
        | WindowEvent::Wheel { timestamp, .. }
        | WindowEvent::Scroll { timestamp, .. }
        | WindowEvent::ActivationChanged { timestamp, .. }
        | WindowEvent::VisibilityChanged { timestamp, .. }
        | WindowEvent::PointerInterrupted { timestamp }
        | WindowEvent::Key { timestamp, .. } => Some(*timestamp),
        WindowEvent::TextInput(input) => Some(input.timestamp),
        _ => None,
    }
}

fn flush_platform(
    endpoint: &mut dyn WindowEndpoint,
    application: &mut dyn Application,
    runtime: &window_runtime::WindowRuntime,
    mut close: bool,
) -> Result<bool, Error> {
    let mut commands = Vec::new();
    application.flush_platform(&mut commands)?;
    if let Some(index) = commands
        .iter()
        .position(|command| matches!(command, PlatformCommand::Close))
    {
        commands.truncate(index);
        close = true;
    }
    commands.extend(runtime.take_cursor_command(close));
    match endpoint.flush_platform(commands) {
        Err(oxiview_platform::Error::WindowDestroyed) => return Ok(true),
        result => result?,
    }
    if close {
        endpoint.request_close()?;
    }
    Ok(close)
}
fn acknowledge_pending(
    endpoint: &mut dyn WindowEndpoint,
    pending: &mut Option<ResizeToken>,
) -> Result<(), Error> {
    if let Some(token) = pending.take() {
        match endpoint.acknowledge_resize(token) {
            Err(oxiview_platform::Error::InvalidResizeToken) => {
                tracing::warn!(?token, "resize token expired before acknowledgement");
            }
            result => result?,
        }
    }
    Ok(())
}
pub(super) struct Frame {
    pub(super) window_id: WindowId,
    pub(super) timing: FrameTiming,
    pub(super) size: PhysicalSize,
    pub(super) scale: f64,
}

#[cfg(test)]
pub(super) fn produce(
    now: impl FnOnce() -> Duration,
    application: &mut dyn Application,
    presenter: &mut dyn Presenter,
    scheduler: &mut Scheduler,
    frame: Frame,
) -> Result<PresentationOutcome, Error> {
    produce_frame(
        |scene| {
            let outcome = presenter.present(scene)?;
            Ok((
                outcome,
                (outcome == PresentationOutcome::Presented).then(now),
            ))
        },
        application,
        scheduler,
        frame,
    )
}

fn produce_frame(
    submit: impl FnOnce(&crate::PaintedScene) -> Result<(PresentationOutcome, Option<Duration>), Error>,
    application: &mut dyn Application,
    scheduler: &mut Scheduler,
    frame: Frame,
) -> Result<PresentationOutcome, Error> {
    let Frame {
        window_id,
        timing,
        size,
        scale,
    } = frame;
    let window_id = window_id.as_u64();
    let _frame = tracing::debug_span!("window.frame", window_id).entered();
    let scene = window_runtime::with_frame_timing(timing, scheduler.frame_policy(), || {
        application.paint(timing, size, scale)
    })?;
    let present = tracing::debug_span!(
        "window.present",
        window_id,
        present_outcome = tracing::field::Empty
    );
    let (outcome, submission_timestamp) = present.in_scope(|| submit(&scene))?;
    present.record(
        "present_outcome",
        match outcome {
            PresentationOutcome::Presented => "presented",
            PresentationOutcome::Skipped => "skipped",
        },
    );
    if let Some(submission_timestamp) = submission_timestamp {
        let latency = scheduler.produced(timing, submission_timestamp);
        application.frame_submitted(FrameSubmission {
            timing,
            submission_timestamp,
            latency,
        });
    }
    Ok(outcome)
}
