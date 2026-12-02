//! Mounted-tree tests for switch motion, checkbox attenuation, and multi-select chips.

use super::*;
use oxiview_base::Color;
use oxiview_core::{CheckedState, ReducedMotionPolicy, SemanticRole};
use std::{error::Error, time::Duration};

fn knob_left(tree: &mut UiTree) -> Result<f64, Box<dyn Error>> {
    let (rect, transform) = fills(tree, LinearPalette::light().on_accent)?
        .into_iter()
        .next()
        .ok_or("missing thumb fill")?;
    Ok(transform.transform_point(rect.origin()).x())
}

#[test]
fn switch_timed_motion_moves_rendered_thumb_and_reduced_motion_snaps() -> Result<(), Box<dyn Error>>
{
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(true)?;
    let switch = Toggle::default();
    let id = tree.mount(
        tree.root(),
        switch.view("Follow", typography(), ToggleKind::Switch, false, |_| {}),
    )?;
    let track = tree.children(id)?[0];
    assert_eq!(tree.style(track)?.layout.border_width, Edges::all(1.));
    assert_eq!(
        tree.style(track)?.border_radii,
        oxiview_base::CornerRadii::uniform(9.)
    );
    let motion = tree.children(track)?[0];
    let knob = tree.children(motion)?[0];
    let [shadow] = tree.style(knob)?.box_shadow.as_slice() else {
        return Err("expected a single switch thumb shadow".into());
    };
    assert_eq!(shadow.color, Color::from_rgba8(0, 0, 0, 0x33));
    assert_eq!((shadow.offset_y, shadow.blur), (1., 2.));
    let off = knob_left(&mut tree)?;
    switch.set_checked(&mut tree, ToggleKind::Switch, true)?;
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::ZERO)?;
    assert_eq!(knob_left(&mut tree)?, off);
    tree.advance_style_transitions(Duration::from_millis(90))?;
    let halfway = knob_left(&mut tree)? - off;
    assert!((8.9..9.1).contains(&halfway));
    tree.advance_style_transitions(Duration::from_millis(180))?;
    assert_eq!(knob_left(&mut tree)?, off + 12.);
    assert!(!tree.frame_demand().style_animation);

    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    switch.set_checked(&mut tree, ToggleKind::Switch, false)?;
    assert_eq!(knob_left(&mut tree)?, off);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn checkbox_disabled_state_attenuates_only_the_group() -> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(false)?;
    let checkbox = Toggle::default();
    let id = tree.mount(
        tree.root(),
        checkbox.view("Match", typography(), ToggleKind::Checkbox, true, |_| {}),
    )?;
    checkbox.set_enabled(&mut tree, false)?;
    for child in tree.children(id)? {
        assert!(tree.interaction_state(*child)?.disabled);
        assert_eq!(tree.style(*child)?.opacity, 1.);
    }
    let painted = tree.paint(VIEWPORT, 1.)?;
    let scene = painted.scene.encode(painted.root)?;
    let opacities: Vec<_> = scene
        .nodes
        .iter()
        .filter_map(|node| {
            if let EncodedNode::BeginOpacity(value) = node {
                Some(*value)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(opacities, [LinearMetrics::DISABLED_OPACITY]);
    Ok(())
}

#[test]
fn filter_chip_signal_activation_and_appearance_share_one_checked_value()
-> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(false)?;
    let selected = oxiview_reactive::signal(false)?;
    let category = Color::from_rgba8(0x45, 0x80, 0xbd, 255);
    let chip = FilterChip::default();
    let id = tree.mount(
        tree.root(),
        chip.bound_view("Info", typography(), Some(category), selected),
    )?;
    tree.layout(VIEWPORT)?;
    assert_eq!(chip.node(), Some(id));
    assert_eq!(tree.style(id)?.background, LinearPalette::light().elevated);
    let dot = tree.children(id)?[0];
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert!(selected.get()?);
    let semantics = tree.semantics(id)?.ok_or("missing chip semantics")?;
    assert_eq!(semantics.label, "Info");
    assert_eq!(semantics.role, SemanticRole::Checkbox);
    assert_eq!(semantics.checked, Some(CheckedState::Checked));
    assert_eq!(tree.style(id)?.background, LinearPalette::light().container);
    assert!(tree.style(id)?.box_shadow.is_empty());
    assert_eq!(tree.style(dot)?.opacity, 1.);
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().container);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().border_strong
    );
    tree.focus(id)?;
    chip.set_enabled(&mut tree, false)?;
    assert_ne!(tree.focused_node(), Some(id));
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    assert!(selected.get()?);
    assert_eq!(tree.style(id)?.opacity, LinearMetrics::DISABLED_OPACITY);
    assert!(tree.style(id)?.box_shadow.is_empty());
    selected.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(
        tree.semantics(id)?.and_then(|sem| sem.checked),
        Some(CheckedState::Unchecked)
    );
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().border_subtle
    );
    Ok(())
}

#[test]
fn filter_chip_marker_and_compact_height_follow_the_layout() -> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let category = LinearPalette::light().diff_add_accent;
    let id = tree.mount(
        tree.root(),
        FilterChip::default().view("Info", typography(), Some(category), false, |_| {}),
    )?;
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(id)?.size().height(), 26.);
    let layout = &tree.style(id)?.layout;
    assert_eq!(
        (layout.padding.left, layout.padding.right),
        (px(9.), px(9.))
    );
    assert_eq!(layout.column_gap, px(5.));
    let dot = tree.children(id)?[0];
    assert_eq!(tree.bounds(dot)?.size(), Size::new(6., 6.));
    assert!(!tree.style(dot)?.hit_test);
    assert_eq!(tree.style(dot)?.background, category);
    assert_eq!(tree.style(dot)?.opacity, 0.45);
    let plain = FilterChip::default();
    let plain_id = tree.mount(
        tree.root(),
        plain
            .view("Trace", typography(), None, true, |_| {})
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    height: Some(px(24.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    assert_eq!(tree.children(plain_id)?.len(), 1);
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(plain_id)?.size().height(), 24.);
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn filter_chip_pointer_on_dot_and_space_toggle_the_same_filter() -> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let selected = oxiview_reactive::signal(false)?;
    let chip = FilterChip::default();
    let id = tree.mount(
        tree.root(),
        chip.bound_view(
            "Info",
            typography(),
            Some(LinearPalette::light().accent),
            selected,
        ),
    )?;
    tree.layout(VIEWPORT)?;
    let dot = tree.children(id)?[0];
    let position = point(tree.bounds(dot)?, Point::new(3., 3.));
    send(&mut tree, pointer(position, true))?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(tree.focused_node(), Some(id));
    assert!(selected.get()?);
    send(&mut tree, key(KeyCode::Space, true))?;
    send(&mut tree, key(KeyCode::Space, false))?;
    assert!(!selected.get()?);
    Ok(())
}

#[test]
fn filter_chip_selection_changes_text_color_and_preserves_compact_metrics()
-> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let chip = FilterChip::default();
    let id = tree.mount(
        tree.root(),
        chip.view("WARN", typography(), None, false, |_| {}),
    )?;
    let label = tree.children(id)?[0];
    let expected = TextStyle {
        font_size: 11.5,
        weight: 500,
        ..typography()
    };
    let width = tree
        .text_system()
        .borrow_mut()
        .layout("WARN", &expected, None)?
        .size()
        .width();
    for selected in [false, true] {
        chip.set_checked(&mut tree, selected)?;
        let painted = tree.paint(VIEWPORT, 8.)?;
        assert_eq!(tree.text_size(label)?.width(), width);
        let palette = tree.linear_palette();
        let color = if selected {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        assert!(painted.scene.encode(painted.root)?.nodes.iter().any(|draw| matches!(draw,
            EncodedNode::Draw { primitive: Primitive::Glyph(glyph), .. } if glyph.color == color
        )));
    }
    Ok(())
}
