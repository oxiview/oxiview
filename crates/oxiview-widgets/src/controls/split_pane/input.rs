//! Focusable divider semantics and named resizing actions.

mod cursor;
mod pointer;

use super::{SplitAxis, SplitPane, layout::Layout};
use crate::controls::update_semantics;
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics, NumericSemantics,
    SemanticRole, UiError, UiTree, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};

const SMALLER: &str = "oxiview.split-pane.decrease";
const LARGER: &str = "oxiview.split-pane.increase";
const PAGE_BACK: &str = "oxiview.split-pane.page-back";
const PAGE_FORWARD: &str = "oxiview.split-pane.page-forward";
const MINIMUM: &str = "oxiview.split-pane.minimum";
const MAXIMUM: &str = "oxiview.split-pane.maximum";
const RESET: &str = "oxiview.split-pane.reset";

pub(super) fn handle(layout: Layout, options: &SplitPane) -> Result<View, UiError> {
    let theme_type = match options.axis {
        SplitAxis::Horizontal => "split-pane-col-handle",
        SplitAxis::Vertical => "split-pane-row-handle",
    };
    let handle = node()
        .theme_type(theme_type)
        .semantics(NodeSemantics::new(
            SemanticRole::Custom("separator".into()),
            &options.label,
        ))
        .focusable(FocusPolicy::Tab)
        .keymap(keymap(options.axis)?);
    let handle = actions(handle, &layout, options);
    Ok(pointer::bind(handle, options.axis, layout, options.ratio))
}

pub(super) fn refresh_semantics(
    tree: &mut UiTree,
    handle: NodeId,
    ratio: f64,
    (low, high): (f64, f64),
) -> Result<(), UiError> {
    let percent = ratio * 100.;
    let numeric = NumericSemantics::new(percent).range(low * 100., high * 100.);
    if tree.semantics(handle)?.and_then(|sem| sem.numeric) != Some(numeric) {
        update_semantics(tree, handle, |sem| {
            sem.value = format!("{percent:.0}%");
            sem.numeric = Some(numeric);
        })?;
    }
    Ok(())
}

fn keymap(axis: SplitAxis) -> Result<Keymap, UiError> {
    use KeyCode::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home, PageDown, PageUp};
    let (back, forward) = match axis {
        SplitAxis::Horizontal => (ArrowLeft, ArrowRight),
        SplitAxis::Vertical => (ArrowUp, ArrowDown),
    };
    let keys = [
        (back, false, SMALLER),
        (forward, false, LARGER),
        (back, true, PAGE_BACK),
        (forward, true, PAGE_FORWARD),
        (PageUp, false, PAGE_BACK),
        (PageDown, false, PAGE_FORWARD),
        (Home, false, MINIMUM),
        (End, false, MAXIMUM),
    ];
    Keymap::new(keys.map(|(code, shift, action)| {
        let modifiers = KeyModifiers {
            shift,
            ..Default::default()
        };
        KeyBinding::new(
            action,
            [KeyChord::logical(LogicalKey::Named(code), modifiers)],
        )
        .repeatable()
    }))
    .map_err(|error| UiError::View(error.to_string()))
}

#[derive(Clone, Copy)]
enum Adjustment {
    By(f64),
    To(f64),
}

fn actions(mut handle: View, layout: &Layout, options: &SplitPane) -> View {
    use Adjustment::{By, To};
    let ratio = options.ratio;
    for (id, description, adjustment) in [
        (SMALLER, "Shrink first pane", By(-options.step)),
        (LARGER, "Grow first pane", By(options.step)),
        (PAGE_BACK, "Shrink first pane by ten percent", By(-0.10)),
        (PAGE_FORWARD, "Grow first pane by ten percent", By(0.10)),
        (MINIMUM, "Minimize first pane", To(0.)),
        (MAXIMUM, "Maximize first pane", To(1.)),
        (RESET, "Reset pane sizes", To(options.default_ratio)),
    ] {
        let layout = layout.clone();
        handle = handle.on_action(Action::new(id, description), move |_, _, _| {
            let requested = match adjustment {
                To(value) => value,
                By(delta) => {
                    let Ok(value) = ratio.get() else { return };
                    layout.clamp_ratio(value) + delta
                }
            };
            let _ = ratio.set_if_changed(layout.clamp_ratio(requested));
        });
    }
    handle
}
