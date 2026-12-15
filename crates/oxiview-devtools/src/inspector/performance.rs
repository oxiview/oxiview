//! Performance tab: per-frame stage flamegraph, stage breakdown, and Chrome trace export.

use super::{
    InspectorCommand, InspectorSnapshot,
    elements::{reactive_err, reactive_inline, reactive_view},
    theme::{
        badge, card, clip_pane, column, flex_fill, padding_all, row, tabular_text, toolbar, ui_text,
    },
    view::InspectorCallbacks,
};
use crate::trace::chrome_trace_json;
use oxiview_core::{TextStyle, UiError, View, component};
use oxiview_reactive::{Signal, untrack};
use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, StylePatch, linear::TypeRole};
use oxiview_widgets::{Button, ScrollArea};
use oxiview_widgets_extra::devtools::{FlameSpan, FlameTrace, Flamegraph};
use oxiview_window::FrameProfile;
use std::time::Duration;

pub(super) fn performance_tab(
    snapshot: Signal<InspectorSnapshot>,
    appearance: Signal<AppearanceMode>,
    export_status: Signal<Option<String>>,
    callbacks: InspectorCallbacks,
) -> View {
    component(move || {
        let bar = performance_toolbar(snapshot, export_status, callbacks.clone());
        let body = performance_body(snapshot, appearance);
        Ok(flex_fill(column(0.0).child(bar).child(flex_fill(body))))
    })
}

fn performance_toolbar(
    snapshot: Signal<InspectorSnapshot>,
    export_status: Signal<Option<String>>,
    callbacks: InspectorCallbacks,
) -> View {
    let toggle = reactive_inline({
        let cb = callbacks.clone();
        move || {
            let active = snapshot.get().map_err(reactive_err)?.profiling_active;
            let cb = cb.clone();
            if active {
                Ok(Button::default().primary_view(
                    "Stop Profiling",
                    TextStyle::default(),
                    move || {
                        cb.send_command(InspectorCommand::SetProfiling(false));
                    },
                ))
            } else {
                Ok(
                    Button::default().view("Start Profiling", TextStyle::default(), move || {
                        cb.send_command(InspectorCommand::SetProfiling(true));
                    }),
                )
            }
        }
    });

    let export_btn = Button::default().view("Export Trace", TextStyle::default(), move || {
        if let Ok(snap) = untrack(|| snapshot.get()) {
            let json = chrome_trace_json(&snap.frame_profiles, &snap.trigger_trace);
            callbacks.export_trace(json);
        }
    });

    let metrics = reactive_inline(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let status = export_status.get().map_err(reactive_err)?;
        let last_ms = snap
            .frame_profiles
            .last()
            .map_or(0.0, |f| duration_ms(f.total));
        let mut group = row(6.0)
            .child(badge(
                format!("{} frames", snap.frame_profiles.len()),
                snap.profiling_active,
            ))
            .child(badge(format!("last {last_ms:.2} ms"), false));
        if let Some(msg) = status {
            group = group.child(ui_text(
                msg,
                TypeRole::CaptionXs,
                "inspector-text-secondary",
            ));
        }
        Ok(group)
    });

    toolbar("Performance toolbar")
        .child(toggle)
        .child(export_btn)
        .child(metrics)
}

fn performance_body(
    snapshot: Signal<InspectorSnapshot>,
    appearance: Signal<AppearanceMode>,
) -> View {
    let content = reactive_view(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        if snap.frame_profiles.is_empty() {
            return Ok(column(8.0).style_patch(padding_all(16.0)).child(
                card("Frame Profiler").child(ui_text(
                    "No frame profiles captured. Click Start Profiling to record per-frame stages.",
                    TypeRole::BodySm,
                    "inspector-text-muted",
                )),
            ));
        }

        let flame_view = match build_flame_trace(&snap.frame_profiles) {
            Ok(trace) => Flamegraph::new(trace)
                .appearance(appearance)
                .show_toolbar(false)
                .label("Frame stage flamegraph")
                .view(),
            Err(_) => ui_text(
                "Unable to build flamegraph from current frame timings.",
                TypeRole::BodySm,
                "inspector-text-muted",
            ),
        };

        let stages_card = latest_stages_card(&snap.frame_profiles)?;
        Ok(column(12.0)
            .style_patch(padding_all(12.0))
            .child(flex_fill(card("Timeline").child(flex_fill(flame_view))))
            .child(stages_card))
    });

    clip_pane(content)
}

fn latest_stages_card(frames: &[FrameProfile]) -> Result<View, UiError> {
    let mut list = column(4.0);
    if let Some(last) = frames.last() {
        list = list.child(stage_row(
            &format!("Frame #{} total", last.frame_index),
            last.total,
        ));
        for stage in &last.stages {
            list = list.child(stage_row(stage.stage.as_str(), stage.duration));
        }
    }
    let scroll = ScrollArea::default().vertical("Frame stages", list)?;
    Ok(card("Latest Frame Stages").child(scroll))
}

fn stage_row(name: &str, duration: Duration) -> View {
    row(12.0)
        .theme_type("inspector-table-row")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                padding: Some(Edges::symmetric(Length::Points(8.0), Length::Points(4.0))),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(ui_text(name, TypeRole::LabelSm, "inspector-text-secondary"))
        .child(tabular_text(
            format!(
                "{:.3} ms ({} us)",
                duration_ms(duration),
                duration.as_micros()
            ),
            "inspector-text-primary",
        ))
}

fn build_flame_trace(frames: &[FrameProfile]) -> Result<FlameTrace, oxiview_widgets_extra::Error> {
    let base_us = frames.first().map_or(0.0, |f| duration_us(f.frame_start));
    let mut spans = Vec::with_capacity(frames.len().saturating_mul(6));
    let mut cursor_us = 0.0_f64;

    for frame in frames {
        let rel_start = (duration_us(frame.frame_start) - base_us).max(cursor_us);
        let total_us = duration_us(frame.total).max(1.0);
        spans.push(FlameSpan {
            id: format!("frame-{}", frame.frame_index),
            label: format!("Frame #{}", frame.frame_index),
            category: "frame".to_owned(),
            depth: 0,
            start_us: rel_start,
            duration_us: total_us,
            self_us: None,
            detail: Some(format!("{:.2} ms", total_us / 1000.0)),
        });

        let mut stage_cursor = rel_start;
        let frame_end = rel_start + total_us;
        for stage in &frame.stages {
            let s_start = (duration_us(stage.start) - base_us)
                .max(stage_cursor)
                .min(frame_end);
            let s_dur = duration_us(stage.duration).min((frame_end - s_start).max(0.0));
            spans.push(FlameSpan {
                id: format!("frame-{}-{}", frame.frame_index, stage.stage.as_str()),
                label: stage.stage.as_str().to_owned(),
                category: stage.stage.as_str().to_owned(),
                depth: 1,
                start_us: s_start,
                duration_us: s_dur,
                self_us: Some(s_dur),
                detail: Some(format!("{:.3} ms", s_dur / 1000.0)),
            });
            stage_cursor = s_start + s_dur;
        }
        cursor_us = frame_end;
    }

    FlameTrace::new(spans)
}

fn duration_us(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000_000.0
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}
