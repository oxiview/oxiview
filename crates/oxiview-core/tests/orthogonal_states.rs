//! Exercises orthogonal state selectors through retained semantics, focus, and pointer input.

use oxiview_base::{Color, Point, Size};
use oxiview_core::{
    CheckedState, EditMode, Editable, FocusPolicy, NodeSemantics, TextStyle, UiTree, View,
    editable_text, node,
};
use oxiview_platform::WindowEvent;
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{Edges, LayoutPatch, Length, Position, StateVariant, StylePatch, Theme};
use std::time::Duration;

type TestResult = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(320.0, 120.0);

fn frame(x: f64, width: f64) -> StylePatch {
    StylePatch {
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            inset: Some(Edges {
                left: Length::Points(x),
                top: Length::Points(0.0),
                ..Default::default()
            }),
            width: Some(Length::Points(width)),
            height: Some(Length::Points(40.0)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn move_pointer(tree: &mut UiTree, x: f64) -> TestResult {
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position: Point::new(x, 10.0),
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    Ok(())
}

fn has_ring(tree: &mut UiTree, color: Color) -> Result<bool, Box<dyn std::error::Error>> {
    let painted = tree.paint(SIZE, 1.0)?;
    Ok(painted
        .scene
        .encode(painted.root)?
        .nodes
        .iter()
        .any(|draw| {
            matches!(draw, EncodedNode::Draw {
            primitive: Primitive::Stroke(_, _, 2.0, Brush::Solid(ink)), ..
        } if *ink == color)
        }))
}

#[test]
fn focus_within_moves_the_editor_highlight_between_retained_ancestors() -> TestResult {
    let mut tree = UiTree::new()?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        "version = 1
        [rules.box]
        border_color = '#111111'
        focus_ring = { color = '#008800', width = 2 }
        [rules.box.focus-within]
        border_color = '#123456'
        focus_ring = { color = '#123456', width = 2 }",
    )?)?;
    let container = |x| node().theme_type("box").style_patch(frame(x, 120.0));
    let left = tree.mount(tree.root(), container(0.0))?;
    let right = tree.mount(tree.root(), container(140.0))?;
    let branch = tree.mount(left, node())?;
    let editor = tree.mount(
        branch,
        editable_text(
            Editable::new("", EditMode::SingleLine),
            TextStyle::default(),
        ),
    )?;
    let sibling = tree.mount(branch, node().focusable(FocusPolicy::Tab))?;
    let left_state = tree.interaction_signal(left)?;
    let active = Color::from_rgba8(0x12, 0x34, 0x56, 255);
    let idle = Color::from_rgba8(0x11, 0x11, 0x11, 255);

    assert!(!has_ring(&mut tree, active)?);
    tree.focus(editor)?;
    for id in [editor, branch, left, tree.root()] {
        assert!(tree.interaction_state(id)?.focus_within);
    }
    assert!(!tree.interaction_state(left)?.focused);
    assert!(left_state.get()?.focus_within);
    assert_eq!(tree.style(left)?.border_color, active);
    assert_eq!(tree.style(right)?.border_color, idle);
    assert!(has_ring(&mut tree, active)?);

    tree.focus(sibling)?;
    assert!(left_state.get()?.focus_within);
    assert!(!tree.interaction_state(editor)?.focus_within);
    tree.reparent(branch, right, 0)?;
    assert_eq!(tree.focused_node(), Some(sibling));
    assert!(!left_state.get()?.focus_within);
    assert_eq!(tree.style(left)?.border_color, idle);
    assert_eq!(tree.style(right)?.border_color, active);

    tree.clear_focus()?;
    for id in [sibling, branch, right, tree.root()] {
        assert!(!tree.interaction_state(id)?.focus_within);
    }
    assert_eq!(tree.style(right)?.border_color, idle);
    assert!(!has_ring(&mut tree, active)?);
    Ok(())
}

#[test]
fn semantic_updates_select_compounds_and_restore_each_independent_state() -> TestResult {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_toml(
        "version = 1
        [rules.chip.checked]
        opacity = 0.5
        [rules.chip.checked.hovered]
        opacity = 0.75
        [rules.chip.disabled]
        opacity = 0.25
        [rules.chip.selected.focused]
        background = '#222222'",
    )?)?;
    let chip = tree.mount(
        tree.root(),
        node()
            .theme_type("chip")
            .style_patch(frame(0.0, 80.0))
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::default().with_checked(CheckedState::Mixed)),
    )?;
    let state = tree.interaction_signal(chip)?;
    assert!(state.get()?.checked);
    assert_eq!(tree.style(chip)?.opacity, 0.5);
    move_pointer(&mut tree, 10.0)?;
    assert_eq!(tree.style(chip)?.opacity, 0.75);
    tree.set_disabled(chip, true)?;
    assert_eq!(tree.style(chip)?.opacity, 0.25);
    tree.set_disabled(chip, false)?;
    tree.set_selected(chip, true)?;
    tree.focus(chip)?;
    assert_eq!(
        tree.style(chip)?.background,
        Color::from_rgba8(34, 34, 34, 255)
    );
    tree.set_checked(chip, false)?;
    assert!(!state.get()?.checked);
    assert!(state.get()?.selected);
    assert_eq!(tree.style(chip)?.opacity, 1.0);

    let sender = tree.command_sender();
    sender.set_semantics(
        chip,
        Some(NodeSemantics::default().with_checked(CheckedState::Checked)),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(state.get()?.checked);
    assert!(!state.get()?.selected);
    assert_eq!(tree.style(chip)?.opacity, 0.75);
    tree.set_semantics(chip, None)?;
    assert!(!state.get()?.checked);
    assert_eq!(tree.style(chip)?.opacity, 1.0);
    Ok(())
}

#[test]
fn invalid_focused_field_paints_a_red_ring_only_while_both_states_match() -> TestResult {
    let mut tree = UiTree::new()?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        "version = 1
        [rules.field.focused]
        focus_ring = { color = '#0000ff', width = 2 }
        [rules.field.invalid.focused]
        focus_ring = { color = '#ff0000', width = 2 }",
    )?)?;
    let field = tree.mount(
        tree.root(),
        node()
            .theme_type("field")
            .focusable(FocusPolicy::Tab)
            .style_patch(frame(0.0, 100.0)),
    )?;
    let red = Color::from_rgba8(255, 0, 0, 255);
    let blue = Color::from_rgba8(0, 0, 255, 255);
    tree.set_invalid(field, true)?;
    assert!(!has_ring(&mut tree, red)?);
    tree.focus(field)?;
    assert!(has_ring(&mut tree, red)?);
    assert!(!has_ring(&mut tree, blue)?);
    tree.set_invalid(field, false)?;
    assert!(has_ring(&mut tree, blue)?);
    assert!(!has_ring(&mut tree, red)?);
    tree.clear_focus()?;
    assert!(!has_ring(&mut tree, blue)?);
    Ok(())
}

fn action(x: f64) -> View {
    node().theme_type("action").style_patch(frame(x, 20.0))
}

#[test]
fn row_hover_reveals_its_action_and_stops_at_the_nearest_nested_group() -> TestResult {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_toml(
        "version = 1
        [rules.action]
        opacity = 0
        [rules.action.group-hovered]
        opacity = 1",
    )?)?;
    let row = tree.mount(
        tree.root(),
        node()
            .interaction_group(true)
            .style_patch(frame(0.0, 180.0)),
    )?;
    let button = tree.mount(row, action(150.0))?;
    let nested = tree.mount(
        row,
        node()
            .interaction_group(true)
            .style_patch(frame(80.0, 50.0)),
    )?;
    let inner = tree.mount(nested, action(20.0))?;
    let observer = tree.interaction_signal(inner)?;
    assert_eq!(tree.style(button)?.opacity, 0.0);
    move_pointer(&mut tree, 10.0)?;
    assert!(tree.interaction_state(row)?.hovered);
    assert!(!tree.interaction_state(button)?.hovered);
    assert_eq!(tree.style(button)?.opacity, 1.0);
    assert!(!observer.get()?.group_hovered);
    assert_eq!(tree.style(inner)?.opacity, 0.0);

    let extra = tree.mount(
        row,
        node()
            .interaction_group(true)
            .style_patch(frame(125.0, 20.0))
            .child(action(0.0)),
    )?;
    let extra_button = tree.children(extra)?[0];
    assert!(tree.interaction_state(extra)?.group_hovered);
    assert!(!tree.interaction_state(extra_button)?.group_hovered);
    assert_eq!(tree.style(extra_button)?.opacity, 0.0);

    move_pointer(&mut tree, 90.0)?;
    assert!(observer.get()?.group_hovered);
    assert_eq!(tree.style(inner)?.opacity, 1.0);
    move_pointer(&mut tree, 10.0)?;
    tree.set_interaction_group(nested, false)?;
    assert!(observer.get()?.group_hovered);
    assert_eq!(tree.style(inner)?.opacity, 1.0);
    tree.reparent(inner, tree.root(), 0)?;
    assert!(!observer.get()?.group_hovered);
    assert_eq!(tree.style(inner)?.opacity, 0.0);
    move_pointer(&mut tree, 240.0)?;
    assert_eq!(tree.style(button)?.opacity, 0.0);
    Ok(())
}

#[test]
fn local_selected_variant_survives_theme_replacement_under_hovered_group() -> TestResult {
    let mut tree = UiTree::new()?;
    let row = tree.mount(
        tree.root(),
        node()
            .interaction_group(true)
            .style_patch(frame(0.0, 120.0)),
    )?;
    let child = tree.mount(
        row,
        action(90.0).style_variant(
            StateVariant::Selected,
            StylePatch {
                opacity: Some(0.25),
                ..Default::default()
            },
        ),
    )?;
    move_pointer(&mut tree, 10.0)?;
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.action.group_hovered]\nopacity = 0.5",
    )?)?;
    assert_eq!(tree.style(child)?.opacity, 0.5);
    tree.set_selected(child, true)?;
    assert_eq!(tree.style(child)?.opacity, 0.25);
    tree.set_selected(child, false)?;
    assert_eq!(tree.style(child)?.opacity, 0.5);
    Ok(())
}
