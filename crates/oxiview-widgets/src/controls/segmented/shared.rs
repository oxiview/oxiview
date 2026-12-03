//! Keyboard traversal and scoped model updates shared by single-choice controls.

use super::{Handle, activating, reactive_ui_error, ui_reactive_error};
use oxiview_core::{Action, FocusPolicy, KeyBinding, KeyChord, Keymap, UiError, UiTree, View};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_reactive::{Signal, effect};
use std::rc::Rc;

pub(super) enum Axis {
    #[cfg(feature = "tabs")]
    Horizontal,
    #[cfg(feature = "tabs")]
    Vertical,
    #[cfg(any(feature = "segmented", feature = "toggle"))]
    Both,
}

const PREVIOUS: &str = "oxiview.choice.previous";
const NEXT: &str = "oxiview.choice.next";
const FIRST: &str = "oxiview.choice.first";
const LAST: &str = "oxiview.choice.last";

pub(super) struct Navigation {
    enabled: Vec<(usize, Handle)>,
    keys: Keymap,
}

impl Navigation {
    pub(super) fn new(
        axis: Axis,
        options: impl IntoIterator<Item = (Handle, bool)>,
    ) -> Result<Self, UiError> {
        use KeyCode::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home};
        let arrows: &[_] = match axis {
            #[cfg(feature = "tabs")]
            Axis::Horizontal => &[(ArrowLeft, PREVIOUS), (ArrowRight, NEXT)],
            #[cfg(feature = "tabs")]
            Axis::Vertical => &[(ArrowUp, PREVIOUS), (ArrowDown, NEXT)],
            #[cfg(any(feature = "segmented", feature = "toggle"))]
            Axis::Both => &[
                (ArrowLeft, PREVIOUS),
                (ArrowRight, NEXT),
                (ArrowUp, PREVIOUS),
                (ArrowDown, NEXT),
            ],
        };
        let bindings = arrows
            .iter()
            .chain(&[(Home, FIRST), (End, LAST)])
            .map(|&(code, action)| {
                let chord = KeyChord::logical(LogicalKey::Named(code), KeyModifiers::default());
                KeyBinding::new(action, [chord]).repeatable()
            });
        let keys = Keymap::new(bindings).map_err(|error| UiError::View(error.to_string()))?;
        let enabled = options
            .into_iter()
            .enumerate()
            .filter_map(|(index, (handle, disabled))| (!disabled).then_some((index, handle)))
            .collect();
        Ok(Self { enabled, keys })
    }

    pub(super) fn item(
        &self,
        face: View,
        index: usize,
        name: &str,
        choose: Rc<dyn Fn(usize)>,
    ) -> View {
        let Ok(position) = self.enabled.binary_search_by_key(&index, |(i, _)| *i) else {
            return face.disabled(true);
        };
        let activate = choose.clone();
        let mut face = activating(face, name, move || activate(index)).keymap(self.keys.clone());
        let previous = self.enabled[..position].last().or(self.enabled.last());
        let next = self.enabled.get(position + 1).or(self.enabled.first());
        for (action, description, target) in [
            (PREVIOUS, "Select previous option", previous),
            (NEXT, "Select next option", next),
            (FIRST, "Select first option", self.enabled.first()),
            (LAST, "Select last option", self.enabled.last()),
        ] {
            let Some((destination, target)) = target.cloned() else {
                continue;
            };
            let choose = choose.clone();
            face = face.on_action(Action::new(action, description), move |_, _, commands| {
                choose(destination);
                // A move onto an already selected value still needs to transfer keyboard focus.
                if let Some(id) = target.node() {
                    commands.focus(id);
                }
            });
        }
        face
    }
}

pub(super) fn focus_policy(tab_stop: bool) -> FocusPolicy {
    if tab_stop {
        FocusPolicy::Tab
    } else {
        FocusPolicy::Programmatic
    }
}

pub(super) fn bind_selection<T: Clone + 'static>(
    view: View,
    selected: Signal<T>,
    apply: impl Fn(&mut UiTree, T) -> Result<(), UiError> + 'static,
) -> View {
    view.on_binding(move |id, sender| {
        let apply = Rc::new(apply);
        effect(move || {
            let value = selected.get()?;
            let apply = apply.clone();
            sender
                .update(id, move |tree| apply(tree, value))
                .map_err(reactive_ui_error)
        })
        .map(|_| ())
        .map_err(ui_reactive_error)
    })
}
