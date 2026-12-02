//! Typography and presentation motion shared by window-local surfaces.

use oxiview_core::{NodeId, TextStyle, UiError, UiTree, linear_text_style};
use oxiview_style::{
    TransformOrigin,
    linear::{LinearPalette, TypeRole},
    motion::{Easing, MotionSpec},
};
use std::time::Duration;

pub(super) fn typography(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, LinearPalette::light().text_primary);
    if let Some(family) = &mut style.family {
        family.push_str(r#", "Noto Sans""#);
    }
    style
}

/// Animate the unthemed presentation wrapper, preserving live theme rules on its card.
pub(super) fn enter(tree: &mut UiTree, wrapper: NodeId) -> Result<(), UiError> {
    if tree.reduced_motion() {
        return Ok(());
    }
    let mut shown = tree.style(wrapper)?.clone();
    shown.transform_origin = TransformOrigin::CENTER;
    let mut start = shown.clone();
    start.opacity = 0.;
    start.scale = 0.98;
    tree.set_style(wrapper, start)?;
    tree.transition_style(
        wrapper,
        shown,
        MotionSpec::Timed {
            duration: Duration::from_millis(150),
            easing: Easing::EaseOut,
        },
    )?;
    Ok(())
}
