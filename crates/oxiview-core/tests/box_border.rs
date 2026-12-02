//! Verifies independently sized box borders through mounted layout, motion, and Scene updates.

use oxiview_base::{Color, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_core::{ScrollAxes, UiTree};
use oxiview_scene::{Brush, Clip, EncodedNode, FillRule, NodeId, NodeKind, Primitive};
use oxiview_style::{
    Edges, LayoutStyle, Length, Style,
    motion::{Easing, MotionSpec},
};
use oxiview_window::PaintedScene;
use std::time::Duration;

type TestResult = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(100.0, 60.0);
const BORDER: Edges<f64> = Edges {
    left: 2.0,
    right: 4.0,
    top: 3.0,
    bottom: 5.0,
};

fn ink() -> Color {
    Color::from_rgba8(34, 80, 210, 120)
}

fn style(border: Edges<f64>, radii: CornerRadii) -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(SIZE.width()),
            height: Length::Points(SIZE.height()),
            border_width: border,
            ..Default::default()
        },
        border_radii: radii,
        border_color: ink(),
        ..Default::default()
    }
}

fn border_draws(
    snapshot: &PaintedScene,
    ink: Color,
) -> Result<Vec<(NodeId, Primitive)>, oxiview_scene::Error> {
    let mut draws = Vec::new();
    let mut stack = vec![snapshot.root];
    while let Some(id) = stack.pop() {
        if let NodeKind::Draw(primitive) = snapshot.scene.content(id)?
            && matches!(
                primitive, Primitive::Fill(_, _, Brush::Solid(color))
                | Primitive::FillPath(_, _, Brush::Solid(color))
                | Primitive::Stroke(_, _, _, Brush::Solid(color)) if *color == ink
            )
        {
            draws.push((id, primitive.clone()));
        }
        stack.extend(snapshot.scene.children(Some(id))?.iter().rev());
    }
    Ok(draws)
}

#[test]
fn square_border_uses_disjoint_strips_and_omits_zero_width_edges() -> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut widths = BORDER;
    widths.left = 0.0;
    tree.set_style(root, style(widths, CornerRadii::default()))?;
    let snapshot = tree.paint(SIZE, 1.0)?;
    let draws = border_draws(&snapshot, ink())?;
    let strips = [
        Rect::new(0.0, 0.0, 100.0, 3.0),
        Rect::new(0.0, 55.0, 100.0, 60.0),
        Rect::new(96.0, 3.0, 100.0, 55.0),
    ];
    assert_eq!(draws.len(), strips.len());
    for ((_, draw), strip) in draws.into_iter().zip(strips) {
        assert_eq!(
            draw,
            Primitive::Fill(strip, CornerRadii::default(), Brush::Solid(ink()))
        );
    }
    tree.set_style(root, style(Edges::all(0.0), CornerRadii::uniform(9.0)))?;
    assert!(border_draws(&tree.paint(SIZE, 1.0)?, ink())?.is_empty());
    Ok(())
}

#[test]
fn uniform_border_keeps_background_and_clipped_center_stroke_adjacent() -> TestResult {
    let mut tree = UiTree::new()?;
    let radii = CornerRadii::uniform(8.0);
    tree.set_style(tree.root(), style(Edges::all(4.0), radii))?;
    let snapshot = tree.paint(SIZE, 1.0)?;
    let outer = Rect::from_origin_size(Point::default(), SIZE);
    let encoded = snapshot.scene.encode(snapshot.root)?;
    let [
        EncodedNode::Draw {
            primitive: Primitive::Fill(background, corners, _),
            ..
        },
        EncodedNode::Draw {
            primitive: Primitive::Stroke(center, inner, width, _),
            clips,
            ..
        },
    ] = encoded.nodes.as_slice()
    else {
        return Err("expected adjacent background and uniform border".into());
    };
    assert_eq!((*background, *corners, *width), (outer, radii, 4.0));
    assert_eq!(
        (*center, *inner),
        (Rect::new(2.0, 2.0, 98.0, 58.0), CornerRadii::uniform(6.0))
    );
    assert_eq!(clips.len(), 1);
    assert_eq!(clips[0].shape, Clip::RoundedRect(outer, radii));
    Ok(())
}

#[test]
fn rounded_border_reuses_ring_draw_for_color_changes_and_restores_it_after_transparency()
-> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut style = style(BORDER, CornerRadii::new(11.0, 12.0, 13.0, 14.0));
    tree.set_style(root, style.clone())?;
    let original = tree.paint(SIZE, 1.0)?;
    let before = tree.diagnostics();
    let draws = border_draws(&original, ink())?;
    let [(id, Primitive::FillPath(path, FillRule::EvenOdd, _))] = draws.as_slice() else {
        return Err("expected one even-odd border ring".into());
    };
    let contours: Vec<_> = path
        .commands()
        .split_inclusive(|command| *command == PathCommand::Close)
        .collect();
    assert_eq!(contours.len(), 2);
    for (contour, sign) in contours.iter().zip([1.0, -1.0]) {
        let points: Vec<_> = contour
            .iter()
            .filter_map(|command| match command {
                PathCommand::MoveTo(p) | PathCommand::LineTo(p) | PathCommand::CubicTo(_, _, p) => {
                    Some(p)
                }
                _ => None,
            })
            .collect();
        let area: f64 = points
            .windows(2)
            .map(|p| p[0].x() * p[1].y() - p[0].y() * p[1].x())
            .sum();
        assert!(sign * area > 0.0);
        assert_eq!(contour.last(), Some(&PathCommand::Close));
    }
    style.border_color = Color::from_rgba8(40, 190, 110, 64);
    tree.set_style(root, style.clone())?;
    let recolored = tree.paint(SIZE, 1.0)?;
    assert_eq!(
        recolored.scene.content(*id)?,
        &NodeKind::Draw(Primitive::FillPath(
            path.clone(),
            FillRule::EvenOdd,
            Brush::Solid(style.border_color)
        ))
    );
    style.border_color = Color::from_rgba8(40, 190, 110, 0);
    tree.set_style(root, style.clone())?;
    let hidden = tree.paint(SIZE, 1.0)?;
    assert!(hidden.scene.content(*id).is_err());
    assert!(border_draws(&hidden, style.border_color)?.is_empty());
    style.border_color = ink();
    tree.set_style(root, style)?;
    assert_eq!(
        border_draws(&tree.paint(SIZE, 1.0)?, ink())?[0].1,
        draws[0].1
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn scroll_clip_content_and_motion_use_each_border_edge() -> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut box_style = style(BORDER, CornerRadii::new(11.0, 12.0, 13.0, 14.0));
    tree.set_style(root, box_style.clone())?;
    tree.set_auto_scroll(root, ScrollAxes::BOTH)?;
    let child = Style {
        layout: LayoutStyle {
            width: Length::Points(120.0),
            height: Length::Points(100.0),
            flex_shrink: 0.0,
            ..Default::default()
        },
        ..Default::default()
    };
    tree.append(root, child)?;
    let snapshot = tree.paint(SIZE, 1.0)?;
    let inner = Rect::new(2.0, 3.0, 96.0, 55.0);
    assert_eq!(tree.scroll_viewport_bounds(root)?, inner);
    let scroll = tree.scroll_state(root)?;
    assert_eq!(scroll.viewport, inner.size());
    assert_eq!(scroll.content, Size::new(120.0, 100.0));
    assert_eq!(scroll.max_offset, Point::new(26.0, 48.0));
    let clip = Clip::RoundedRect(inner, CornerRadii::new(8.0, 8.0, 8.0, 9.0));
    let encoded = snapshot.scene.encode(snapshot.root)?;
    assert!(encoded.nodes.iter().any(|op| matches!(op, EncodedNode::Draw {clips,..} if clips.iter().any(|item| item.shape == clip))));
    box_style.layout.border_width = Edges {
        left: 8.0,
        right: 2.0,
        top: 13.0,
        bottom: 1.0,
    };
    tree.transition_style(
        root,
        box_style,
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(50))?;
    assert_eq!(
        tree.style(root)?.layout.border_width,
        Edges {
            left: 5.0,
            right: 3.0,
            top: 8.0,
            bottom: 3.0
        }
    );
    Ok(())
}

#[test]
fn narrow_padding_box_clips_ring_content_and_hits_to_outer_circle() -> TestResult {
    let mut tree = UiTree::new()?;
    let size = Size::new(40.0, 40.0);
    let root = tree.root();
    let mut circle = style(
        Edges {
            right: 32.0,
            ..Edges::default()
        },
        CornerRadii::uniform(20.0),
    );
    circle.layout.width = Length::Points(40.0);
    circle.layout.height = Length::Points(40.0);
    circle.overflow = oxiview_style::Overflow::Clip;
    tree.set_style(root, circle)?;
    let child_ink = Color::from_rgba8(190, 40, 80, 255);
    let child = tree.append(
        root,
        Style {
            background: child_ink,
            layout: LayoutStyle {
                width: Length::Points(8.0),
                height: Length::Points(40.0),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    let snapshot = tree.paint(size, 1.0)?;
    let encoded = snapshot.scene.encode(snapshot.root)?;
    let outer = Clip::RoundedRect(
        Rect::from_origin_size(Point::default(), size),
        CornerRadii::uniform(20.0),
    );
    let inner = Clip::RoundedRect(
        Rect::new(0.0, 0.0, 8.0, 40.0),
        CornerRadii::new(8.0, 0.0, 0.0, 8.0),
    );
    let mut ring_found = false;
    let mut child_found = false;
    for node in encoded.nodes {
        if let EncodedNode::Draw {
            primitive, clips, ..
        } = node
        {
            match primitive {
                Primitive::FillPath(_, FillRule::EvenOdd, _) => {
                    assert_eq!(clips.len(), 1);
                    assert_eq!(clips[0].shape, outer);
                    ring_found = true;
                }
                Primitive::Fill(_, _, Brush::Solid(ink)) if ink == child_ink => {
                    assert_eq!(clips.len(), 2);
                    assert_eq!((&clips[0].shape, &clips[1].shape), (&outer, &inner));
                    child_found = true;
                }
                _ => {}
            }
        }
    }
    assert!(ring_found && child_found);
    assert_ne!(tree.hit_test(Point::new(5.0, 2.0))?, Some(child));
    assert_eq!(tree.hit_test(Point::new(5.0, 20.0))?, Some(child));
    Ok(())
}
