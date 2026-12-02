//! Game buttons share Action delivery with the board's Keymap.

use crate::{Ui, shortcuts::action_id};
use oxiview_core::{Action as UiAction, FocusPolicy, View};
use oxiview_macros::oxi_view;
use oxiview_style::{
    Alignment, ContentAlignment, Edges, LayoutPatch, StylePatch, linear::LinearMetrics as M,
};
use snake::{
    application::Action,
    chrome::button_label,
    presentation::{button_enabled, px},
};
use std::rc::Rc;

pub(crate) struct ButtonProps {
    pub(crate) ui: Ui,
    pub(crate) action: Action,
    pub(crate) caption: &'static str,
    pub(crate) overlay: bool,
}

pub(crate) fn button_patch(width: f64, height: f64) -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            min_width: Some(px(width)),
            height: Some(px(height)),
            flex_shrink: Some(0.0),
            border_width: Some(Edges::all(M::BORDER_WIDTH)),
            justify_content: Some(ContentAlignment::Center),
            align_items: Some(Alignment::Center),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(crate) fn action_button(props: ButtonProps) -> View {
    let ButtonProps {
        ui,
        action,
        caption,
        overlay,
    } = props;
    let phase = ui.phase;
    let directional = matches!(action, Action::Turn(_));
    let mut face = button_patch(if directional { 38. } else { 96. }, 32.);
    if overlay {
        face.layout.width = Some(oxiview_style::Length::Percent(1.0));
    }
    let kind = match action {
        Action::Turn(_) => "direction-key",
        Action::NewGame => "restart",
        _ if overlay => "primary",
        _ => "button",
    };
    let title = button_label(&ui, action, caption, overlay);
    let slot = if overlay {
        Rc::clone(&ui.slots.overlay_primary)
    } else {
        ui.slots.button(action)
    };
    let id = action_id(action);
    let button = oxi_view!("src/button_face.oxi");
    button
        .on_action(UiAction::new(id, caption), move |_, _, commands| {
            ui.queue_game(action, commands);
        })
        .activate_with(id)
        .bind_disabled(move || Ok(!button_enabled(action, phase.get()?)))
}
