//! One measured highlight follows the command rows, including group headings.
//! Pointer moves retain velocity. Keyboard selection paints at its destination immediately.

use super::{LuminousPalette, Search, to_ui_err};
use oxiview::input::SemanticRole;
use oxiview::luminous::{
    CometBorderTrail, CometClock, CometFrame, CometTrailOptions, LuminousSprings,
};
use oxiview::style::motion::{Motion, MotionSpec};
use oxiview::window::{Brush, Primitive};
use oxiview::{AnimationStatus, CornerRadii, NodeId, Point, Rect, UiError, UiTree, View, effect};
use std::{cell::RefCell, rc::Rc, time::Duration};

const ROW_RADIUS: f64 = 8.;

// The result list is replaced when the query changes. Its parent is stable
// for the lifetime of the search panel, including while there are no hits.
#[derive(Default)]
struct PanelClock(CometClock);

fn mount_clock(tree: &mut UiTree, id: NodeId) -> Result<(), UiError> {
    let panel = tree.parent(id)?.ok_or(UiError::RootOperation)?;
    if let Some(timer) = tree.attachment_mut::<PanelClock>(panel)? {
        // A new result list may follow a long interval with zero matches.
        timer.0.pause();
    } else {
        tree.set_attachment(panel, PanelClock::default())?;
    }
    Ok(())
}

fn clock(tree: &mut UiTree, id: NodeId) -> Result<&mut CometClock, UiError> {
    let panel = tree.parent(id)?.ok_or(UiError::RootOperation)?;
    tree.attachment_mut::<PanelClock>(panel)?
        .map(|timer| &mut timer.0)
        .ok_or_else(|| UiError::View("Missing gallery search clock".into()))
}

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
    list.on_setup(mount_clock)
        .on_layout_change(move |tree, id, _| {
            let selected = active.get().map_err(to_ui_err)?;
            if let Some(target) = row_rect(tree, id, selected.index)? {
                *on_layout.borrow_mut() =
                    Some(Motion::new(target.origin().y()).map_err(to_ui_err)?);
                let frame = clock(tree, id)?.current();
                draw(tree, id, p, target, frame)?;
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
                            let frame = clock(tree, id)?.current();
                            draw(tree, id, p, rect, frame)?;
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
                clock(tree, id)?.pause();
                return Ok(AnimationStatus::Settled);
            };
            let running = !tree.reduced_motion()
                && live.get().map_err(to_ui_err)?
                && !reduced.get().map_err(to_ui_err)?;
            let options = CometTrailOptions::default().radius(ROW_RADIUS);
            let frame = clock(tree, id)?.sample(at, &options, running);
            let sample = motion
                .borrow()
                .as_ref()
                .filter(|_| running)
                .map(|m| m.sample(at));
            let active = frame.active || sample.is_some_and(|s| s.active);
            let y = sample.map_or(target.origin().y(), |s| s.value);
            let rect = Rect::from_origin_size(Point::new(target.origin().x(), y), target.size());
            draw(tree, id, p, rect, frame)?;
            Ok(if active {
                AnimationStatus::Active
            } else {
                AnimationStatus::Settled
            })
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
    frame: CometFrame,
) -> Result<(), UiError> {
    let options = CometTrailOptions::default().radius(ROW_RADIUS);
    let mut draws = CometBorderTrail::primitives(rect, frame, &options, &p).map_err(to_ui_err)?;
    draws.insert(
        0,
        Primitive::Fill(
            rect,
            CornerRadii::uniform(ROW_RADIUS),
            Brush::Solid(p.obsidian_core),
        ),
    );
    tree.set_content(id, draws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtering_reuses_the_panel_orbit_without_counting_empty_time() -> Result<(), UiError> {
        let mut tree = UiTree::new()?;
        let panel = tree.mount(tree.root(), oxiview::node())?;
        let results = || oxiview::node().on_setup(mount_clock);
        let first = tree.mount(panel, results())?;
        let options = CometTrailOptions::default().radius(ROW_RADIUS);
        let timer = clock(&mut tree, first)?;
        let initial = timer.sample(Duration::ZERO, &options, true);
        let moving = timer.sample(Duration::from_millis(250), &options, true);
        assert_ne!(moving, initial);
        tree.remove(first)?;
        let replacement = tree.mount(panel, results())?;
        let timer = clock(&mut tree, replacement)?;
        assert!(!timer.current().active);
        assert_eq!(
            timer.sample(Duration::from_secs(60), &options, true),
            moving
        );
        Ok(())
    }
}
