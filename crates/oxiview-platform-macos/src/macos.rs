//! AppKit adapter entry points and cross-thread controls. Native state is owned
//! by the main thread, while window endpoints and control handles synchronize
//! operations through queues tied to the lifetime of each AppKit run.

mod app_loop;
mod child_responder;
mod child_views;
mod chrome;
mod content_view;
mod control;
mod desktop_services;
#[cfg(feature = "diagnostics")]
mod display_observation;
mod drag_source;
mod endpoint;
mod file_drop;
mod input_dispatch;
mod keyboard;
#[cfg(feature = "diagnostics")]
mod m10_compositing_probe;
#[cfg(feature = "diagnostics")]
mod m5_input_probe;
#[cfg(feature = "diagnostics")]
mod m6_input_probe;
#[cfg(feature = "diagnostics")]
mod m9_desktop_probe;
#[cfg(feature = "diagnostics")]
pub use m10_compositing_probe::diagnostic_m10_compositing_probe;
mod menu;
mod metal_frames;
mod native_window;
mod preferences;
mod presentation_probe;
mod resize;
mod run_source;
mod startup_ordering;
mod text_input;
mod text_state;
mod underlay;
mod utf16;
mod window_creation;
mod window_delegate;
mod window_placement;

pub use control::MacOsControl;
#[cfg(feature = "diagnostics")]
pub use display_observation::MetalDisplayUpdate;
#[cfg(feature = "diagnostics")]
pub use m5_input_probe::diagnostic_m5_input_probe;
#[cfg(feature = "diagnostics")]
pub use m6_input_probe::diagnostic_m6_input_probe;
#[cfg(feature = "diagnostics")]
pub use m9_desktop_probe::diagnostic_m9_desktop_probe;
pub use metal_frames::MetalTiming;

use app_loop::{RESIZE_DEPTH, find, natives, service};
use content_view::ContentView;
use endpoint::Shared;
use native_window::Native;
use oxiview_platform::{
    Capabilities, DesktopCapabilities, Error, FramePolicyKind, SystemPreference,
};
#[cfg(feature = "diagnostics")]
use resize::physical;
use std::time::Duration;

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {
    fn CACurrentMediaTime() -> f64;
}
// CACurrentMediaTime, NSEvent.timestamp, and CADisplayLink timestamps all use
// seconds of mach absolute uptime. Keep that origin (not process-relative time),
// so input capture timestamps require only seconds-to-Duration conversion.
fn native_time() -> Duration {
    // SAFETY: CACurrentMediaTime is a thread-safe, argument-free monotonic clock.
    seconds(unsafe { CACurrentMediaTime() })
}
fn seconds(value: f64) -> Duration {
    Duration::try_from_secs_f64(value).unwrap_or_default()
}
fn capabilities() -> Capabilities {
    use SystemPreference::*;
    Capabilities {
        frame_policies: vec![
            FramePolicyKind::OnDemand,
            FramePolicyKind::ContinuousWindow,
            FramePolicyKind::ContinuousLayer,
        ],
        native_surface: true,
        native_child_views: true,
        underlay_surface: true,
        system_preferences: vec![Appearance, AccentColor, IncreasedContrast, ReducedMotion],
        desktop: DesktopCapabilities::all(),
    }
}
fn failure(message: &str) -> Error {
    Error::OperationFailed(message.into())
}
fn boundary<T>(f: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(value) => value,
        // No callback state is resumed after an unexpected unwind.
        Err(_) => std::process::abort(),
    }
}

/// AppKit event-loop entry point. Construct anywhere; run on the process main thread.
#[derive(Default)]
pub struct MacOsPlatform {
    control: MacOsControl,
    options: PlatformOptions,
}

#[derive(Default)]
#[must_use]
struct PlatformOptions {
    drawables: DrawableMode,
    #[cfg(feature = "presentation-diagnostics")]
    diagnostics: Diagnostics,
}

#[derive(Default)]
struct DrawableMode {
    metal_drawables: bool,
    metal_telemetry: bool,
}

#[cfg(feature = "presentation-diagnostics")]
#[derive(Default)]
struct Diagnostics {
    #[cfg(feature = "presentation-diagnostics")]
    presentation_diagnostics: bool,
    #[cfg(feature = "diagnostics")]
    primary_display: bool,
}
impl MacOsPlatform {
    /// Uses update-supplied drawables for synchronized ordinary frames.
    #[must_use]
    pub fn with_metal_drawables(mut self) -> Self {
        self.options.drawables.metal_drawables = true;
        self
    }

    /// Buffers raw CAMetalDisplayLink times for a diagnostic reader.
    #[must_use]
    pub fn with_metal_timing(mut self) -> Self {
        self.options.drawables.metal_telemetry = true;
        self
    }

    /// Enables single-window drawable diagnostics and places the window on the
    /// primary display. Call before run, on any thread. Feature-gated, off by
    /// default even when compiled in.
    #[cfg(feature = "diagnostics")]
    #[must_use]
    pub fn with_diagnostics(mut self) -> Self {
        self.options.diagnostics.primary_display = true;
        self.with_presentation_diagnostics()
    }

    /// Buffers per-window Metal presentation callbacks during the normal native run.
    #[cfg(feature = "presentation-diagnostics")]
    #[must_use]
    pub fn with_presentation_diagnostics(mut self) -> Self {
        self.options.diagnostics.presentation_diagnostics = true;
        self
    }
    /// Gets an observation/control handle before entering the main-thread run.
    pub fn control(&self) -> MacOsControl {
        self.control.clone()
    }
}

#[cfg(test)]
mod macos_tests;
