//! One measured highlight follows the command rows, including group headings.
//! Pointer moves retain velocity. Keyboard selection paints at its destination immediately.

use super::{LuminousPalette, Search, to_ui_err};
use oxiview::input::SemanticRole;
use oxiview::luminous::{
    CometTrailOptions, LuminousSprings, REDUCED_MOTION_PHASE, comet_primitives,
    point_on_rounded_rect, with_alpha,
};
use oxiview::style::motion::{Motion, MotionSpec};
use oxiview::window::{Brush, ColorStop, Primitive};
use oxiview::{AnimationStatus, CornerRadii, NodeId, Point, Rect, UiError, UiTree, View, effect};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) struct Selection {
    pub index: usize,
    pub pointer_time: Option<Duration>,
}

pub(super) fn follow(list: View, p: LuminousPalette, search: &Search) -> View {
    let active = search.active;
    let live = search.state.live_stream;
    let reduced = search.state.reduced_motion;
    let motion = Rc::new(RefCell::new(None::<Motion>));
    let on_change = Rc::clone(&motion);
    let on_layout = Rc::clone(&motion);
    list.on_layout_change(move |tree, id, _| {
        let selected = active.get().map_err(to_ui_err)?;
        if let Some(target) = row_rect(tree, id, selected.index)? {
            *on_layout.borrow_mut() = Some(Motion::new(target.origin().y()).map_err(to_ui_err)?);
            draw(tree, id, p, target, REDUCED_MOTION_PHASE)?;
        }
        tree.wake_animation_driver(id)
    })
    .on_binding(move |id, sender| {
        effect(move || {
            let selection = active.get()?;
            let play = live.get()? && !reduced.get()?;
            let spring = Rc::clone(&on_change);
            sender
                .update(id, move |tree| {
                    let Some(rect) = row_rect(tree, id, selection.index)? else {
                        return Ok(());
                    };
                    let y = rect.origin().y();
                    let mut current = spring.borrow_mut();
                    if play
                        && !tree.reduced_motion()
                        && let Some(at) = selection.pointer_time
                        && let Some(m) = current.as_mut()
                    {
                        m.retarget(y, MotionSpec::Spring(LuminousSprings::SEGMENTED_PILL), at)
                            .map_err(to_ui_err)?;
                    } else {
                        *current = Some(Motion::new(y).map_err(to_ui_err)?);
                        draw(tree, id, p, rect, REDUCED_MOTION_PHASE)?;
                    }
                    tree.wake_animation_driver(id)
                })
                .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(to_ui_err)
    })
    .on_animation_frame(move |tree, id, at| {
        let selected = active.get().map_err(to_ui_err)?;
        let Some(target) = row_rect(tree, id, selected.index)? else {
            return Ok(AnimationStatus::Settled);
        };
        if tree.reduced_motion() || !live.get().map_err(to_ui_err)? {
            draw(tree, id, p, target, REDUCED_MOTION_PHASE)?;
            return Ok(AnimationStatus::Settled);
        }
        let y = motion
            .borrow()
            .as_ref()
            .map_or(target.origin().y(), |m| m.sample(at).value);
        let rect = Rect::from_origin_size(Point::new(target.origin().x(), y), target.size());
        draw(tree, id, p, rect, (at.as_secs_f64() / 3.8).fract())?;
        Ok(AnimationStatus::Active)
    })
}

fn row_rect(tree: &UiTree, id: NodeId, index: usize) -> Result<Option<Rect>, UiError> {
    let mut offset = 0;
    for &row in tree.children(id)? {
        if tree
            .semantics(row)?
            .is_none_or(|s| s.role != SemanticRole::Button)
        {
            continue;
        }
        if index == offset {
            let bounds = tree.layout_bounds(row)?;
            let parent = tree.layout_bounds(id)?.origin();
            if bounds.size().width() < 2. || bounds.size().height() < 2. {
                return Ok(None);
            }
            let origin = Point::new(
                bounds.origin().x() - parent.x(),
                bounds.origin().y() - parent.y(),
            );
            return Ok(Some(Rect::from_origin_size(origin, bounds.size())));
        }
        offset += 1;
    }
    Ok(None)
}

fn draw(
    tree: &mut UiTree,
    id: NodeId,
    p: LuminousPalette,
    rect: Rect,
    phase: f64,
) -> Result<(), UiError> {
    let head = point_on_rounded_rect(rect, 8., phase);
    let glow = Brush::RadialGradient {
        start_center: head,
        start_radius: 0.,
        end_center: head,
        end_radius: 32.,
        stops: vec![
            ColorStop {
                position: 0.,
                color: with_alpha(p.cyan, 0.35),
            },
            ColorStop {
                position: 0.42,
                color: with_alpha(p.iris, 0.15),
            },
            ColorStop {
                position: 1.,
                color: with_alpha(p.iris, 0.),
            },
        ],
    };
    let corners = CornerRadii::uniform(8.);
    let mut out = vec![
        Primitive::Fill(rect, corners, Brush::Solid(p.obsidian_core)),
        Primitive::Fill(rect, corners, glow),
    ];
    out.extend(
        comet_primitives(rect, phase, &CometTrailOptions::default().radius(8.), &p)
            .map_err(to_ui_err)?,
    );
    tree.set_content(id, out)
}
