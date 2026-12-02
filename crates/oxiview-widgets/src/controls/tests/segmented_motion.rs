//! Mounted thumb geometry and text shaping on a virtual presentation clock.

use super::*;
use oxiview_core::ReducedMotionPolicy;
use std::error::Error;

fn mounted_choice() -> Result<(UiTree, Segmented, NodeId), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let choice = Segmented::default();
    let parent = tree.append(
        tree.root(),
        oxiview_style::Style {
            layout: oxiview_style::LayoutStyle {
                width: px(200.),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    let group = tree.mount(
        parent,
        choice
            .view("Mode", ["One", "Two"], typography(), |_| {})?
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(Length::Percent(1.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    tree.layout(VIEWPORT)?;
    Ok((tree, choice, group))
}

fn painted_thumb(tree: &mut UiTree) -> Result<Rect, Box<dyn Error>> {
    let color = if tree.linear_palette() == LinearPalette::dark() {
        LinearPalette::dark().container_high
    } else {
        LinearPalette::light().elevated
    };
    let draws = fills(tree, color)?;
    let [(rect, transform)] = draws.as_slice() else {
        return Err("expected a single painted thumb".into());
    };
    Ok(Rect::from_origin_size(
        transform.transform_point(rect.origin()),
        rect.size(),
    ))
}

fn option(tree: &UiTree, choice: &Segmented, index: usize) -> Result<Rect, Box<dyn Error>> {
    Ok(tree.bounds(choice.node(index).ok_or("missing option")?)?)
}

#[test]
fn selection_slides_one_opaque_thumb_for_180ms_and_reverses_in_place() -> Result<(), Box<dyn Error>>
{
    let (mut tree, choice, _) = mounted_choice()?;
    tree.set_state_transitions_enabled(false)?;
    let left = option(&tree, &choice, 0)?;
    let right = option(&tree, &choice, 1)?;
    assert_eq!(painted_thumb(&mut tree)?, left);
    assert!(!tree.frame_demand().style_animation);
    choice.set_selected(&mut tree, 1)?;
    tree.advance_style_transitions(Duration::ZERO)?;
    assert_eq!(painted_thumb(&mut tree)?, left);

    tree.advance_style_transitions(Duration::from_millis(90))?;
    let middle = painted_thumb(&mut tree)?;
    assert_eq!(middle.size(), left.size());
    assert_eq!(middle.origin().y(), left.origin().y());
    assert!(middle.origin().x() > (left.origin().x() + right.origin().x()) / 2.);
    assert!(middle.origin().x() < right.origin().x());
    assert_eq!(option(&tree, &choice, 0)?, left);
    assert_eq!(option(&tree, &choice, 1)?, right);
    choice.set_selected(&mut tree, 0)?;
    assert_eq!(painted_thumb(&mut tree)?, middle);
    tree.advance_style_transitions(Duration::from_millis(180))?;
    assert!(painted_thumb(&mut tree)?.origin().x() < middle.origin().x());
    tree.advance_style_transitions(Duration::from_millis(270))?;
    assert_eq!(painted_thumb(&mut tree)?, left);
    assert!(!tree.frame_demand().style_animation);

    choice.set_selected(&mut tree, 1)?;
    tree.advance_style_transitions(Duration::from_millis(300))?;
    tree.advance_style_transitions(Duration::from_millis(479))?;
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_millis(480))?;
    assert_eq!(painted_thumb(&mut tree)?, right);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn selection_tracks_the_grid_after_resize_and_settles_for_reduce_motion()
-> Result<(), Box<dyn Error>> {
    let (mut tree, choice, group) = mounted_choice()?;
    painted_thumb(&mut tree)?;
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    choice.set_selected(&mut tree, 1)?;
    tree.advance_style_transitions(Duration::ZERO)?;
    tree.advance_style_transitions(Duration::from_millis(40))?;
    assert!(tree.frame_demand().style_animation);
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    assert_eq!(painted_thumb(&mut tree)?, option(&tree, &choice, 1)?);
    assert!(!tree.frame_demand().style_animation);
    let previous = option(&tree, &choice, 1)?;
    let parent = tree.parent(group)?.ok_or("missing toolbar")?;
    let mut style = tree.style(parent)?.clone();
    style.layout.width = px(280.);
    tree.set_style(parent, style)?;
    tree.layout(VIEWPORT)?;
    let resized = option(&tree, &choice, 1)?;
    assert!(resized.origin().x() > previous.origin().x());
    assert_eq!(painted_thumb(&mut tree)?, resized);
    choice.set_selected(&mut tree, 0)?;
    assert_eq!(painted_thumb(&mut tree)?, option(&tree, &choice, 0)?);
    assert!(!tree.frame_demand().style_animation);
    choice.set_enabled(&mut tree, false)?;
    for index in [0, 1] {
        let id = choice.node(index).ok_or("missing option")?;
        assert!(tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.opacity, 1.);
    }
    assert_eq!(tree.style(group)?.opacity, LinearMetrics::DISABLED_OPACITY);
    Ok(())
}

#[test]
fn selecting_a_segment_shapes_its_label_at_weight_600_and_restores_500()
-> Result<(), Box<dyn Error>> {
    let (mut tree, choice, _) = mounted_choice()?;
    let fonts = tree.text_system();
    for index in [0, 1] {
        choice.set_selected(&mut tree, index)?;
        tree.layout(VIEWPORT)?;
        for option in [0, 1] {
            let face = choice.node(option).ok_or("missing option")?;
            let label = *tree.children(face)?.first().ok_or("missing label")?;
            let style = TextStyle {
                font_size: 13.,
                weight: if index == option { 600 } else { 500 },
                ..typography()
            };
            let expected = fonts
                .borrow_mut()
                .layout(&tree.text_source(label)?, &style, None)?
                .size();
            assert_eq!(tree.text_size(label)?.width(), expected.width());
        }
    }
    Ok(())
}

#[test]
fn dark_thumb_paints_its_inner_highlight_after_a_light_selection_change()
-> Result<(), Box<dyn Error>> {
    let (mut tree, choice, _) = mounted_choice()?;
    choice.set_selected(&mut tree, 1)?;
    let highlight = oxiview_base::Color::from_rgba8(255, 255, 255, 0x12);
    for (mode, count) in [(AppearanceMode::Light, 0), (AppearanceMode::Dark, 1)] {
        tree.set_appearance_mode(mode)?;
        let frame = tree.paint(VIEWPORT, 1.)?;
        let paths = frame.scene.encode(frame.root)?.nodes.into_iter().filter(|node| {
            matches!(node, EncodedNode::Draw {
                primitive: Primitive::FillPath(_, oxiview_scene::FillRule::EvenOdd, Brush::Solid(ink)),
                ..
            } if *ink == highlight)
        });
        assert_eq!(paths.count(), count);
    }
    Ok(())
}

#[test]
fn selection_before_the_first_paint_starts_at_the_new_option() -> Result<(), Box<dyn Error>> {
    let (mut tree, choice, _) = mounted_choice()?;
    choice.set_selected(&mut tree, 1)?;
    assert_eq!(painted_thumb(&mut tree)?, option(&tree, &choice, 1)?);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}
