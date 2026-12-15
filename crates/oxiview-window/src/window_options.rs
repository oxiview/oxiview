//! Scoped application options on the window thread. Nested callbacks restore the
//! preceding options on exit, including when a callback unwinds.

use std::cell::Cell;

/// Options applied to a window's application and newly created UI trees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub struct WindowRunOptions {
    /// Whether new trees enable automatic interaction-state transitions. Defaults to true.
    pub state_transitions_enabled: bool,
    /// Initial display policy, applied on the window thread before the first event.
    pub frame_policy: oxiview_platform::FramePolicy,
    /// Optional bounded ring capacity for per-frame stage profiling. Off (`None`) by default.
    pub frame_profiling_capacity: Option<usize>,
    /// Whether managed windows start recording events immediately. Off (`false`) by default.
    pub event_recording_enabled: bool,
}

impl Default for WindowRunOptions {
    fn default() -> Self {
        Self {
            state_transitions_enabled: true,
            frame_policy: Default::default(),
            frame_profiling_capacity: None,
            event_recording_enabled: false,
        }
    }
}

thread_local! {
    // Bridge implicit tree construction during a window callback.
    static ACTIVE_OPTIONS: Cell<Option<WindowRunOptions>> = const { Cell::new(None) };
}

impl WindowRunOptions {
    /// Enables or disables initial per-frame stage profiling with a bounded ring capacity.
    pub const fn with_frame_profiling(mut self, capacity: Option<usize>) -> Self {
        self.frame_profiling_capacity = capacity;
        self
    }

    /// Enables or disables initial event recording for managed windows.
    pub const fn with_event_recording(mut self, enabled: bool) -> Self {
        self.event_recording_enabled = enabled;
        self
    }

    /// Returns the options active on this thread, or the defaults outside a window scope.
    pub fn active() -> Self {
        ACTIVE_OPTIONS.get().unwrap_or_default()
    }

    /// Runs `callback` with these options active and restores the previous value afterward.
    pub fn scope<T>(self, callback: impl FnOnce() -> T) -> T {
        let _restore = RestoreOptions(ACTIVE_OPTIONS.replace(Some(self)));
        callback()
    }
}

#[must_use]
struct RestoreOptions(Option<WindowRunOptions>);

impl Drop for RestoreOptions {
    fn drop(&mut self) {
        ACTIVE_OPTIONS.set(self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::WindowRunOptions;
    use std::panic::{catch_unwind, resume_unwind};

    #[test]
    fn nested_scopes_restore_options_after_return_and_unwind() {
        let enabled = WindowRunOptions::default();
        let disabled = WindowRunOptions {
            state_transitions_enabled: false,
            ..WindowRunOptions::default()
        };

        assert_eq!(WindowRunOptions::active(), enabled);
        disabled.scope(|| {
            assert_eq!(WindowRunOptions::active(), disabled);
            assert_eq!(enabled.scope(WindowRunOptions::active), enabled);
            assert_eq!(WindowRunOptions::active(), disabled);
            let result = catch_unwind(|| {
                enabled.scope(|| {
                    assert_eq!(WindowRunOptions::active(), enabled);
                    resume_unwind(Box::new(()));
                });
            });
            assert!(result.is_err());
            assert_eq!(WindowRunOptions::active(), disabled);
        });
        assert_eq!(WindowRunOptions::active(), enabled);
    }
}
