//! Named keyboard actions and captured pointer adjustment in track-local coordinates.

use super::{Scale, THUMB_RADIUS};
use oxiview_core::{
    Action, KeyBinding, KeyChord, Keymap, PointerEventKind, UiError, UiPointerEvent, UiTree, View,
};
use oxiview_platform::{KeyCode, LogicalKey, PointerButton};
use oxiview_reactive::Signal;

pub(super) fn bind(mut view: View, value: Signal<f64>, scale: Scale) -> Result<View, UiError> {
    use KeyCode::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home, PageDown, PageUp};
    let mut bindings = Vec::new();
    for (id, label, keys, adjustment) in [
        (
            "slider.decrease",
            "Decrease value",
            &[ArrowLeft, ArrowDown][..],
            Adjustment::By(-1.),
        ),
        (
            "slider.increase",
            "Increase value",
            &[ArrowRight, ArrowUp],
            Adjustment::By(1.),
        ),
        (
            "slider.page-down",
            "Decrease by ten increments",
            &[PageDown],
            Adjustment::By(-10.),
        ),
        (
            "slider.page-up",
            "Increase by ten increments",
            &[PageUp],
            Adjustment::By(10.),
        ),
        (
            "slider.minimum",
            "Set to minimum",
            &[Home],
            Adjustment::To(scale.min),
        ),
        (
            "slider.maximum",
            "Set to maximum",
            &[End],
            Adjustment::To(scale.max),
        ),
    ] {
        bindings.extend(keys.iter().map(|key| {
            KeyBinding::new(
                id,
                [KeyChord::logical(
                    LogicalKey::Named(*key),
                    Default::default(),
                )],
            )
            .repeatable()
        }));
        view = view.on_action(Action::new(id, label), move |_, _, _| {
            let target = match adjustment {
                Adjustment::To(target) => target,
                Adjustment::By(count) => {
                    let Ok(current) = value.get() else { return };
                    scale.increment(current, count)
                }
            };
            let _ = value.set_if_changed(target);
        });
    }
    let keymap = Keymap::new(bindings).map_err(|e| UiError::View(e.to_string()))?;
    Ok(pointer(view.keymap(keymap), value, scale))
}

fn pointer(view: View, value: Signal<f64>, scale: Scale) -> View {
    let mut grab_offset = 0.;
    view.on_pointer(move |event, tree, commands| {
        let id = event.current_target;
        let primary = event.button == Some(PointerButton::Primary);
        let captured = tree.capture_holder() == Some(id);
        if !tree
            .interaction_state(id)
            .is_ok_and(|state| !state.disabled)
        {
            if captured {
                commands.release_capture(id);
            }
            return;
        }
        match event.kind {
            PointerEventKind::Down if primary && tree.capture_holder().is_none() => {
                let Some((x, width)) = track_position(event, tree) else {
                    return;
                };
                let Ok(current) = value.get() else { return };
                let offset = x - scale.fraction(scale.snap(current)) * width;
                grab_offset = if offset.abs() <= THUMB_RADIUS {
                    offset
                } else {
                    0.
                };
                commands.capture(id);
                set_at(value, scale, x - grab_offset, width);
            }
            PointerEventKind::Move if captured => {
                if let Some((x, width)) = track_position(event, tree) {
                    set_at(value, scale, x - grab_offset, width);
                }
            }
            PointerEventKind::Up if primary && captured => {
                if let Some((x, width)) = track_position(event, tree) {
                    set_at(value, scale, x - grab_offset, width);
                }
                commands.release_capture(id);
            }
            _ => return,
        }
        commands.stop_propagation();
    })
}

#[derive(Clone, Copy)]
enum Adjustment {
    By(f64),
    To(f64),
}

fn track_position(event: &UiPointerEvent, tree: &UiTree) -> Option<(f64, f64)> {
    let id = event.current_target;
    let track = *tree.children(id).ok()?.first()?;
    let rail = tree.layout_bounds(track).ok()?;
    let origin = rail.origin().x() - tree.layout_bounds(id).ok()?.origin().x();
    Some((event.local_position.x() - origin, rail.size().width()))
}

fn set_at(value: Signal<f64>, scale: Scale, x: f64, width: f64) {
    if width > 0. && x.is_finite() {
        let _ = value.set_if_changed(scale.at(x / width));
    }
}
