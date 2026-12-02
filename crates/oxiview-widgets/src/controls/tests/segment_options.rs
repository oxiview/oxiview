//! Value-backed segment selection through mounted input, focus, and accessibility.

use super::*;
use crate::{IconName, SegmentOption, Segmented};
use oxiview_core::{CheckedState, SemanticRole};
use oxiview_reactive::signal;
use std::error::Error;

#[test]
fn segmented_three_and_four_options_wrap_and_skip_disabled_items() -> Result<(), Box<dyn Error>> {
    let labels = ["Day", "Week", "Month", "Year"];
    for count in [3, 4] {
        let mut tree = UiTree::with_text_system(system()?)?;
        tree.set_state_transitions_enabled(false)?;
        let selection = signal(labels[0])?;
        let options = labels[..count]
            .iter()
            .enumerate()
            .map(|(index, &title)| SegmentOption::new(title, title).disabled(index == 1))
            .collect();
        let choice = Segmented::from_options(selection, options);
        let group = tree.mount(tree.root(), choice.selection_view("Range", typography())?)?;
        assert_eq!(
            tree.semantics(group)?.ok_or("missing group")?.role,
            SemanticRole::RadioGroup
        );
        let first = choice.node(0).ok_or("missing first option")?;
        let disabled = choice.node(1).ok_or("missing disabled option")?;
        assert!(tree.interaction_state(disabled)?.disabled);
        assert!(!tree.invoke_action(disabled, ACTIVATE)?);
        click_center(&mut tree, disabled)?;
        assert_eq!(selection.get()?, labels[0]);
        tree.clear_focus()?;
        send(&mut tree, key(KeyCode::Tab, true))?;
        assert_eq!(tree.focused_node(), Some(first));
        let last = count - 1;
        tree.focus(choice.node(last).ok_or("missing last option")?)?;
        send(&mut tree, key(KeyCode::Home, true))?;
        assert_eq!(tree.focused_node(), Some(first));
        for (code, index) in [
            (KeyCode::ArrowLeft, last),
            (KeyCode::ArrowRight, 0),
            (KeyCode::ArrowDown, 2),
            (KeyCode::ArrowUp, 0),
            (KeyCode::End, last),
            (KeyCode::Home, 0),
        ] {
            send(&mut tree, key(code, true))?;
            assert_eq!(selection.get()?, labels[index]);
            assert_eq!(tree.focused_node(), choice.node(index));
            send(&mut tree, key(KeyCode::Tab, true))?;
            assert_eq!(tree.focused_node(), choice.node(index));
            for (item, title) in labels[..count].iter().enumerate() {
                let id = choice.node(item).ok_or("missing option")?;
                let semantics = tree.semantics(id)?.ok_or("missing radio")?;
                assert_eq!(
                    (&semantics.role, semantics.label.as_str()),
                    (&SemanticRole::Radio, *title)
                );
                assert_eq!(semantics.selected, Some(item == index));
                assert_eq!(semantics.checked, Some(CheckedState::from(item == index)));
            }
        }
        choice.set_enabled(&mut tree, false)?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        assert!(tree.interaction_state(first)?.disabled);
        assert_eq!(tree.style(group)?.opacity, LinearMetrics::DISABLED_OPACITY);
        assert_eq!(tree.style(disabled)?.opacity, 1.);
        choice.set_enabled(&mut tree, true)?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        assert!(!tree.interaction_state(first)?.disabled);
        assert!(tree.interaction_state(disabled)?.disabled);
        assert_eq!(
            tree.style(disabled)?.opacity,
            LinearMetrics::DISABLED_OPACITY
        );
    }
    Ok(())
}

#[test]
fn segmented_two_value_constructor_activates_with_space_and_enter() -> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let selected = signal("raw")?;
    let choice = Segmented::new(selected, "raw", "Source", "html", "Preview");
    tree.mount(
        tree.root(),
        choice.selection_view("Preview mode", typography())?,
    )?;
    for (index, code, expected) in [(1, KeyCode::Space, "html"), (0, KeyCode::Enter, "raw")] {
        let id = choice.node(index).ok_or("missing option")?;
        tree.focus(id)?;
        send(&mut tree, key(code, true))?;
        send(&mut tree, key(code, false))?;
        assert_eq!(selected.get()?, expected);
        assert_eq!(
            tree.semantics(id)?.ok_or("missing radio")?.selected,
            Some(true)
        );
    }
    selected.set("html")?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(tree.focused_node(), choice.node(1));
    Ok(())
}

#[test]
fn segmented_five_options_paint_equal_slots_and_slide_directly_to_distant_values()
-> Result<(), Box<dyn Error>> {
    use oxiview_core::ReducedMotionPolicy;

    let mut tree = UiTree::with_text_system(system()?)?;
    let selected = signal(0_usize)?;
    let options = vec![
        SegmentOption::new(0, "A").icon(IconName::Search),
        SegmentOption::new(1, "Day"),
        SegmentOption::new(2, "Week"),
        SegmentOption::new(3, "Q1"),
        SegmentOption::new(4, "Year"),
    ];
    let choice = Segmented::from_options(selected, options);
    let parent = tree.append(
        tree.root(),
        oxiview_style::Style {
            layout: oxiview_style::LayoutStyle {
                width: px(306.),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    tree.mount(
        parent,
        choice
            .selection_view("Range", typography())?
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(Length::Percent(1.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    tree.layout(VIEWPORT)?;
    let mut slots = Vec::new();
    for index in 0..5 {
        slots.push(tree.bounds(choice.node(index).ok_or("missing slot")?)?);
    }
    for pair in slots.windows(2) {
        assert_eq!(pair[0].size(), pair[1].size());
        assert_eq!(pair[0].edges()[2], pair[1].edges()[0]);
    }
    let ink = oxiview_base::Color::from_rgba8(255, 255, 255, 255);
    assert_eq!(visible_fill(&mut tree, ink)?, slots[0]);
    let frame = tree.paint(VIEWPORT, 1.)?;
    assert!(
        frame
            .scene
            .encode(frame.root)?
            .nodes
            .iter()
            .any(|draw| matches!(
                draw,
                EncodedNode::Draw {
                    primitive: Primitive::StrokePath(..),
                    ..
                }
            ))
    );
    selected.set(4)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    tree.advance_style_transitions(Duration::ZERO)?;
    assert_eq!(visible_fill(&mut tree, ink)?, slots[0]);
    tree.advance_style_transitions(Duration::from_millis(90))?;
    let midway = visible_fill(&mut tree, ink)?;
    assert!(midway.origin().x() > slots[2].origin().x());
    assert!(midway.origin().x() < slots[4].origin().x());
    tree.advance_style_transitions(Duration::from_millis(180))?;
    assert_eq!(visible_fill(&mut tree, ink)?, slots[4]);
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    let ink = oxiview_base::Color::from_rgba8(0x2c, 0x2f, 0x3a, 255);
    assert_eq!(visible_fill(&mut tree, ink)?, slots[4]);
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    for index in [1, 3, 2] {
        selected.set(index)?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        assert_eq!(visible_fill(&mut tree, ink)?, slots[index]);
        assert!(!tree.frame_demand().style_animation);
    }

    let mut narrow = tree.style(parent)?.clone();
    narrow.layout.width = px(86.);
    tree.set_style(parent, narrow)?;
    selected.set(4)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    tree.layout(VIEWPORT)?;
    let last = tree.bounds(choice.node(4).ok_or("missing last segment")?)?;
    assert_eq!(last.size().width(), 16.);
    assert_eq!(visible_fill(&mut tree, ink)?, last);
    Ok(())
}

#[test]
fn segmented_home_and_end_with_disabled_edges_keep_the_only_available_slot()
-> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let value = signal(0)?;
    let choice = Segmented::from_options(
        value,
        vec![
            SegmentOption::new(0, "Previous").disabled(true),
            SegmentOption::new(1, "Today"),
            SegmentOption::new(2, "Next").disabled(true),
        ],
    );
    tree.mount(tree.root(), choice.selection_view("Range", typography())?)?;
    let available = choice.node(1).ok_or("missing enabled segment")?;
    send(&mut tree, key(KeyCode::Tab, true))?;
    assert_eq!(tree.focused_node(), Some(available));
    for code in [
        KeyCode::Home,
        KeyCode::End,
        KeyCode::ArrowUp,
        KeyCode::ArrowDown,
    ] {
        send(&mut tree, key(code, true))?;
        assert_eq!(value.get()?, 1);
        assert_eq!(tree.focused_node(), Some(available));
    }
    Ok(())
}

#[test]
fn segmented_two_bars_sharing_a_value_keep_the_focused_bar_active() -> Result<(), Box<dyn Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let selected = signal("day")?;
    let choice = Segmented::new(selected, "day", "Day", "week", "Week");
    tree.mount(
        tree.root(),
        choice.selection_view("Header range", typography())?,
    )?;
    let header_day = choice.node(0).ok_or("missing header day")?;
    let header_week = choice.node(1).ok_or("missing header week")?;
    tree.mount(
        tree.root(),
        choice.selection_view("Footer range", typography())?,
    )?;
    let footer_day = choice.node(0).ok_or("missing footer day")?;
    let footer_week = choice.node(1).ok_or("missing footer week")?;
    tree.focus(header_day)?;
    send(&mut tree, key(KeyCode::ArrowRight, true))?;
    assert_eq!(selected.get()?, "week");
    assert_eq!(tree.focused_node(), Some(header_week));
    for node in [header_week, footer_week] {
        assert_eq!(
            tree.semantics(node)?.ok_or("missing radio")?.selected,
            Some(true)
        );
    }
    tree.focus(footer_week)?;
    selected.set("day")?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(tree.focused_node(), Some(footer_day));
    for node in [header_day, footer_day] {
        assert_eq!(
            tree.semantics(node)?.ok_or("missing radio")?.selected,
            Some(true)
        );
    }
    Ok(())
}
