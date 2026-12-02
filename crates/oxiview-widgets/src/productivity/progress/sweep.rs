//! A horizontal sinusoidal sweep composed from the native repeating transform clock.

use super::bar_position;
use oxiview_base::{Affine, Point, Size};
use oxiview_core::{NodeId, UiError, UiTree, View, node};
use oxiview_style::{Edges, LayoutPatch, Length, Position, StylePatch};
use std::time::Duration;

const PERIOD: Duration = Duration::from_millis(2200);
const FRACTION: f64 = 0.30;

pub(super) fn attach(root: View, fill: View) -> View {
    let mark = node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            opacity: Some(0.78),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges {
                    left: Length::Percent((1. - FRACTION) / 2.),
                    right: Length::Auto,
                    ..Edges::all(Length::Points(0.))
                }),
                width: Some(Length::Percent(FRACTION)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(fill);
    // The two reflections reverse the middle rotation. At rest they cancel, leaving
    // the mark centered whenever core suppresses the clock (including Reduce Motion).
    let mirror = Affine::new([-1., 0., 0., 1., 0., 0.]);
    let reflected = || {
        let mut style = bar_position(0.);
        style.transform = mirror;
        style
    };
    let inner = node().style(reflected()).child(mark);
    let middle = node().style(reflected()).child(inner);
    root.child(node().style(bar_position(0.)).child(middle))
        .on_setup(|tree, root| {
            let outer = child(tree, root)?;
            let middle = child(tree, outer)?;
            let inner = child(tree, middle)?;
            tree.set_scroll_content_extent(root, Size::default())?;
            let mut previous = 0.;
            tree.add_scroll_listener(root, move |state, tree| {
                let width = state.viewport.width();
                if previous == width {
                    return Ok(());
                }
                previous = width;
                // R(t) · R(-2t, pivot) · R(t) preserves orientation and translates
                // horizontally by -2*pivot.y*sin(t). Restart all three on resize so
                // each receives the same origin timestamp on the next presentation.
                for part in [outer, middle, inner] {
                    tree.clear_repeating_rotation(part)?;
                }
                if width > 0. {
                    let pivot = Point::new(0., (1. - FRACTION) * width / 4.);
                    tree.set_repeating_rotation(outer, Point::default(), PERIOD)?;
                    tree.set_repeating_rotation(middle, pivot, PERIOD / 2)?;
                    tree.set_repeating_rotation(inner, Point::default(), PERIOD)?;
                }
                Ok(())
            })
        })
}

fn child(tree: &UiTree, owner: NodeId) -> Result<NodeId, UiError> {
    let &[child] = tree.children(owner)? else {
        return Err(UiError::StaleNode);
    };
    Ok(child)
}
