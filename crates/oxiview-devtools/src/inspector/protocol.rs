//! Plain-data snapshot and command protocol between a target window and the Inspector window.
//!
//! Every type here is `Send + Sync` with no retained tree or reactive runtime references.

use oxiview_core::{InspectHighlight, InspectSnapshot, NodeId};
use oxiview_platform::WindowId;
use oxiview_reactive::{GraphSnapshot, TriggerEvent};
use oxiview_window::FrameProfile;

/// Top-level tab shown in the Inspector window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InspectorTab {
    /// Retained UI tree, search filter, properties table, box model, and element picker.
    #[default]
    Elements,
    /// Reactive dependency graph DAG, selected-node details, and trigger trace.
    Signals,
    /// Per-frame stage flamegraph, stage breakdown, and Chrome trace export.
    Performance,
    /// Deterministic event recorder controls and `.oxirec.json` export.
    Recording,
}

/// Plain-data snapshot pushed from a target window thread to the Inspector window thread.
///
/// Captures committed UI tree state, reactive dependency graph, recent trigger events,
/// per-frame stage profiles, and active devtools flags.
#[derive(Clone, Debug, PartialEq)]
pub struct InspectorSnapshot {
    /// Target window identity being inspected.
    pub target_window: WindowId,
    /// Committed UI tree snapshot in paint order.
    pub ui: InspectSnapshot,
    /// Thread-local reactive dependency graph snapshot.
    pub graph: GraphSnapshot,
    /// Bounded recent reactive trigger events.
    pub trigger_trace: Vec<TriggerEvent>,
    /// Bounded recent per-frame stage profiles.
    pub frame_profiles: Vec<FrameProfile>,
    /// Whether live event recording is currently active on the target window.
    pub recording_active: bool,
    /// Number of events currently buffered by the target window's recorder.
    pub recorded_events: usize,
    /// Whether per-frame stage profiling is currently active on the target window.
    pub profiling_active: bool,
    /// Active trigger trace ring capacity (`None` when trigger tracing is disabled).
    pub trigger_trace_capacity: Option<usize>,
    /// Whether click-to-pick mode is active on the target window.
    pub pick_mode: bool,
    /// Currently selected node in the target UI tree, if any.
    pub selected_node: Option<NodeId>,
}

impl InspectorSnapshot {
    /// Creates an empty snapshot for `target_window` before the first live push arrives.
    #[must_use]
    pub fn empty(target_window: WindowId) -> Self {
        Self {
            target_window,
            ui: InspectSnapshot::default(),
            graph: GraphSnapshot {
                scopes: Vec::new(),
                signals: Vec::new(),
                computations: Vec::new(),
            },
            trigger_trace: Vec::new(),
            frame_profiles: Vec::new(),
            recording_active: false,
            recorded_events: 0,
            profiling_active: false,
            trigger_trace_capacity: None,
            pick_mode: false,
            selected_node: None,
        }
    }
}

/// Command sent from the Inspector window thread back to the target window thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InspectorCommand {
    /// Sets or clears the top-most box-model highlight overlay on the target tree.
    Highlight(Option<InspectHighlight>),
    /// Enables or disables click-to-pick mode on the target window.
    SetPickMode(bool),
    /// Enables or disables per-frame stage profiling on the target window.
    SetProfiling(bool),
    /// Enables (`Some(capacity)`) or disables (`None`) reactive trigger tracing.
    SetTriggerTrace(Option<usize>),
    /// Starts (`true`) or stops (`false`) live event recording on the target window.
    SetRecording(bool),
    /// Requests the target window to send its captured `.oxirec.json` recording for export.
    RequestRecordingExport,
    /// Requests an immediate read-only snapshot push from the target window.
    RequestSnapshot,
}
