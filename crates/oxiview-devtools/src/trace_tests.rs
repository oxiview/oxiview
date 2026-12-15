//! Golden structural tests for Chrome Trace Event JSON export.

use super::chrome_trace_json;
use oxiview_platform::WindowId;
use oxiview_reactive::{TriggerEvent, effect, memo, set_trigger_trace, signal, take_trigger_trace};
use oxiview_window::{FrameKind, FrameProfile, FrameStage, StageTiming};
use serde_json::{Value, json};
use std::time::Duration;

fn sample_frame(
    window_id: u64,
    frame_index: u64,
    frame_kind: FrameKind,
    frame_start_us: u64,
    stage_durs_us: [u64; 5],
) -> FrameProfile {
    let mut cursor = Duration::from_micros(frame_start_us);
    let stages = FrameStage::ALL
        .into_iter()
        .zip(stage_durs_us)
        .map(|(stage, dur_us)| {
            let start = cursor;
            let duration = Duration::from_micros(dur_us);
            cursor = cursor.saturating_add(duration);
            StageTiming {
                stage,
                start,
                duration,
            }
        })
        .collect::<Vec<_>>();

    let total_us: u64 = stage_durs_us.iter().sum();
    FrameProfile {
        window_id: WindowId::new(window_id),
        frame_index,
        frame_kind,
        frame_start: Duration::from_micros(frame_start_us),
        events: Duration::from_micros(stage_durs_us[0]),
        reactive_flush: Duration::from_micros(stage_durs_us[1]),
        layout: Duration::from_micros(stage_durs_us[2]),
        scene_paint: Duration::from_micros(stage_durs_us[3]),
        render_submit: Duration::from_micros(stage_durs_us[4]),
        total: Duration::from_micros(total_us),
        stages: [stages[0], stages[1], stages[2], stages[3], stages[4]],
    }
}

fn golden_frame_events() -> Vec<Value> {
    vec![
        json!({
            "name": "frame", "cat": "oxiview.frame", "ph": "X",
            "ts": 1000, "dur": 1050, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "frame_kind": "resize", "window_id": 7 }
        }),
        json!({
            "name": "events", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 1000, "dur": 100, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "stage": "events" }
        }),
        json!({
            "name": "reactive_flush", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 1100, "dur": 50, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "stage": "reactive_flush" }
        }),
        json!({
            "name": "layout", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 1150, "dur": 200, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "stage": "layout" }
        }),
        json!({
            "name": "scene_paint", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 1350, "dur": 300, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "stage": "scene_paint" }
        }),
        json!({
            "name": "render_submit", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 1650, "dur": 400, "pid": 1, "tid": 7,
            "args": { "frame_index": 0, "stage": "render_submit" }
        }),
        json!({
            "name": "frame", "cat": "oxiview.frame", "ph": "X",
            "ts": 17000, "dur": 260, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "frame_kind": "vsync", "window_id": 7 }
        }),
        json!({
            "name": "events", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 17000, "dur": 20, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "stage": "events" }
        }),
        json!({
            "name": "reactive_flush", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 17020, "dur": 10, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "stage": "reactive_flush" }
        }),
        json!({
            "name": "layout", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 17030, "dur": 0, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "stage": "layout" }
        }),
        json!({
            "name": "scene_paint", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 17030, "dur": 80, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "stage": "scene_paint" }
        }),
        json!({
            "name": "render_submit", "cat": "oxiview.frame.stage", "ph": "X",
            "ts": 17110, "dur": 150, "pid": 1, "tid": 7,
            "args": { "frame_index": 1, "stage": "render_submit" }
        }),
    ]
}

fn golden_trigger_events(triggers: &[TriggerEvent]) -> Vec<Value> {
    let signal_id = triggers[0].target.to_string();
    let memo_id = triggers[1].target.to_string();
    let effect_id = triggers[2].target.to_string();
    vec![
        json!({
            "name": "signal_write: count", "cat": "oxiview.reactive", "ph": "X",
            "ts": 1000 + triggers[0].sequence, "dur": 0, "pid": 1, "tid": 7,
            "args": {
                "sequence": triggers[0].sequence,
                "kind": "signal_write",
                "target": signal_id,
                "label": "count",
                "causes": []
            }
        }),
        json!({
            "name": "memo_run: doubled", "cat": "oxiview.reactive", "ph": "X",
            "ts": 1000 + triggers[1].sequence, "dur": 0, "pid": 1, "tid": 7,
            "args": {
                "sequence": triggers[1].sequence,
                "kind": "memo_run",
                "target": memo_id,
                "label": "doubled",
                "causes": [signal_id]
            }
        }),
        json!({
            "name": "effect_run: observer", "cat": "oxiview.reactive", "ph": "X",
            "ts": 1000 + triggers[2].sequence, "dur": 0, "pid": 1, "tid": 7,
            "args": {
                "sequence": triggers[2].sequence,
                "kind": "effect_run",
                "target": effect_id,
                "label": "observer",
                "causes": [signal_id]
            }
        }),
    ]
}

#[test]
fn chrome_trace_json_empty_inputs_produce_empty_trace_events() {
    let json_text = chrome_trace_json(&[], &[]);
    let parsed: Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed, json!({ "traceEvents": [] }));
}

#[test]
fn chrome_trace_json_matches_golden_structure_for_frames_and_triggers() {
    set_trigger_trace(Some(16)).unwrap();
    let count = signal(1_u32).unwrap();
    count.set_label("count").unwrap();
    let doubled = memo(move || Ok(count.get()? * 2)).unwrap();
    doubled.set_label("doubled").unwrap();
    let observed = effect(move || {
        let _ = doubled.get()?;
        Ok(())
    })
    .unwrap();
    observed.set_label("observer").unwrap();
    let _ = take_trigger_trace().unwrap();

    count.set(2).unwrap();
    let triggers = take_trigger_trace().unwrap();
    set_trigger_trace(None).unwrap();
    assert_eq!(triggers.len(), 3);

    let frames = vec![
        sample_frame(7, 0, FrameKind::Resize, 1_000, [100, 50, 200, 300, 400]),
        sample_frame(7, 1, FrameKind::Vsync, 17_000, [20, 10, 0, 80, 150]),
    ];

    let json_text = chrome_trace_json(&frames, &triggers);
    let parsed: Value = serde_json::from_str(&json_text).unwrap();

    let events = parsed["traceEvents"].as_array().unwrap();
    assert_eq!(events.len(), 2 * 6 + 3);
    for event in events {
        assert_eq!(event["ph"], "X");
        assert!(event["ts"].is_u64());
        assert!(event["dur"].is_u64());
        assert_eq!(event["pid"], 1);
        assert_eq!(event["tid"], 7);
        assert!(event["name"].is_string());
        assert!(event["cat"].is_string());
        assert!(event["args"].is_object());
    }

    let mut expected_events = golden_frame_events();
    expected_events.extend(golden_trigger_events(&triggers));
    assert_eq!(parsed, json!({ "traceEvents": expected_events }));
}
