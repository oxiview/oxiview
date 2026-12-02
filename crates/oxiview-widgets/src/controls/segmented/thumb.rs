//! Anchors a passive selection surface to the selected slot while the compositor slides and stretches it.

use super::{Handle, px};
use oxiview_base::{Affine, Rect};
use oxiview_core::{NodeId, UiError, UiTree, View, node};
use oxiview_style::GridPlacement;
use oxiview_style::{
    Display, Edges, LayoutStyle, Length, Position, Style,
    motion::{Easing, MotionSpec},
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Copy)]
pub(super) enum SlotAxis {
    #[cfg(feature = "segmented")]
    EqualSegments(usize),
    Horizontal,
    #[cfg(feature = "tabs")]
    Vertical,
}

#[derive(Clone, Default)]
pub(super) struct Indicator {
    anchor: Handle,
    motion: Handle,
    mount_scene: Rc<Cell<u64>>,
}

impl Indicator {
    pub(super) fn view(&self, axis: SlotAxis, selected: Option<usize>, surface: View) -> View {
        let motion = self
            .motion
            .mount(node().style(motion_style(Affine::IDENTITY)).child(surface));
        let mount_scene = self.mount_scene.clone();
        self.anchor.mount(
            node()
                .style(anchor_style(axis, selected, 0., 1.))
                .child(motion)
                .on_setup(move |tree, _| {
                    mount_scene.set(tree.diagnostics().scene_builds);
                    Ok(())
                }),
        )
    }

    pub(super) fn move_to(
        &self,
        tree: &mut UiTree,
        previous: Option<NodeId>,
        next: Option<(usize, NodeId)>,
        axis: SlotAxis,
    ) -> Result<(), UiError> {
        let (Some(anchor), Some(motion)) = (self.anchor.node(), self.motion.node()) else {
            return Ok(());
        };
        let selected = next.map(|(index, _)| index);
        if let (Some(from), Some((_, to))) = (previous, next)
            && tree.diagnostics().scene_builds != self.mount_scene.get()
            && !tree.reduced_motion()
        {
            let (start, old_extent) = axis.interval(tree.layout_bounds(from)?);
            let (end, new_extent) = axis.interval(tree.layout_bounds(to)?);
            if old_extent > 0. && new_extent > 0. {
                // Keep the motion node's coordinate system fixed as its grid cell changes.
                // The inverse layout adjustment cancels the target transform even after resize.
                let (offset, scale) = axis.channels(tree.style(motion)?.transform);
                let offset = offset + (end - start);
                let scale = scale * new_extent / old_extent;
                tree.set_style(anchor, anchor_style(axis, selected, offset, scale))?;
                tree.transition_style(
                    motion,
                    motion_style(axis.transform(offset, scale)),
                    MotionSpec::Timed {
                        duration: Duration::from_millis(180),
                        easing: Easing::EaseOut,
                    },
                )?;
                return Ok(());
            }
        }
        tree.set_style(anchor, anchor_style(axis, selected, 0., 1.))?;
        tree.set_style(motion, motion_style(Affine::IDENTITY))?;
        Ok(())
    }
}

pub(super) fn slot_line(index: usize) -> Result<GridPlacement, UiError> {
    i16::try_from(index)
        .ok()
        .and_then(|line| line.checked_add(1))
        .map(GridPlacement::Line)
        .ok_or_else(|| UiError::View("choice exceeds the grid's supported track count".into()))
}

impl SlotAxis {
    fn vertical(self) -> bool {
        match self {
            #[cfg(feature = "tabs")]
            Self::Vertical => true,
            Self::Horizontal => false,
            #[cfg(feature = "segmented")]
            Self::EqualSegments(_) => false,
        }
    }

    fn interval(self, rect: Rect) -> (f64, f64) {
        if self.vertical() {
            (rect.origin().y(), rect.size().height())
        } else {
            (rect.origin().x(), rect.size().width())
        }
    }

    fn channels(self, transform: Affine) -> (f64, f64) {
        let [sx, _, _, sy, x, y] = transform.coefficients();
        if self.vertical() { (y, sy) } else { (x, sx) }
    }

    fn transform(self, offset: f64, scale: f64) -> Affine {
        if self.vertical() {
            Affine::new([1., 0., 0., scale, 0., offset])
        } else {
            Affine::new([scale, 0., 0., 1., offset, 0.])
        }
    }
}

fn anchor_style(axis: SlotAxis, selected: Option<usize>, offset: f64, scale: f64) -> Style {
    let mut layout = LayoutStyle {
        display: if selected.is_some() {
            Display::Flex
        } else {
            Display::None
        },
        position: Position::Relative,
        inset: Edges::all(Length::Auto),
        ..Default::default()
    };
    match axis {
        #[cfg(feature = "segmented")]
        SlotAxis::EqualSegments(count) => {
            let count = count.max(1) as f64;
            layout.position = Position::Absolute;
            layout.width = Length::Percent(1. / (count * scale));
            layout.inset.left = Length::Percent(selected.unwrap_or(0) as f64 / count);
            layout.inset.top = px(0.);
            layout.inset.bottom = px(0.);
            layout.margin.left = px(-offset);
        }
        _ => {
            let first = GridPlacement::Line(1);
            let slot = selected.and_then(|i| slot_line(i).ok()).unwrap_or(first);
            layout.grid_column_start = first;
            layout.grid_row_start = first;
            layout.grid_row_end = GridPlacement::Span(1);
            layout.grid_column_end = GridPlacement::Span(1);
            if axis.vertical() {
                layout.grid_row_start = slot;
                layout.inset.top = px(-offset);
                layout.height = Length::Percent(1. / scale);
            } else {
                layout.grid_column_start = slot;
                layout.inset.left = px(-offset);
                layout.width = Length::Percent(1. / scale);
            }
        }
    }
    Style {
        layout,
        z_index: Some(0),
        hit_test: false,
        ..Default::default()
    }
}

fn motion_style(transform: Affine) -> Style {
    Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(px(0.)),
            ..Default::default()
        },
        z_index: Some(0),
        transform,
        hit_test: false,
        ..Default::default()
    }
}
