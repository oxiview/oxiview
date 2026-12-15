//! Deterministic headless event replay driven through [`HeadlessControl`].
//!
//! Replaying the same [`EventRecording`] against the same application factory starts a fresh
//! [`HeadlessPlatform`] run and produces identical per-window [`SceneDigest`]s.

use crate::{
    AppRunOptions, AppWindow, Error, HeadlessControl, HeadlessOutput, HeadlessPlatform,
    run_headless_multi_window_with_options,
};
use oxiview_base::{Point, Size};
use oxiview_devtools::recording::{
    EventRecording, FORMAT_VERSION, RecordedEvent, RecordedEventEntry, RecordedWindow, SceneDigest,
};
use oxiview_platform::{
    EventLoopDispatcher, KeyCode, PhysicalSize, RequestId, SystemPreferences, WindowAttributes,
    WindowId,
};
use oxiview_platform_headless::{DriverError, KeyTransition, ScrollDelta};
use oxiview_window::Application;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

const REPLAY_RESIZE_TIMEOUT: Duration = Duration::from_secs(5);
const REPLAY_WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Options controlling headless event replay.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct ReplayOptions {
    /// When `true`, [`RecordedEvent::Unsupported`] entries are skipped and counted instead of
    /// rejecting the recording.
    pub allow_partial: bool,
    /// Application run options inherited by replayed windows.
    pub app_options: AppRunOptions,
}

impl ReplayOptions {
    /// Creates default replay options (`allow_partial: false`).
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets whether unsupported recorded events may be skipped instead of failing replay.
    pub const fn with_allow_partial(mut self, allow_partial: bool) -> Self {
        self.allow_partial = allow_partial;
        self
    }

    /// Sets the [`AppRunOptions`] inherited by replayed windows.
    pub fn with_app_options(mut self, app_options: AppRunOptions) -> Self {
        self.app_options = app_options;
        self
    }
}

/// Summary of a completed headless event replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayReport {
    /// Number of recorded events injected into the headless backend.
    pub events_applied: usize,
    /// Number of unsupported events skipped (non-zero only when `allow_partial` is enabled).
    pub unsupported: usize,
    /// Total presented frames across all replayed windows.
    pub frames: u64,
    /// Deterministic digest of each window's final rendered scene, keyed by recorded [`WindowId`].
    pub final_scene_digests: BTreeMap<WindowId, SceneDigest>,
}

/// Failures during headless event replay.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    /// Recording contains unsupported events and [`ReplayOptions::allow_partial`] is `false`.
    #[error("recording contains {count} unsupported event(s); enable allow_partial to skip them")]
    UnsupportedEvents {
        /// Number of unsupported events present in the recording.
        count: usize,
    },
    /// Recording metadata or event stream is invalid.
    #[error("invalid recording: {0}")]
    InvalidRecording(String),
    /// Headless driver failed while advancing virtual time or injecting an event.
    #[error("headless driver failed: {0}")]
    Driver(#[from] DriverError),
    /// Application runner failed during replay.
    #[error("application replay failed: {0}")]
    App(#[from] Error),
}

/// Replays `recording` headlessly with default [`ReplayOptions`] (`allow_partial: false`).
///
/// Each invocation starts a fresh [`HeadlessPlatform`] run and calls `app_factory` once per
/// recorded window on its assigned window thread.
///
/// # Errors
/// Returns [`ReplayError::UnsupportedEvents`] if the recording contains unsupported events,
/// [`ReplayError::InvalidRecording`] if metadata is invalid, or driver/application failures.
pub fn replay_headless<A, F>(
    recording: &EventRecording,
    app_factory: F,
) -> Result<ReplayReport, ReplayError>
where
    A: Application + 'static,
    F: FnMut(WindowId) -> Result<A, oxiview_window::Error> + Send + 'static,
{
    replay_headless_with_options(recording, ReplayOptions::default(), app_factory)
}

/// Replays `recording` headlessly with explicit [`ReplayOptions`].
///
/// # Errors
/// Returns [`ReplayError::UnsupportedEvents`] if the recording contains unsupported events
/// while `options.allow_partial` is `false`, [`ReplayError::InvalidRecording`] if metadata
/// is invalid, or driver/application failures.
pub fn replay_headless_with_options<A, F>(
    recording: &EventRecording,
    options: ReplayOptions,
    app_factory: F,
) -> Result<ReplayReport, ReplayError>
where
    A: Application + 'static,
    F: FnMut(WindowId) -> Result<A, oxiview_window::Error> + Send + 'static,
{
    validate_recording(recording, &options)?;
    let refresh_interval = Duration::from_micros(recording.refresh_interval_us);
    let initial_preferences: SystemPreferences = recording.windows[0].initial_preferences.into();
    let (platform, driver) =
        HeadlessPlatform::new_with_preferences(refresh_interval, initial_preferences)?;

    let app_windows = build_app_windows(&recording.windows, app_factory)?;
    let (ready_tx, ready_rx) =
        mpsc::channel::<(EventLoopDispatcher, Vec<(WindowId, HeadlessOutput)>)>();
    let mut replay_result: Result<ReplayReport, ReplayError> = Err(ReplayError::InvalidRecording(
        "replay driver did not run".into(),
    ));

    thread::scope(|scope| {
        let driver_handle = scope.spawn(move || {
            let (dispatcher, outputs) =
                ready_rx.recv_timeout(REPLAY_WAIT_TIMEOUT).map_err(|_| {
                    ReplayError::App(Error::Operation(
                        "timed out waiting for headless replay startup".into(),
                    ))
                })?;
            let result = drive_replay(&driver, recording, &outputs, initial_preferences);
            shutdown_replay(&dispatcher, &driver, &outputs);
            result
        });

        let run_result = run_headless_multi_window_with_options(
            platform,
            options.app_options,
            app_windows,
            move |context, outputs| {
                let dispatcher = context.dispatcher()?;
                let _ = ready_tx.send((dispatcher, outputs.to_vec()));
                Ok(())
            },
        );

        let driver_outcome = driver_handle.join().map_err(|_| {
            ReplayError::App(Error::Operation("replay driver thread panicked".into()))
        });

        replay_result = match (driver_outcome, run_result) {
            (Ok(Ok(report)), Ok(())) => Ok(report),
            (Ok(Err(error)), _) => Err(error),
            (Err(error), _) => Err(error),
            (Ok(Ok(_)), Err(error)) => Err(ReplayError::App(error)),
        };
    });

    replay_result
}

fn validate_recording(
    recording: &EventRecording,
    options: &ReplayOptions,
) -> Result<(), ReplayError> {
    if recording.format_version != FORMAT_VERSION {
        return Err(ReplayError::InvalidRecording(format!(
            "unsupported format version {} (expected {FORMAT_VERSION})",
            recording.format_version
        )));
    }
    if recording.windows.is_empty() {
        return Err(ReplayError::InvalidRecording(
            "recording contains no windows".into(),
        ));
    }
    if recording.refresh_interval_us == 0 {
        return Err(ReplayError::InvalidRecording(
            "refresh_interval_us must be nonzero".into(),
        ));
    }
    for window in &recording.windows {
        if !window.scale_factor.is_finite() || window.scale_factor <= 0.0 {
            return Err(ReplayError::InvalidRecording(format!(
                "window {} has invalid scale factor {}",
                window.id, window.scale_factor
            )));
        }
        if window.initial_size.width == 0 || window.initial_size.height == 0 {
            return Err(ReplayError::InvalidRecording(format!(
                "window {} has zero initial dimensions",
                window.id
            )));
        }
    }
    let unsupported = recording.unsupported_count();
    if unsupported > 0 && !options.allow_partial {
        return Err(ReplayError::UnsupportedEvents { count: unsupported });
    }
    Ok(())
}

fn build_app_windows<A, F>(
    windows: &[RecordedWindow],
    app_factory: F,
) -> Result<Vec<AppWindow>, ReplayError>
where
    A: Application + 'static,
    F: FnMut(WindowId) -> Result<A, oxiview_window::Error> + Send + 'static,
{
    let shared_factory = Arc::new(Mutex::new(app_factory));
    let mut app_windows = Vec::with_capacity(windows.len());
    for recorded in windows {
        let recorded_id = WindowId::new(recorded.id);
        let logical_width = f64::from(recorded.initial_size.width) / recorded.scale_factor;
        let logical_height = f64::from(recorded.initial_size.height) / recorded.scale_factor;
        let attrs = WindowAttributes {
            title: format!("Replay {}", recorded.id),
            logical_size: Size::new(logical_width, logical_height),
            resize_timeout: REPLAY_RESIZE_TIMEOUT,
        };
        let factory = Arc::clone(&shared_factory);
        app_windows.push(AppWindow::try_new(attrs, move |_context| {
            let mut guard = factory.lock().map_err(|_| {
                oxiview_window::Error::Application("replay factory lock poisoned".into())
            })?;
            (*guard)(recorded_id)
        }));
    }
    Ok(app_windows)
}

fn drive_replay(
    driver: &HeadlessControl,
    recording: &EventRecording,
    outputs: &[(WindowId, HeadlessOutput)],
    first_preferences: SystemPreferences,
) -> Result<ReplayReport, ReplayError> {
    if outputs.len() != recording.windows.len() {
        return Err(ReplayError::InvalidRecording(format!(
            "expected {} window(s), platform opened {}",
            recording.windows.len(),
            outputs.len()
        )));
    }

    let mut id_map = BTreeMap::new();
    for (recorded, (live_id, output)) in recording.windows.iter().zip(outputs.iter()) {
        let recorded_id = WindowId::new(recorded.id);
        wait_initial_window(driver, *live_id, output, recorded, first_preferences)?;
        id_map.insert(recorded_id, (*live_id, output.clone()));
    }

    let mut closed = BTreeSet::new();
    let mut session_map = BTreeMap::new();
    let mut current_time = Duration::ZERO;
    let mut events_applied = 0usize;
    let mut unsupported = 0usize;

    for entry in &recording.events {
        if matches!(entry.event, RecordedEvent::Unsupported { .. }) {
            unsupported = unsupported.saturating_add(1);
            continue;
        }
        let recorded_id = WindowId::new(entry.window_id);
        let Some((live_id, _)) = id_map.get(&recorded_id).cloned() else {
            return Err(ReplayError::InvalidRecording(format!(
                "event references unknown window id {}",
                entry.window_id
            )));
        };
        let event_time = Duration::from_micros(entry.timestamp_us);
        if event_time > current_time {
            driver.advance_to(event_time)?;
            current_time = event_time;
            settle_all_live(driver, &id_map, &mut closed)?;
        }
        if closed.contains(&live_id) {
            continue;
        }
        inject_event(
            driver,
            live_id,
            recorded_id,
            entry,
            event_time,
            &mut session_map,
        )?;
        events_applied = events_applied.saturating_add(1);
        settle_window(driver, live_id, &mut closed)?;
    }

    let end_time = Duration::from_micros(recording.duration_us);
    if end_time > current_time {
        driver.advance_to(end_time)?;
        settle_all_live(driver, &id_map, &mut closed)?;
    }

    collect_report(&id_map, events_applied, unsupported)
}

fn wait_initial_window(
    driver: &HeadlessControl,
    live_id: WindowId,
    output: &HeadlessOutput,
    recorded: &RecordedWindow,
    first_preferences: SystemPreferences,
) -> Result<(), ReplayError> {
    if output.wait_frame_timeout(0, REPLAY_WAIT_TIMEOUT)?.is_none() {
        return Err(ReplayError::App(Error::Operation(
            "timed out waiting for initial replay frame".into(),
        )));
    }
    driver.wait_until_idle(live_id)?;
    let initial_size: PhysicalSize = recorded.initial_size.into();
    if (recorded.scale_factor - 1.0).abs() > f64::EPSILON {
        let token = driver.resize(live_id, initial_size, recorded.scale_factor)?;
        driver.wait_resize(live_id, token)?;
        driver.wait_until_idle(live_id)?;
    }
    let recorded_prefs: SystemPreferences = recorded.initial_preferences.into();
    if recorded_prefs != first_preferences {
        driver.preferences_changed(live_id, recorded_prefs)?;
        driver.wait_until_idle(live_id)?;
    }
    Ok(())
}

fn inject_event(
    driver: &HeadlessControl,
    live_id: WindowId,
    recorded_id: WindowId,
    entry: &RecordedEventEntry,
    event_time: Duration,
    session_map: &mut BTreeMap<(WindowId, u64), u64>,
) -> Result<(), ReplayError> {
    if inject_input_event(driver, live_id, recorded_id, entry, event_time, session_map)? {
        return Ok(());
    }
    inject_window_or_service_event(driver, live_id, entry, event_time)
}

fn inject_input_event(
    driver: &HeadlessControl,
    live_id: WindowId,
    recorded_id: WindowId,
    entry: &RecordedEventEntry,
    event_time: Duration,
    session_map: &mut BTreeMap<(WindowId, u64), u64>,
) -> Result<bool, ReplayError> {
    match &entry.event {
        RecordedEvent::PointerMoved { x, y } => {
            driver.pointer_moved(live_id, Point::new(*x, *y), Some(event_time))?;
        }
        RecordedEvent::PointerButton {
            button,
            pressed,
            x,
            y,
        } => {
            driver.pointer_button(
                live_id,
                (*button).into(),
                *pressed,
                Point::new(*x, *y),
                Some(event_time),
            )?;
        }
        RecordedEvent::PointerLeft => {
            driver.pointer_left(live_id, Some(event_time))?;
        }
        RecordedEvent::PointerInterrupted => {
            driver.pointer_interrupted(live_id, Some(event_time))?;
        }
        RecordedEvent::Wheel {
            x,
            y,
            delta_x,
            delta_y,
        } => {
            driver.wheel(
                live_id,
                Point::new(*x, *y),
                *delta_x,
                *delta_y,
                Some(event_time),
            )?;
        }
        RecordedEvent::Scroll {
            x,
            y,
            delta_x,
            delta_y,
            phase,
        } => {
            driver.scroll(
                live_id,
                Point::new(*x, *y),
                ScrollDelta {
                    x: *delta_x,
                    y: *delta_y,
                },
                (*phase).into(),
                Some(event_time),
            )?;
        }
        RecordedEvent::Key {
            code,
            logical,
            modifiers,
            pressed,
            repeat,
        } => {
            let parsed_code = KeyCode::from_name(code).ok_or_else(|| {
                ReplayError::InvalidRecording(format!("unknown key code `{code}`"))
            })?;
            driver.key_transition(
                live_id,
                KeyTransition {
                    code: parsed_code,
                    logical: logical.to_platform(),
                    modifiers: (*modifiers).into(),
                    pressed: *pressed,
                    repeat: *repeat,
                    timestamp: Some(event_time),
                },
            )?;
        }
        RecordedEvent::TextInput {
            session,
            revision,
            sequence,
            edit,
        } => {
            let live_session =
                resolve_text_session(driver, live_id, recorded_id, *session, session_map)?;
            let event =
                edit.clone()
                    .into_platform_event(live_session, *revision, *sequence, event_time);
            driver.text_input(live_id, event)?;
        }
        RecordedEvent::EditAction { action } => {
            driver.edit_action(live_id, (*action).into())?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn inject_window_or_service_event(
    driver: &HeadlessControl,
    live_id: WindowId,
    entry: &RecordedEventEntry,
    event_time: Duration,
) -> Result<(), ReplayError> {
    match &entry.event {
        RecordedEvent::ActivationChanged { active } => {
            driver.activation_changed(live_id, *active, Some(event_time))?;
        }
        RecordedEvent::VisibilityChanged { visible } => {
            driver.visibility_changed(live_id, *visible, Some(event_time))?;
        }
        RecordedEvent::PreferencesChanged { preferences } => {
            driver.preferences_changed(live_id, (*preferences).into())?;
        }
        RecordedEvent::Resized {
            width,
            height,
            scale_factor,
        } => {
            let token = driver.resize(
                live_id,
                PhysicalSize {
                    width: *width,
                    height: *height,
                },
                *scale_factor,
            )?;
            driver.wait_resize(live_id, token)?;
        }
        RecordedEvent::Clipboard { request_id, result } => {
            let pending = driver.clipboard_requests(live_id)?;
            let target_id = pending
                .iter()
                .find(|req| req.id().0 == *request_id)
                .or_else(|| pending.first())
                .map_or(RequestId(*request_id), |req| req.id());
            driver.clipboard_reply(live_id, target_id, result.clone().into())?;
        }
        RecordedEvent::FilePanel { request_id, result } => {
            let pending = driver.file_panel_requests(live_id)?;
            let target_id = pending
                .iter()
                .find(|req| req.id.0 == *request_id)
                .or_else(|| pending.first())
                .map_or(RequestId(*request_id), |req| req.id);
            driver.file_panel_reply(live_id, target_id, result.clone().into())?;
        }
        RecordedEvent::RedrawRequested => {
            driver.request_redraw(live_id)?;
        }
        RecordedEvent::CloseRequested => {
            driver.request_user_close(live_id)?;
        }
        _ => {}
    }
    Ok(())
}

fn resolve_text_session(
    driver: &HeadlessControl,
    live_id: WindowId,
    recorded_id: WindowId,
    recorded_session: u64,
    session_map: &mut BTreeMap<(WindowId, u64), u64>,
) -> Result<u64, ReplayError> {
    if let Some(&mapped) = session_map.get(&(recorded_id, recorded_session)) {
        return Ok(mapped);
    }
    if let Some(snapshot) = driver.text_input_snapshot(live_id)? {
        let candidate = snapshot.session.0;
        let already_bound = session_map
            .iter()
            .any(|((win, _), &live)| *win == recorded_id && live == candidate);
        if !already_bound {
            session_map.insert((recorded_id, recorded_session), candidate);
            return Ok(candidate);
        }
    }
    Ok(recorded_session)
}

fn settle_window(
    driver: &HeadlessControl,
    live_id: WindowId,
    closed: &mut BTreeSet<WindowId>,
) -> Result<(), ReplayError> {
    if closed.contains(&live_id) {
        return Ok(());
    }
    match driver.wait_until_idle(live_id) {
        Ok(()) => Ok(()),
        Err(DriverError::Platform(oxiview_platform::Error::WindowDestroyed)) => {
            closed.insert(live_id);
            Ok(())
        }
        Err(error) => Err(ReplayError::Driver(error)),
    }
}

fn settle_all_live(
    driver: &HeadlessControl,
    id_map: &BTreeMap<WindowId, (WindowId, HeadlessOutput)>,
    closed: &mut BTreeSet<WindowId>,
) -> Result<(), ReplayError> {
    for &(live_id, _) in id_map.values() {
        settle_window(driver, live_id, closed)?;
    }
    Ok(())
}

fn collect_report(
    id_map: &BTreeMap<WindowId, (WindowId, HeadlessOutput)>,
    events_applied: usize,
    unsupported: usize,
) -> Result<ReplayReport, ReplayError> {
    let mut frames = 0u64;
    let mut final_scene_digests = BTreeMap::new();
    for (&recorded_id, (_, output)) in id_map {
        let snapshot = output.snapshot()?;
        frames = frames.saturating_add(snapshot.presents);
        if let Some(image) = snapshot.image.as_ref() {
            final_scene_digests.insert(recorded_id, SceneDigest::from_rgba_image(image));
        }
    }
    Ok(ReplayReport {
        events_applied,
        unsupported,
        frames,
        final_scene_digests,
    })
}

fn shutdown_replay(
    dispatcher: &EventLoopDispatcher,
    driver: &HeadlessControl,
    outputs: &[(WindowId, HeadlessOutput)],
) {
    let _ = dispatcher.try_dispatch(|context| {
        let _ = context.request_exit();
    });
    for &(live_id, _) in outputs {
        let _ = driver.request_user_close(live_id);
    }
}
