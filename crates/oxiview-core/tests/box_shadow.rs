//! Exercises shadow geometry, retained draw replacement, and motion through the mounted tree.

use oxiview_base::{Color, CornerRadii, Point, Rect, Size};
use oxiview_core::{ReducedMotionPolicy, UiTree};
use oxiview_scene::{Brush, Clip, EncodedNode, FillRule, Primitive};
use oxiview_style::{
    BoxShadow, Edges, LayoutStyle, Length, Overflow, Style,
    motion::{Easing, MotionSpec},
};
use oxiview_window::PaintedScene;
use std::time::Duration;

const VIEWPORT: Size = Size::new(120.0, 80.0);
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn box_style() -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(40.0),
            height: Length::Points(20.0),
            ..LayoutStyle::default()
        },
        background: Color::from_rgba8(255, 255, 255, 255),
        border_radii: CornerRadii::uniform(3.0),
        ..Style::default()
    }
}

fn shadow(blur: f64) -> BoxShadow {
    BoxShadow {
        color: Color::from_rgba8(18, 19, 22, 13),
        offset_x: 0.0,
        offset_y: 1.0,
        blur,
        spread: 0.0,
        inset: false,
    }
}

fn shadows(scene: &PaintedScene) -> Result<Vec<(Rect, CornerRadii, Color)>, oxiview_scene::Error> {
    let ink = shadow(0.0).color.to_srgb();
    Ok(scene
        .scene
        .encode(scene.root)?
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, radii, Brush::Solid(color)),
                ..
            } if color.to_srgb()[..3] == ink[..3] => Some((rect, radii, color)),
            _ => None,
        })
        .collect())
}

#[test]
fn shadow_sharp_lip_precedes_background_and_respects_ancestor_clip_and_group_opacity() -> TestResult
{
    let mut tree = UiTree::new()?;
    let parent = tree.append(
        tree.root(),
        Style {
            overflow: Overflow::Clip,
            ..box_style()
        },
    )?;
    let style = Style {
        opacity: 0.5,
        box_shadow: vec![shadow(0.0)],
        border_color: Color::from_rgba8(1, 2, 3, 45),
        layout: LayoutStyle {
            border_width: Edges::all(1.0),
            ..box_style().layout
        },
        ..box_style()
    };
    let child = tree.append(parent, style.clone())?;
    let painted = tree.paint(VIEWPORT, 1.0)?;
    let nodes = painted.scene.encode(painted.root)?.nodes;
    let scope = nodes
        .windows(5)
        .find(|ops| matches!(ops.first(), Some(EncodedNode::BeginOpacity(0.5))));
    let Some(
        [
            _,
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, radii, Brush::Solid(ink)),
                clips,
                ..
            },
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(bg)),
                ..
            },
            EncodedNode::Draw {
                primitive: Primitive::Stroke(_, _, _, Brush::Solid(border)),
                ..
            },
            EncodedNode::EndOpacity,
        ],
    ) = scope
    else {
        return Err("isolated shadow, background and border must paint in order".into());
    };
    assert_eq!(
        (*rect, *radii, *ink),
        (
            Rect::new(0.0, 1.0, 40.0, 21.0),
            style.border_radii,
            shadow(0.0).color
        )
    );
    assert_eq!((*bg, *border), (style.background, style.border_color));
    assert_eq!(clips.len(), 1);
    assert_ne!(tree.hit_test(Point::new(20.0, 20.5))?, Some(child));
    Ok(())
}

#[test]
fn shadow_edits_reuse_scene_and_composite_to_the_requested_center_alpha() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = box_style();
    let child = tree.append(tree.root(), style.clone())?;
    let first = tree.paint(VIEWPORT, 1.0)?;
    let before = tree.diagnostics();
    for alpha in [13, 255] {
        let mut blurred = shadow(2.0);
        blurred.color = Color::from_rgba8(18, 19, 22, alpha);
        blurred.spread = 1.0;
        style.box_shadow = vec![blurred];
        assert!(tree.set_style(child, style.clone())?);
        let layers = shadows(&tree.paint(VIEWPORT, 1.0)?)?;
        assert_eq!(layers.len(), 5);
        assert_eq!(layers[0].0, Rect::new(-3.0, -2.0, 43.0, 24.0));
        assert_eq!(layers[4].0, Rect::new(-1.0, 0.0, 41.0, 22.0));
        assert_eq!(layers[0].1, CornerRadii::uniform(6.0));
        assert_eq!(layers[4].1, CornerRadii::uniform(4.0));
        let target = f64::from(blurred.color.to_srgb()[3]);
        assert!(f64::from(layers[0].2.to_srgb()[3]) < target);
        let remaining = layers
            .iter()
            .map(|(_, _, ink)| 1.0 - f64::from(ink.to_srgb()[3]))
            .product::<f64>();
        assert!((1.0 - remaining - target).abs() < 1e-7);
    }
    style.box_shadow = vec![shadow(0.0)];
    tree.set_style(child, style.clone())?;
    assert_eq!(shadows(&tree.paint(VIEWPORT, 1.0)?)?.len(), 1);
    for hidden in [
        vec![BoxShadow {
            spread: -10.0,
            ..shadow(2.0)
        }],
        vec![BoxShadow {
            color: Color::from_rgba8(18, 19, 22, 0),
            ..shadow(2.0)
        }],
        vec![],
    ] {
        style.box_shadow = hidden;
        tree.set_style(child, style.clone())?;
        assert!(shadows(&tree.paint(VIEWPORT, 1.0)?)?.is_empty());
    }
    assert!(shadows(&first)?.is_empty());
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().scene_updates, before.scene_updates + 6);
    Ok(())
}

#[test]
fn shadow_count_changes_preserve_child_order_across_stacking_context_reflow() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut parent_style = box_style();
    let parent = tree.append(tree.root(), parent_style.clone())?;
    tree.append(parent, box_style())?;
    tree.paint(VIEWPORT, 1.0)?;
    for (shadow, expected) in [(vec![shadow(2.0)], 5), (vec![shadow(0.0)], 1), (vec![], 0)] {
        parent_style.box_shadow = shadow;
        tree.set_style(parent, parent_style.clone())?;
        tree.paint(VIEWPORT, 1.0)?;
        parent_style.opacity = 0.5;
        tree.set_style(parent, parent_style.clone())?;
        let snapshot = tree.paint(VIEWPORT, 1.0)?;
        let nodes = snapshot.scene.encode(snapshot.root)?.nodes;
        let start = nodes
            .iter()
            .position(|node| *node == EncodedNode::BeginOpacity(0.5))
            .ok_or("missing parent opacity group")?;
        let scope = &nodes[start + 1..];
        assert_eq!(shadows(&snapshot)?.len(), expected);
        assert_eq!(scope.len(), expected + 3);
        assert!(scope[expected..expected + 2].iter().all(|node| matches!(
            node, EncodedNode::Draw { primitive: Primitive::Fill(_, _, Brush::Solid(ink)), .. }
                if *ink == parent_style.background)));
        assert_eq!(scope.last(), Some(&EncodedNode::EndOpacity));
        parent_style.opacity = 1.0;
        tree.set_style(parent, parent_style.clone())?;
        tree.paint(VIEWPORT, 1.0)?;
    }
    assert_eq!(tree.diagnostics().scene_builds, 1);
    Ok(())
}

#[test]
fn shadow_transition_interpolates_geometry_and_settles_clear_with_reduce_motion() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = box_style();
    style.box_shadow = vec![shadow(0.0)];
    let child = tree.append(tree.root(), style.clone())?;
    tree.paint(VIEWPORT, 1.0)?;
    let spec = MotionSpec::Timed {
        duration: Duration::from_millis(100),
        easing: Easing::Linear,
    };
    style.box_shadow = vec![BoxShadow {
        offset_x: -4.0,
        offset_y: 3.0,
        spread: 2.0,
        ..shadow(4.0)
    }];
    tree.transition_style(child, style.clone(), spec)?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(50))?;
    let middle = BoxShadow {
        offset_x: -2.0,
        offset_y: 2.0,
        spread: 1.0,
        ..shadow(2.0)
    };
    assert_eq!(tree.style(child)?.box_shadow, [middle]);
    let layers = shadows(&tree.paint(VIEWPORT, 1.0)?)?;
    assert_eq!(layers[0].0, Rect::new(-5.0, -1.0, 41.0, 25.0));
    tree.advance_style_transitions(Duration::from_millis(100))?;
    style.box_shadow.clear();
    tree.transition_style(child, style, spec)?;
    tree.advance_style_transitions(Duration::from_millis(110))?;
    tree.advance_style_transitions(Duration::from_millis(160))?;
    let alpha = tree
        .style(child)?
        .box_shadow
        .first()
        .ok_or("missing fade")?
        .color
        .to_srgb()[3];
    assert_eq!(alpha, shadow(4.0).color.to_srgb()[3] * 0.5);
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    assert!(tree.style(child)?.box_shadow.is_empty());
    assert!(shadows(&tree.paint(VIEWPORT, 1.0)?)?.is_empty());
    assert_eq!(tree.diagnostics().scene_builds, 1);
    Ok(())
}

#[test]
fn shadow_stack_orders_outer_and_inset_paints_and_clips_offset_highlight_to_padding() -> TestResult
{
    let mut tree = UiTree::new()?;
    let mut style = box_style();
    style.layout.border_width = Edges::all(1.0);
    let front = BoxShadow::new(Color::from_rgba8(15, 20, 40, 160));
    let back = BoxShadow::new(Color::from_rgba8(40, 20, 15, 90));
    let highlight = BoxShadow {
        inset: true,
        offset_y: 1.0,
        ..BoxShadow::new(Color::from_rgba8(255, 255, 255, 18))
    };
    let ring = BoxShadow {
        inset: true,
        spread: 1.5,
        ..BoxShadow::new(Color::from_rgba8(2, 90, 255, 120))
    };
    let child = tree.append(tree.root(), style.clone())?;
    let content = Color::from_rgba8(190, 40, 100, 255);
    tree.set_content(
        child,
        vec![Primitive::Fill(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            CornerRadii::default(),
            Brush::Solid(content),
        )],
    )?;
    tree.paint(VIEWPORT, 1.0)?;
    let before = tree.diagnostics();
    style.box_shadow = vec![highlight, front, ring, back];
    tree.set_style(child, style.clone())?;
    let paint = tree.paint(VIEWPORT, 1.0)?;
    let nodes = paint.scene.encode(paint.root)?.nodes;
    let colors = stack_colors(&nodes, highlight.color);
    assert_eq!(
        colors,
        [
            back.color,
            front.color,
            style.background,
            ring.color,
            highlight.color,
            style.border_color,
            content
        ]
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

fn stack_colors(nodes: &[EncodedNode], highlight: Color) -> Vec<Color> {
    use oxiview_base::PathCommand;
    let mut colors = Vec::new();
    for node in nodes {
        let EncodedNode::Draw {
            primitive, clips, ..
        } = node
        else {
            continue;
        };
        match primitive {
            Primitive::Fill(_, _, Brush::Solid(color))
            | Primitive::Stroke(_, _, _, Brush::Solid(color))
                if color.to_srgb()[3] > 0.0 =>
            {
                colors.push(*color);
            }
            Primitive::FillPath(path, FillRule::EvenOdd, Brush::Solid(color)) => {
                colors.push(*color);
                assert_eq!(clips.len(), 1);
                assert_eq!(
                    clips[0].shape,
                    Clip::RoundedRect(Rect::new(1.0, 1.0, 39.0, 19.0), CornerRadii::uniform(2.0))
                );
                let contours: Vec<_> = path
                    .commands()
                    .split_inclusive(|command| *command == PathCommand::Close)
                    .collect();
                assert_eq!(contours.len(), 2);
                let bounds = contours[1]
                    .iter()
                    .filter_map(|command| match command {
                        PathCommand::MoveTo(p)
                        | PathCommand::LineTo(p)
                        | PathCommand::CubicTo(_, _, p) => Some(p),
                        _ => None,
                    })
                    .fold(
                        [
                            f64::INFINITY,
                            f64::INFINITY,
                            f64::NEG_INFINITY,
                            f64::NEG_INFINITY,
                        ],
                        |[l, t, r, b], p| [l.min(p.x()), t.min(p.y()), r.max(p.x()), b.max(p.y())],
                    );
                let expected = if *color == highlight {
                    [1.0, 2.0, 39.0, 20.0]
                } else {
                    [2.5, 2.5, 37.5, 17.5]
                };
                assert_eq!(bounds, expected);
            }
            _ => {}
        }
    }
    colors
}

#[test]
fn inset_blur_uses_five_clipped_rings_and_clears_from_the_retained_scene() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = box_style();
    let child = tree.append(tree.root(), style.clone())?;
    tree.paint(VIEWPORT, 1.0)?;
    let before = tree.diagnostics();
    let ring = BoxShadow {
        inset: true,
        spread: 1.5,
        ..shadow(0.0)
    };
    style.box_shadow = vec![BoxShadow { blur: 3.0, ..ring }];
    tree.set_style(child, style.clone())?;
    let paint = tree.paint(VIEWPORT, 1.0)?;
    let layers: Vec<_> = paint
        .scene
        .encode(paint.root)?
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::FillPath(_, FillRule::EvenOdd, Brush::Solid(color)),
                clips,
                ..
            } => Some((color, clips)),
            _ => None,
        })
        .collect();
    assert_eq!(layers.len(), 5);
    assert!(layers.iter().all(|(_, clips)| clips.len() == 1));
    let opacity = 1.0
        - layers
            .iter()
            .map(|(ink, _)| 1.0 - f64::from(ink.to_srgb()[3]))
            .product::<f64>();
    assert!((opacity - f64::from(ring.color.to_srgb()[3])).abs() < 1e-7);
    style.box_shadow.clear();
    tree.set_style(child, style)?;
    let paint = tree.paint(VIEWPORT, 1.0)?;
    assert!(
        paint
            .scene
            .encode(paint.root)?
            .nodes
            .iter()
            .all(|node| !matches!(
                node,
                EncodedNode::Draw {
                    primitive: Primitive::FillPath(..),
                    ..
                }
            ))
    );
    assert_eq!(tree.diagnostics().scene_builds, before.scene_builds);
    assert_eq!(tree.diagnostics().layout_passes, before.layout_passes);
    Ok(())
}

#[test]
fn shadow_transition_pairs_layers_by_index_and_fades_new_geometry_in_place() -> TestResult {
    let mut tree = UiTree::new()?;
    let first = BoxShadow {
        offset_x: 1.0,
        ..shadow(0.0)
    };
    let second = BoxShadow {
        offset_x: 5.0,
        inset: true,
        ..shadow(0.0)
    };
    let mut style = Style {
        box_shadow: vec![first, second],
        ..box_style()
    };
    let child = tree.append(tree.root(), style.clone())?;
    tree.paint(VIEWPORT, 1.0)?;
    let third = BoxShadow {
        offset_x: -3.0,
        blur: 4.0,
        ..shadow(0.0)
    };
    style.box_shadow = vec![
        BoxShadow {
            offset_x: 3.0,
            ..first
        },
        BoxShadow {
            offset_x: 9.0,
            ..second
        },
        third,
    ];
    tree.transition_style(
        child,
        style.clone(),
        MotionSpec::Timed {
            duration: Duration::from_millis(100),
            easing: Easing::Linear,
        },
    )?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(50))?;
    let sampled = &tree.style(child)?.box_shadow;
    assert_eq!(sampled.len(), 3);
    assert_eq!(sampled[0].offset_x, 2.0);
    assert_eq!(sampled[1].offset_x, 7.0);
    assert!(sampled[1].inset);
    assert_eq!(
        (sampled[2].offset_x, sampled[2].blur),
        (third.offset_x, third.blur)
    );
    assert_eq!(
        sampled[2].color.to_srgb()[3],
        third.color.to_srgb()[3] * 0.5
    );
    tree.advance_style_transitions(Duration::from_millis(100))?;
    assert_eq!(tree.style(child)?.box_shadow, style.box_shadow);
    Ok(())
}
