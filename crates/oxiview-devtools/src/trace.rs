//! Chrome Trace Event JSON export for per-frame stage profiles and reactive trigger traces.
//!
//! Emits `{"traceEvents": [...]}` using complete (`"X"`) events in integer microseconds
//! compatible with Perfetto UI and `chrome://tracing`.

use oxiview_reactive::{TriggerEvent, TriggerKind};
use oxiview_window::{FrameKind, FrameProfile};
use serde::Serialize;
use std::time::Duration;

const TRACE_PID: u64 = 1;
const CAT_FRAME: &str = "oxiview.frame";
const CAT_STAGE: &str = "oxiview.frame.stage";
const CAT_REACTIVE: &str = "oxiview.reactive";
const PHASE_COMPLETE: &str = "X";

/// Serializes per-frame stage profiles and reactive trigger events into Chrome Trace Event
/// JSON (`{"traceEvents": [...]}`) compatible with Perfetto UI and `chrome://tracing`.
///
/// Timestamps (`ts`) and durations (`dur`) are integer microseconds on the backend monotonic
/// clock domain. Thread IDs (`tid`) equal each frame's window ID; process ID (`pid`) is fixed
/// at `1` so exports are deterministic across runs.
pub fn chrome_trace_json(frames: &[FrameProfile], trigger_trace: &[TriggerEvent]) -> String {
    let event_count = frames
        .len()
        .saturating_mul(6)
        .saturating_add(trigger_trace.len());
    let mut trace_events = Vec::with_capacity(event_count);

    for frame in frames {
        push_frame_events(&mut trace_events, frame);
    }

    let trigger_base_ts = frames
        .first()
        .map_or(0, |frame| duration_to_micros(frame.frame_start));
    let trigger_tid = frames.first().map_or(0, |frame| frame.window_id.as_u64());

    for event in trigger_trace {
        trace_events.push(build_trigger_event(event, trigger_base_ts, trigger_tid));
    }

    let document = ChromeTraceDocument { trace_events };
    serde_json::to_string(&document).unwrap_or_else(|_| "{\"traceEvents\":[]}".to_owned())
}

fn push_frame_events(events: &mut Vec<ChromeTraceEvent>, frame: &FrameProfile) {
    let tid = frame.window_id.as_u64();
    events.push(ChromeTraceEvent {
        name: "frame".to_owned(),
        cat: CAT_FRAME,
        ph: PHASE_COMPLETE,
        ts: duration_to_micros(frame.frame_start),
        dur: duration_to_micros(frame.total),
        pid: TRACE_PID,
        tid,
        args: TraceArgs::Frame {
            frame_index: frame.frame_index,
            frame_kind: frame_kind_str(frame.frame_kind),
            window_id: tid,
        },
    });

    for stage in &frame.stages {
        let stage_name = stage.stage.as_str();
        events.push(ChromeTraceEvent {
            name: stage_name.to_owned(),
            cat: CAT_STAGE,
            ph: PHASE_COMPLETE,
            ts: duration_to_micros(stage.start),
            dur: duration_to_micros(stage.duration),
            pid: TRACE_PID,
            tid,
            args: TraceArgs::Stage {
                frame_index: frame.frame_index,
                stage: stage_name,
            },
        });
    }
}

fn build_trigger_event(event: &TriggerEvent, base_ts: u64, tid: u64) -> ChromeTraceEvent {
    let kind = trigger_kind_str(event.kind);
    let name = match &event.label {
        Some(label) => format!("{kind}: {label}"),
        None => format!("{kind}: {}", event.target),
    };
    ChromeTraceEvent {
        name,
        cat: CAT_REACTIVE,
        ph: PHASE_COMPLETE,
        ts: base_ts.saturating_add(event.sequence),
        dur: 0,
        pid: TRACE_PID,
        tid,
        args: TraceArgs::Trigger {
            sequence: event.sequence,
            kind,
            target: event.target.to_string(),
            label: event.label.as_ref().map(|label| label.to_string()),
            causes: event.causes.iter().map(ToString::to_string).collect(),
        },
    }
}

fn duration_to_micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

const fn frame_kind_str(kind: FrameKind) -> &'static str {
    match kind {
        FrameKind::Vsync => "vsync",
        FrameKind::Resize => "resize",
    }
}

const fn trigger_kind_str(kind: TriggerKind) -> &'static str {
    match kind {
        TriggerKind::SignalWrite => "signal_write",
        TriggerKind::MemoRun => "memo_run",
        TriggerKind::EffectRun => "effect_run",
    }
}

#[derive(Serialize)]
struct ChromeTraceDocument {
    #[serde(rename = "traceEvents")]
    trace_events: Vec<ChromeTraceEvent>,
}

#[derive(Serialize)]
struct ChromeTraceEvent {
    name: String,
    cat: &'static str,
    ph: &'static str,
    ts: u64,
    dur: u64,
    pid: u64,
    tid: u64,
    args: TraceArgs,
}

#[derive(Serialize)]
#[serde(untagged)]
enum TraceArgs {
    Frame {
        frame_index: u64,
        frame_kind: &'static str,
        window_id: u64,
    },
    Stage {
        frame_index: u64,
        stage: &'static str,
    },
    Trigger {
        sequence: u64,
        kind: &'static str,
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        causes: Vec<String>,
    },
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod tests;
