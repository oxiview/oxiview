//! Projects hover onto the thumb without changing its hit box or its theme colors.

use oxiview_core::{NodeId, UiError, UiTree};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_style::{
    Style,
    linear::LinearMetrics,
    motion::{Easing, MotionSpec},
};

pub(super) fn bind(tree: &mut UiTree, thumb: NodeId) -> Result<(), UiError> {
    let interaction = tree.interaction_signal(thumb)?;
    let prefs = tree.preference_signals();
    let sender = tree.scoped_command_sender(thumb)?;
    effect(move || {
        let state = interaction.get()?;
        let hovered =
            state.group_hovered && !state.disabled && prefs.reduced_motion()? != Some(true);
        sender
            .update(thumb, move |tree| {
                let expanded = hovered && !tree.reduced_motion();
                let style = Style {
                    scale: if expanded { 1.08 } else { 1. },
                    ..Default::default()
                };
                tree.transition_style(
                    thumb,
                    style,
                    MotionSpec::Timed {
                        duration: LinearMetrics::STATE_CHANGE,
                        easing: Easing::EaseOut,
                    },
                )?;
                Ok(())
            })
            .map_err(|error| ReactiveError::User(error.to_string()))
    })
    .map(|_| ())
    .map_err(|error| UiError::View(error.to_string()))
}
