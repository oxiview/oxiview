//! Button state and event wiring supplied to the view fragment.

use crate::styles::{ButtonPress, pressed_face};
use oxiview_core::{UiError, View, component};
use oxiview_macros::oxi_view;
use oxiview_reactive::{Signal, signal};
use snake::{
    application::Action,
    chrome::{button_label, pressed_overlay_button},
    presentation::{ButtonAppearance, Ui, button_style},
};
use std::rc::Rc;

pub(crate) struct ButtonProps {
    pub(crate) ui: Ui,
    pub(crate) action: Action,
    pub(crate) caption: &'static str,
    pub(crate) primary: bool,
    pub(crate) compact: bool,
    pub(crate) overlay: bool,
}
pub(crate) fn action_button(props: ButtonProps) -> View {
    component(move || {
        let pressed = signal(false).map_err(|error| UiError::Reactive(error.to_string()))?;
        let hovered = signal(false).map_err(|error| UiError::Reactive(error.to_string()))?;
        Ok(button_content(props, pressed, hovered))
    })
}
fn button_content(props: ButtonProps, pressed: Signal<bool>, hovered: Signal<bool>) -> View {
    let ButtonProps {
        ui,
        action,
        caption,
        primary,
        compact,
        overlay,
    } = props;
    let phase = ui.phase;
    let difficulty = ui.difficulty;
    let title = button_label(&ui, action, caption, primary);
    let slot = if overlay {
        Rc::clone(&ui.slots.overlay_primary)
    } else {
        ui.slots.button(action)
    };
    let pointer = ui.clone().button_pointer(action, pressed, hovered);
    let appearance = move || {
        let palette = ui.linear_palette()?;
        let style = button_style(
            action,
            phase.get()?,
            difficulty.get()?,
            ButtonAppearance { primary, compact },
            hovered.get()?,
            palette,
        );
        let pressed = pressed.get()?;
        Ok(if overlay && style.hit_test && pressed {
            pressed_overlay_button(style, palette)
        } else {
            pressed_face(style, palette, ButtonPress::new(pressed, primary))
        })
    };
    oxi_view!("src/button_face.oxi")
}
