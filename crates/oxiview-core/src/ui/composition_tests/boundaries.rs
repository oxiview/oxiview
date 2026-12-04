//! Pointer geometry, stacking and retained placements of nested repaint boundaries.

use super::*;
use crate::node;
use oxiview_base::{CornerRadii, LayerId};
use oxiview_scene::EncodedOperation;

#[test]
fn nested_boundaries_keep_displayed_hit_order_and_local_coordinates() -> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    let outer = tree.mount(
        tree.root(),
        node()
            .style(Style {
                transform: shift(8.0, 3.0),
                border_radii: CornerRadii::uniform(12.0),
                overflow: Overflow::Clip,
                ..absolute(10.0, 5.0, 64.0, 64.0)
            })
            .repaint_boundary(),
    )?;
    let layer = LayerId::allocate();
    let inner_transform = Affine::new([0.0, 2.0, -2.0, 0.0, 30.0, 0.0]);
    let inner = tree.mount(
        outer,
        node()
            .style(Style {
                transform: inner_transform,
                overflow: Overflow::Clip,
                border_radii: CornerRadii::uniform(4.0),
                ..absolute(4.0, 4.0, 16.0, 16.0)
            })
            .layer(layer),
    )?;
    let back = tree.append(
        inner,
        Style {
            z_index: Some(-2),
            background: red(),
            ..absolute(-5.0, -5.0, 24.0, 24.0)
        },
    )?;
    let front = tree.append(
        inner,
        Style {
            z_index: Some(9),
            background: blue(),
            ..absolute(6.0, 4.0, 10.0, 10.0)
        },
    )?;
    let outside = tree.append(
        tree.root(),
        Style {
            z_index: Some(1),
            ..absolute(26.0, 32.0, 8.0, 10.0)
        },
    )?;
    let paint = tree.paint(VIEWPORT, 1.0)?;
    for (point, expected, local) in [
        ((40.0, 32.0), front, (4.0, 2.0)),
        ((40.0, 18.0), back, (8.0, 11.0)),
        ((30.0, 36.0), outside, (4.0, 4.0)),
        ((51.5, 12.5), outer, (33.5, 4.5)),
        ((18.5, 8.5), tree.root(), (18.5, 8.5)),
    ] {
        let point = Point::new(point.0, point.1);
        assert_eq!(tree.hit_test(point)?, Some(expected), "{point:?}");
        assert_eq!(
            tree.pointer_local_position(expected, point)?,
            Point::new(local.0, local.1)
        );
    }

    let encoded = paint.scene.encode(paint.root)?;
    let [parent, child] = encoded.repaint_boundaries() else {
        panic!("expected two placements")
    };
    assert_eq!(child.id, layer);
    assert!(parent.opening < child.opening && child.closing < parent.closing);
    assert!(matches!(
        encoded.operations().nth(child.opening),
        Some(EncodedOperation::BeginLayer {
            opacity: 1.0,
            blend_mode: oxiview_scene::BlendMode::Normal
        })
    ));
    assert_eq!(
        encoded.operations().nth(child.closing),
        Some(EncodedOperation::EndLayer)
    );
    assert_eq!(child.clips.len(), 1);

    let placement = group(&tree, inner);
    let boundary = paint.scene.children(Some(placement))?[0];
    let before = tree.diagnostics();
    tree.set_composite(inner, Affine::IDENTITY, 0.75)?;
    tree.set_composite(outer, Affine::IDENTITY, 1.0)?;
    let updated = tree.paint(VIEWPORT, 1.0)?;
    assert_eq!(updated.scene.children(Some(placement))?, &[boundary]);
    assert_eq!(updated.scene.content(boundary)?, &NodeKind::Layer(layer));
    assert_ne!(
        updated.scene.encode(updated.root)?.repaint_boundaries()[1].transform,
        child.transform
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn unit_opacity_boundary_keeps_positioned_children_below_outside_sibling() -> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    let panel = tree.mount(
        tree.root(),
        node()
            .style(absolute(0.0, 0.0, 60.0, 60.0))
            .repaint_boundary(),
    )?;
    tree.append(
        panel,
        Style {
            z_index: Some(8),
            ..absolute(0.0, 0.0, 50.0, 50.0)
        },
    )?;
    let cover = tree.append(
        tree.root(),
        Style {
            z_index: Some(1),
            ..absolute(0.0, 0.0, 40.0, 40.0)
        },
    )?;
    tree.paint(VIEWPORT, 1.0)?;
    assert_eq!(tree.hit_test(Point::new(20.0, 20.0))?, Some(cover));
    Ok(())
}
