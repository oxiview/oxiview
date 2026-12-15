//! Recording tab: live event recording toggle, buffered event count, and `.oxirec.json` export.

use super::{
    InspectorCommand, InspectorSnapshot,
    elements::{reactive_err, reactive_inline, reactive_view},
    theme::{
        badge, card, clip_pane, column, flex_fill, padding_all, row, tabular_text, toolbar, ui_text,
    },
    view::InspectorCallbacks,
};
use oxiview_core::{TextStyle, View, component};
use oxiview_reactive::Signal;
use oxiview_style::linear::TypeRole;
use oxiview_widgets::Button;

pub(super) fn recording_tab(
    snapshot: Signal<InspectorSnapshot>,
    export_status: Signal<Option<String>>,
    callbacks: InspectorCallbacks,
) -> View {
    component(move || {
        let bar = recording_toolbar(snapshot, callbacks.clone());
        let body = recording_body(snapshot, export_status);
        Ok(flex_fill(column(0.0).child(bar).child(flex_fill(body))))
    })
}

fn recording_toolbar(snapshot: Signal<InspectorSnapshot>, callbacks: InspectorCallbacks) -> View {
    let toggle = reactive_inline({
        let cb = callbacks.clone();
        move || {
            let active = snapshot.get().map_err(reactive_err)?.recording_active;
            let cb = cb.clone();
            if active {
                Ok(Button::default().primary_view(
                    "Stop Recording",
                    TextStyle::default(),
                    move || {
                        cb.send_command(InspectorCommand::SetRecording(false));
                    },
                ))
            } else {
                Ok(
                    Button::default().view("Start Recording", TextStyle::default(), move || {
                        cb.send_command(InspectorCommand::SetRecording(true));
                    }),
                )
            }
        }
    });

    let save_btn = Button::default().view("Save Recording", TextStyle::default(), move || {
        callbacks.send_command(InspectorCommand::RequestRecordingExport);
    });

    let metrics = reactive_inline(move || {
        let snap = snapshot.get().map_err(reactive_err)?;
        let status = if snap.recording_active {
            "Recording"
        } else {
            "Idle"
        };
        Ok(row(6.0)
            .child(badge(status, snap.recording_active))
            .child(badge(format!("{} events", snap.recorded_events), false)))
    });

    toolbar("Recording toolbar")
        .child(toggle)
        .child(save_btn)
        .child(metrics)
}

fn recording_body(
    snapshot: Signal<InspectorSnapshot>,
    export_status: Signal<Option<String>>,
) -> View {
    let content =
        reactive_view(move || {
            let snap = snapshot.get().map_err(reactive_err)?;
            let status_msg = export_status.get().map_err(reactive_err)?;
            let mut summary = card("Event Recording (.oxirec.json)")
            .child(info_row(
                "Target Window",
                &format!("Window #{}", snap.target_window.as_u64()),
            ))
            .child(info_row(
                "Status",
                if snap.recording_active {
                    "Recording live window events"
                } else {
                    "Idle"
                },
            ))
            .child(info_row("Recorded Events", &snap.recorded_events.to_string()))
            .child(ui_text(
                "Recordings capture backend-clock window events for deterministic headless replay.",
                TypeRole::BodySm,
                "inspector-text-secondary",
            ));
            if let Some(msg) = status_msg {
                summary = summary.child(info_row("Last Export", &msg));
            }

            Ok(column(12.0).style_patch(padding_all(16.0)).child(summary))
        });

    clip_pane(content)
}

fn info_row(label: &str, value: &str) -> View {
    row(10.0)
        .child(ui_text(
            label,
            TypeRole::LabelSm,
            "inspector-text-secondary",
        ))
        .child(tabular_text(value, "inspector-text-primary"))
}
