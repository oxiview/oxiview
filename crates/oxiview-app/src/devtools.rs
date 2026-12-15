//! Runtime Developer Tools wiring: options, cross-thread Inspector bridge, and window hosts.

mod inspector_host;
mod target;

pub(crate) use target::TargetDevtools;

#[cfg(test)]
#[path = "devtools/tests.rs"]
mod tests;

use oxiview_base::Size;
use oxiview_devtools::{
    inspector::{InspectorCommand, InspectorSnapshot},
    recording::EventRecording,
};
use oxiview_platform::{MenuItemId, WindowWaker};
use std::sync::{Arc, Mutex, atomic::AtomicBool, mpsc};

/// Reserved menu item identity for the framework's `Developer > Toggle Inspector` action.
pub const TOGGLE_INSPECTOR_MENU_ID: MenuItemId = MenuItemId(0x00DE_F701);

const DEFAULT_INSPECTOR_WIDTH: f64 = 960.0;
const DEFAULT_INSPECTOR_HEIGHT: f64 = 640.0;
const DEFAULT_PROFILING_CAPACITY: usize = 120;
const DEFAULT_TRIGGER_TRACE_CAPACITY: usize = 256;

/// Configuration for the opt-in in-process Developer Tools (`devtools` feature).
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct DevtoolsOptions {
    /// Whether the Inspector window opens automatically on initial target resize. Defaults to `false`.
    pub open_on_start: bool,
    /// Title of the Inspector window.
    pub inspector_title: String,
    /// Initial logical size of the Inspector window in logical points.
    pub inspector_size: Size,
    /// Bounded ring capacity used when profiling is toggled on from the Inspector.
    pub frame_profiling_capacity: usize,
    /// Bounded ring capacity used when reactive trigger tracing is toggled on from the Inspector.
    pub trigger_trace_capacity: usize,
}

impl DevtoolsOptions {
    /// Creates default Developer Tools options (Inspector closed until toggled via shortcut or menu).
    pub fn new() -> Self {
        Self {
            open_on_start: false,
            inspector_title: "oxiview Inspector".to_owned(),
            inspector_size: Size::new(DEFAULT_INSPECTOR_WIDTH, DEFAULT_INSPECTOR_HEIGHT),
            frame_profiling_capacity: DEFAULT_PROFILING_CAPACITY,
            trigger_trace_capacity: DEFAULT_TRIGGER_TRACE_CAPACITY,
        }
    }

    /// Controls whether the Inspector opens automatically when the target window first resizes.
    pub const fn with_open_on_start(mut self, open: bool) -> Self {
        self.open_on_start = open;
        self
    }

    /// Sets the Inspector window title.
    pub fn with_inspector_title(mut self, title: impl Into<String>) -> Self {
        self.inspector_title = title.into();
        self
    }

    /// Sets the initial logical size of the Inspector window in logical points.
    pub const fn with_inspector_size(mut self, size: Size) -> Self {
        self.inspector_size = size;
        self
    }

    /// Sets the frame profile ring capacity when profiling is enabled from the Inspector.
    pub const fn with_frame_profiling_capacity(mut self, capacity: usize) -> Self {
        self.frame_profiling_capacity = capacity;
        self
    }

    /// Sets the trigger trace ring capacity when tracing is enabled from the Inspector.
    pub const fn with_trigger_trace_capacity(mut self, capacity: usize) -> Self {
        self.trigger_trace_capacity = capacity;
        self
    }
}

impl Default for DevtoolsOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl Eq for DevtoolsOptions {}

pub(crate) struct TargetSession {
    pub(crate) snapshot_slot: Arc<Mutex<Option<InspectorSnapshot>>>,
    pub(crate) export_tx: mpsc::Sender<EventRecording>,
    pub(crate) command_rx: mpsc::Receiver<InspectorCommand>,
    pub(crate) inspector_waker: Arc<Mutex<Option<WindowWaker>>>,
    pub(crate) open: Arc<AtomicBool>,
    pub(crate) close: Arc<AtomicBool>,
}

pub(crate) struct InspectorEndpoint {
    pub(crate) snapshot_slot: Arc<Mutex<Option<InspectorSnapshot>>>,
    pub(crate) export_rx: mpsc::Receiver<EventRecording>,
    pub(crate) command_tx: mpsc::Sender<InspectorCommand>,
    pub(crate) inspector_waker: Arc<Mutex<Option<WindowWaker>>>,
    pub(crate) open: Arc<AtomicBool>,
    pub(crate) close: Arc<AtomicBool>,
    pub(crate) target_waker: WindowWaker,
}

pub(crate) fn create_bridge(target_waker: WindowWaker) -> (TargetSession, InspectorEndpoint) {
    let snapshot_slot = Arc::new(Mutex::new(None));
    let (export_tx, export_rx) = mpsc::channel();
    let (command_tx, command_rx) = mpsc::channel();
    let inspector_waker = Arc::new(Mutex::new(None));
    let open = Arc::new(AtomicBool::new(true));
    let close = Arc::new(AtomicBool::new(false));

    let target = TargetSession {
        snapshot_slot: Arc::clone(&snapshot_slot),
        export_tx,
        command_rx,
        inspector_waker: Arc::clone(&inspector_waker),
        open: Arc::clone(&open),
        close: Arc::clone(&close),
    };
    let inspector = InspectorEndpoint {
        snapshot_slot,
        export_rx,
        command_tx,
        inspector_waker,
        open,
        close,
        target_waker,
    };
    (target, inspector)
}
