//! Retained notification cards with one-shot actions and keyboard-accessible dismissal.

use super::{Card, ToastQueue, ToastTone, ui_error};
use crate::{
    Icon, IconName, IconTone,
    productivity::{enter, typography},
};
use oxiview_core::{Action, FocusPolicy, NodeSemantics, SemanticRole, View, node, text};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutPatch, Length::Points, StylePatch,
    linear::TypeRole,
};

pub(super) fn view(card: &Card, queue: ToastQueue) -> View {
    let (name, tone, status, role) = match card.tone {
        ToastTone::Info => (
            IconName::Info,
            IconTone::Accent,
            "Information",
            SemanticRole::Status,
        ),
        ToastTone::Success => (
            IconName::Check,
            IconTone::Accent,
            "Success",
            SemanticRole::Status,
        ),
        ToastTone::Warning => (
            IconName::AlertTriangle,
            IconTone::Warning,
            "Warning",
            SemanticRole::Alert,
        ),
        ToastTone::Error => (
            IconName::AlertCircle,
            IconTone::Error,
            "Error",
            SemanticRole::Alert,
        ),
    };
    let message = text(&card.message, typography(TypeRole::BodySm))
        .theme_type("toast-label")
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                min_width: Some(Points(0.)),
                flex_grow: Some(1.),
                ..Default::default()
            },
            ..Default::default()
        });
    let mut view = node()
        .theme_type("toast-card")
        .semantics(NodeSemantics::new(role, &card.message).with_value(status))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                align_items: Some(Alignment::Center),
                min_height: Some(Points(48.)),
                padding: Some(Edges::all(Points(8.))),
                column_gap: Some(Points(8.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(Icon::new(name).tone(tone).view())
        .child(message);
    let id = card.id;
    if let Some(label) = &card.action_label {
        let content = text(label, typography(TypeRole::LabelSm))
            .theme_type("toast-label")
            .ellipsis()
            .center_single_line_ink()
            .style_patch(StylePatch {
                hit_test: Some(false),
                ..Default::default()
            });
        view = view.child(button(label, "toast.action", content, move || {
            if let Some(callback) = queue.take(id)?.and_then(|entry| entry.callback) {
                callback();
            }
            Ok(())
        }));
    }
    let close = button(
        "Close",
        "toast.dismiss",
        Icon::new(IconName::Close).size(14.).view(),
        move || queue.dismiss(id).map(|_| ()),
    );
    // A presentation-only wrapper keeps the card's surface responsive to appearance changes.
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(view.child(close))
        .on_setup(enter)
}

fn button(
    label: &str,
    action: &'static str,
    child: View,
    activate: impl Fn() -> Result<(), oxiview_reactive::ReactiveError> + Copy + 'static,
) -> View {
    node()
        .theme_type("toast-button")
        .semantics(NodeSemantics::new(SemanticRole::Button, label))
        .focusable(FocusPolicy::Tab)
        .on_action(Action::new(action, label), move |event, _, commands| {
            commands.update(event.target, move |_| activate().map_err(ui_error));
        })
        .activate_with(action)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(Points(28.)),
                max_width: Some(Points(104.)),
                height: Some(Points(28.)),
                flex_shrink: Some(0.),
                align_items: Some(Alignment::Center),
                justify_content: Some(ContentAlignment::Center),
                padding: Some(Edges {
                    left: Points(6.),
                    right: Points(6.),
                    ..Edges::all(Points(0.))
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(child)
}
