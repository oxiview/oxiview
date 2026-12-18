//! Per-window event recorder hooked into `ManagedWindow::observe`.
//!
//! When disabled, [`EventRecorder::observe`] performs zero heap allocations while still
//! tracking whether the initial platform resize has already been observed.

use super::{
    DEFAULT_REFRESH_INTERVAL_US, EventRecording, FORMAT_VERSION, RecordedEvent, RecordedEventEntry,
    RecordedWindow,
    convert::{duration_to_micros, map_remaining_event},
};
use oxiview_platform::{PhysicalSize, SystemPreferences, WindowEvent, WindowId};
use std::time::Duration;

/// Captures [`WindowEvent`]s observed by a single window into an [`EventRecording`].
///
/// Thread-affine to the owning window thread. Can be started and stopped at runtime.
#[derive(Clone, Debug)]
pub struct EventRecorder {
    recording: bool,
    window_id: WindowId,
    initial_size: PhysicalSize,
    initial_scale: f64,
    initial_preferences: SystemPreferences,
    has_initial_resize: bool,
    refresh_interval_us: u64,
    duration_us: u64,
    events: Vec<RecordedEventEntry>,
    unsupported_count: u64,
}

impl EventRecorder {
    /// Creates an inactive recorder seeded with initial window metadata.
    pub fn new(
        window_id: WindowId,
        initial_size: PhysicalSize,
        initial_scale: f64,
        initial_preferences: SystemPreferences,
    ) -> Self {
        Self {
            recording: false,
            window_id,
            initial_size,
            initial_scale,
            initial_preferences,
            has_initial_resize: false,
            refresh_interval_us: DEFAULT_REFRESH_INTERVAL_US,
            duration_us: 0,
            events: Vec::new(),
            unsupported_count: 0,
        }
    }

    /// Creates an already-active recorder seeded with initial window metadata.
    pub fn started(
        window_id: WindowId,
        initial_size: PhysicalSize,
        initial_scale: f64,
        initial_preferences: SystemPreferences,
    ) -> Self {
        let mut recorder = Self::new(window_id, initial_size, initial_scale, initial_preferences);
        recorder.recording = true;
        recorder
    }

    /// Returns whether the recorder is currently capturing events.
    #[inline]
    pub const fn is_recording(&self) -> bool {
        self.recording
    }

    /// Updates the recorded window identity before or during capture.
    pub fn set_window_id(&mut self, window_id: WindowId) {
        self.window_id = window_id;
    }

    /// Updates the initial preferences snapshot if no events have been recorded yet.
    pub fn set_initial_preferences(&mut self, preferences: SystemPreferences) {
        if self.events.is_empty() {
            self.initial_preferences = preferences;
        }
    }

    /// Starts (or restarts) recording from the window's current state, discarding prior events.
    pub fn start(
        &mut self,
        window_id: WindowId,
        size: PhysicalSize,
        scale: f64,
        preferences: SystemPreferences,
    ) {
        self.window_id = window_id;
        self.initial_size = size;
        self.initial_scale = scale;
        self.initial_preferences = preferences;
        self.duration_us = 0;
        self.events.clear();
        self.unsupported_count = 0;
        self.recording = true;
    }

    /// Stops recording and returns the captured [`EventRecording`].
    pub fn stop(&mut self) -> EventRecording {
        self.recording = false;
        self.snapshot()
    }

    /// Clones the currently captured [`EventRecording`] without changing recording state.
    pub fn snapshot(&self) -> EventRecording {
        EventRecording {
            format_version: FORMAT_VERSION,
            refresh_interval_us: self.refresh_interval_us,
            duration_us: self.duration_us,
            windows: vec![RecordedWindow {
                id: self.window_id.as_u64(),
                initial_size: self.initial_size.into(),
                scale_factor: self.initial_scale,
                initial_preferences: self.initial_preferences.into(),
            }],
            events: self.events.clone(),
        }
    }

    /// Returns the number of events captured so far.
    #[inline]
    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// Returns the number of [`RecordedEvent::Unsupported`] events captured so far.
    #[inline]
    pub const fn unsupported_count(&self) -> u64 {
        self.unsupported_count
    }

    /// Observes one [`WindowEvent`] on the window thread.
    ///
    /// `fallback_now` is the monotonic backend clock timestamp used for events that do not
    /// carry their own capture timestamp (such as `Resized`, `Clipboard`, `FilePanel`,
    /// `PreferencesChanged`, and `CloseRequested`).
    pub fn observe(&mut self, event: &WindowEvent, fallback_now: Duration) {
        match event {
            // Pointer motion dominates long captures. Append its small payload
            // directly without materializing an intermediate input variant.
            WindowEvent::PointerMoved {
                position,
                timestamp,
            } => {
                if self.recording {
                    self.push(
                        duration_to_micros(*timestamp),
                        RecordedEvent::PointerMoved {
                            x: position.x(),
                            y: position.y(),
                        },
                    );
                }
            }
            WindowEvent::Resized {
                physical_size,
                scale_factor,
                refresh_interval,
                predicted_presentation_timestamp,
                ..
            } => {
                self.record_refresh_interval(*refresh_interval);
                if !self.has_initial_resize {
                    self.has_initial_resize = true;
                    if self.events.is_empty() {
                        self.initial_size = *physical_size;
                        self.initial_scale = *scale_factor;
                    }
                    if self.recording {
                        self.advance_duration(duration_to_micros(
                            *predicted_presentation_timestamp,
                        ));
                    }
                    return;
                }
                if !self.recording {
                    return;
                }
                self.advance_duration(duration_to_micros(*predicted_presentation_timestamp));
                self.push(
                    duration_to_micros(fallback_now),
                    RecordedEvent::Resized {
                        width: physical_size.width,
                        height: physical_size.height,
                        scale_factor: *scale_factor,
                    },
                );
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            } => {
                self.record_refresh_interval(*refresh_interval);
                if self.recording {
                    self.advance_duration(duration_to_micros(*predicted_presentation_timestamp));
                }
            }
            _ if self.recording => {
                if let Some((timestamp_us, recorded)) = map_remaining_event(event, fallback_now) {
                    self.push(timestamp_us, recorded);
                }
            }
            _ => {}
        }
    }

    fn push(&mut self, timestamp_us: u64, recorded: RecordedEvent) {
        self.advance_duration(timestamp_us);
        if matches!(recorded, RecordedEvent::Unsupported { .. }) {
            self.unsupported_count = self.unsupported_count.saturating_add(1);
        }
        self.events.push(RecordedEventEntry {
            window_id: self.window_id.as_u64(),
            timestamp_us,
            event: recorded,
        });
    }

    fn record_refresh_interval(&mut self, interval: Duration) {
        let micros = duration_to_micros(interval);
        if micros > 0 {
            self.refresh_interval_us = micros;
        }
    }

    fn advance_duration(&mut self, timestamp_us: u64) {
        if timestamp_us > self.duration_us {
            self.duration_us = timestamp_us;
        }
    }
}
