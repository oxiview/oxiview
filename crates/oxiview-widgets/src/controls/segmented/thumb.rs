//! Positions a retained thumb against the selected grid area and animates only its presentation.

use super::{Handle, px};
use oxiview_base::Affine;
use oxiview_core::{NodeId, UiError, UiTree, View, node};
use oxiview_style::{
    Edges, GridPlacement, LayoutPatch, LayoutStyle, Length, Position, Style, StylePatch,
    motion::{Easing, MotionSpec},
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Default)]
pub(super) struct Thumb {
    anchor: Handle,
    motion: Handle,
    mount_scene: Rc<Cell<u64>>,
}

impl Thumb {
    pub(super) fn view(&self, selected: usize) -> View {
        // Complete styles carry placement and motion. The sparse surface independently
        // resolves its paint from the current appearance, even during a slide.
        let surface = node().theme_type("seg-thumb").style_patch(StylePatch {
            hit_test: Some(false),
            z_index: Some(Some(0)),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges::all(px(0.))),
                ..Default::default()
            },
            ..Default::default()
        });
        let motion = self
            .motion
            .mount(node().style(motion_style(0.)).child(surface));
        let mount_scene = self.mount_scene.clone();
        self.anchor.mount(
            node()
                .style(anchor_style(selected, 0.))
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
        previous: NodeId,
        next: NodeId,
        index: usize,
    ) -> Result<(), UiError> {
        let (Some(anchor), Some(motion)) = (self.anchor.node(), self.motion.node()) else {
            return Ok(());
        };
        let travel =
            tree.layout_bounds(next)?.origin().x() - tree.layout_bounds(previous)?.origin().x();
        // Before the first scene containing this control, layout alone gives the
        // options measurable bounds but there is no previous visible selection.
        if tree.diagnostics().scene_builds == self.mount_scene.get()
            || travel == 0.
            || tree.reduced_motion()
        {
            tree.set_style(anchor, anchor_style(index, 0.))?;
            tree.set_style(motion, motion_style(0.))?;
            return Ok(());
        }

        // Advance the anchor to the destination column, compensating the change in its
        // origin. The compositor can now retarget from the current sample on reversal.
        // Once settled, the two offsets cancel even if the grid is subsequently resized.
        let offset = tree.style(motion)?.transform.coefficients()[4] + travel;
        tree.set_style(anchor, anchor_style(index, offset))?;
        tree.transition_style(
            motion,
            motion_style(offset),
            MotionSpec::Timed {
                duration: Duration::from_millis(180),
                easing: Easing::EaseOut,
            },
        )?;
        Ok(())
    }
}

fn anchor_style(index: usize, offset: f64) -> Style {
    let column = if index == 0 { 1 } else { 2 };
    Style {
        layout: LayoutStyle {
            position: Position::Relative,
            grid_column_start: GridPlacement::Line(column),
            grid_column_end: GridPlacement::Line(column + 1),
            grid_row_start: GridPlacement::Line(1),
            grid_row_end: GridPlacement::Line(2),
            inset: Edges {
                left: px(-offset),
                top: px(0.),
                ..Edges::all(Length::Auto)
            },
            ..Default::default()
        },
        z_index: Some(0),
        hit_test: false,
        ..Default::default()
    }
}

fn motion_style(x: f64) -> Style {
    Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(px(0.)),
            ..Default::default()
        },
        z_index: Some(0),
        transform: Affine::new([1., 0., 0., 1., x, 0.]),
        hit_test: false,
        ..Default::default()
    }
}
