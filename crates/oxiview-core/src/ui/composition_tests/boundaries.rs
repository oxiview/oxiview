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

#[test]
fn surface_tracks_the_border_box_while_scroll_only_changes_placement() -> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    let viewport = tree.append(tree.root(), absolute(6., 8., 110., 94.))?;
    tree.set_scroll_content_extent(viewport, Size::new(110., 240.))?;
    let panel = tree.mount(
        viewport,
        node().style(absolute(5., 22., 80., 60.)).surface_boundary(),
    )?;
    let child = tree.append(panel, absolute(4., 6., 24., 12.))?;
    let layer = tree.node_layer(panel).unwrap();
    assert_eq!(tree.enclosing_layer(child), Some(layer));
    let first = tree.paint(VIEWPORT, 2.)?;
    let rect = tree.layout_bounds(panel)?;
    let surface = first.scene.children(Some(group(&tree, panel)))?[0];
    assert_eq!(
        first.scene.content(surface)?,
        &NodeKind::SurfaceLayer { id: layer, rect }
    );
    let encoded = first.scene.encode(first.root)?;
    let initial = &encoded.repaint_boundaries()[0];
    assert_eq!(initial.surface, Some(rect));
    assert_eq!(initial.clips.len(), 1);
    let before = tree.diagnostics();
    tree.set_scroll_offset(viewport, Point::new(0., 11.5))?;
    let moved = tree.paint(VIEWPORT, 2.)?;
    let moved = moved.scene.encode(moved.root)?;
    let shifted = &moved.repaint_boundaries()[0];
    assert_eq!(shifted.surface, initial.surface);
    assert_eq!(shifted.subtree_revision, initial.subtree_revision);
    assert_eq!(shifted.transform.coefficients(), [2., 0., 0., 2., 0., -23.]);

    tree.set_content(
        child,
        vec![Primitive::Fill(
            Rect::new(0., 0., 18., 8.),
            CornerRadii::default(),
            Brush::Solid(red()),
        )],
    )?;
    let changed = tree.paint(VIEWPORT, 2.)?;
    let changed = changed.scene.encode(changed.root)?;
    assert_ne!(
        changed.repaint_boundaries()[0].subtree_revision,
        shifted.subtree_revision
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);

    tree.set_style(panel, absolute(5., 19., 97., 53.))?;
    let resized = tree.paint(VIEWPORT, 2.)?;
    let resized = resized.scene.encode(resized.root)?;
    let updated = &resized.repaint_boundaries()[0];
    assert_eq!(updated.id, layer);
    assert_eq!(updated.surface, Some(tree.layout_bounds(panel)?));
    assert_ne!(updated.surface, initial.surface);
    Ok(())
}

#[test]
fn last_layer_declaration_wins_and_surface_does_not_leak_on_slot_reuse() -> Result<(), UiError> {
    let mut tree = UiTree::new()?;
    let ordinary = LayerId::allocate();
    let panel = tree.mount(
        tree.root(),
        node()
            .style(absolute(0., 0., 45., 30.))
            .layer(ordinary)
            .surface_boundary()
            .surface_boundary(),
    )?;
    let first = tree.paint(VIEWPORT, 1.)?;
    let encoded = first.scene.encode(first.root)?;
    let [boundary] = encoded.repaint_boundaries() else {
        panic!("expected exactly one surface")
    };
    assert_ne!(boundary.id, ordinary);
    assert_eq!(boundary.surface, Some(tree.layout_bounds(panel)?));
    tree.remove(panel)?;
    assert!(tree.node_layer(panel).is_none());
    assert!(tree.visual.layers.surfaces.is_empty());

    let replacement = tree.mount(
        tree.root(),
        node()
            .style(absolute(0., 0., 45., 30.))
            .surface_boundary()
            .layer(ordinary),
    )?;
    assert_eq!(panel.slot, replacement.slot);
    let last = tree.paint(VIEWPORT, 1.)?;
    let encoded = last.scene.encode(last.root)?;
    let [boundary] = encoded.repaint_boundaries() else {
        panic!("expected exactly one repaint boundary")
    };
    assert_eq!(boundary.id, ordinary);
    assert_eq!(boundary.surface, None);
    Ok(())
}
