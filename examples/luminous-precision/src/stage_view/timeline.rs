//! Stagger the retained sections without rebuilding their interactive descendants.

use super::{StudioState, View, to_ui_err};
use oxiview::{
    Affine, AnimationStatus, ReactiveError, effect,
    style::motion::{Easing, Motion, MotionSpec},
};
use std::time::Duration;

pub(super) fn stagger(view: View, state: &StudioState, delay: u64) -> View {
    let replay = state.replay_nonce;
    let mut previous = None;
    let mut leg = None::<Motion>;
    view.on_binding(move |id, sender| {
        effect(move || {
            replay.get()?;
            sender
                .wake_animation_driver(id)
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map_err(to_ui_err)?;
        Ok(())
    })
    .on_animation_frame(move |tree, id, at| {
        let nonce = replay.get().map_err(to_ui_err)?;
        if tree.reduced_motion() {
            tree.clear_composite(id)?;
            return Ok(AnimationStatus::Settled);
        }
        if previous != Some(nonce) {
            let mut motion = Motion::new(0.).map_err(to_ui_err)?;
            motion
                .retarget(
                    1.,
                    MotionSpec::Timed {
                        duration: Duration::from_millis(460),
                        easing: Easing::cubic_bezier([0.23, 1., 0.32, 1.]).map_err(to_ui_err)?,
                    },
                    at + Duration::from_millis(delay),
                )
                .map_err(to_ui_err)?;
            previous = Some(nonce);
            leg = Some(motion);
        }
        let alpha = leg
            .as_ref()
            .map_or(1., |m| m.sample(at).value)
            .clamp(0., 1.);
        if alpha >= 1.0 {
            tree.clear_composite(id)?;
            return Ok(AnimationStatus::Settled);
        }
        // Keep text on the same device grid while the whole card rises.
        // Finish the fade before the last fraction of a point of travel.
        let offset = (1. - alpha) * 14.;
        tree.set_composite(
            id,
            Affine::new([1., 0., 0., 1., 0., offset]),
            (alpha / 0.96).min(1.),
        )?;
        Ok(AnimationStatus::Active)
    })
}
