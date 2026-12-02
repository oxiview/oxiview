//! Segment selection, focus, layout, and bindings.

use super::*;

#[test]
fn selected_segments_keep_app_base_state_rules() -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.segment]
        background = "#112233"
        border_color = "#445566"
        [rules.segment.focused]
        background = "#223344"
        border_color = "#556677"
        focus_ring = { color = "#778899", width = 2, offset = -3 }
        [rules.segment.disabled]
        opacity = 0.65
        "##,
    )?)?;
    let parent = offset_parent(&mut tree)?;
    let choice = Segmented::default();
    tree.mount(
        parent,
        choice.view("Layout", ["List", "Table"], typography(), |_| {})?,
    )?;
    let list = choice.node(0).ok_or("missing List segment")?;
    let table = choice.node(1).ok_or("missing Table segment")?;
    let custom_fill = Color::from_rgba8(0x11, 0x22, 0x33, 255);
    let focused_fill = Color::from_rgba8(0x22, 0x33, 0x44, 255);
    let focused_border = Color::from_rgba8(0x55, 0x66, 0x77, 255);
    let focus_color = Color::from_rgba8(0x77, 0x88, 0x99, 255);
    assert_eq!(tree.style(list)?.background, custom_fill);
    assert_eq!(
        tree.style(list)?.border_color,
        Color::from_rgba8(0x44, 0x55, 0x66, 255)
    );
    assert!(fills(&mut tree, LinearPalette::light().accent)?.is_empty());
    assert_eq!(ring(&mut tree, focus_color)?, None);

    tree.focus(list)?;
    assert_eq!(tree.style(list)?.background, focused_fill);
    assert_eq!(tree.style(list)?.border_color, focused_border);
    let (stroke, width) = ring(&mut tree, focus_color)?.ok_or("missing custom focus ring")?;
    assert_eq!(
        stroke.edges()[0],
        tree.bounds(list)?.edges()[0] + 3. + width / 2.
    );
    assert!(fills(&mut tree, LinearPalette::light().accent)?.is_empty());

    choice.set_selected(&mut tree, 1)?;
    choice.set_selected(&mut tree, 1)?;
    assert_eq!(choice.node(0), Some(list));
    assert_eq!(choice.node(1), Some(table));
    assert_eq!(tree.focused_node(), Some(table));
    assert_eq!(tree.style(list)?.background, custom_fill);
    assert_eq!(tree.style(table)?.background, focused_fill);
    assert_eq!(tree.style(table)?.border_color, focused_border);
    choice.set_enabled(&mut tree, false)?;
    assert!(tree.interaction_state(table)?.disabled);
    assert_eq!(tree.style(table)?.opacity, 0.65);
    assert_eq!(ring(&mut tree, focus_color)?, None);

    let combined = CONTROL_THEME.replace(
        "[rules.segment.focused]",
        "[rules.segment.focused]\nbackground = '#223344'\nborder_color = '#556677'",
    );
    tree.set_theme(Theme::from_toml(&combined)?)?;
    choice.set_enabled(&mut tree, true)?;
    tree.focus(table)?;
    assert_eq!(tree.style(table)?.background.to_srgb()[3], 0.);
    assert_eq!(tree.style(table)?.border_color, focused_border);
    Ok(())
}

#[test]
fn segment_selection_combines_with_focus() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let parent = offset_parent(&mut tree)?;
    let choice = Segmented::default();
    let selection = Rc::new(Cell::new(0));
    let selected = selection.clone();
    tree.mount(
        parent,
        choice.view(
            "Presentation",
            ["List", "Longer table view"],
            typography(),
            move |value| selected.set(value),
        )?,
    )?;
    let list = choice.node(0).ok_or("missing List segment")?;
    let table = choice.node(1).ok_or("missing Table segment")?;
    assert_track_layout(&mut tree, list, table)?;

    tree.focus(table)?;
    assert!(tree.interaction_state(table)?.focused);
    assert_eq!(tree.style(list)?.background.to_srgb()[3], 0.);
    assert_eq!(tree.style(table)?.background.to_srgb()[3], 0.);
    assert_eq!(
        ring_width(&mut tree, LinearPalette::light().focus_ring)?,
        Some(LinearMetrics::FOCUS_WIDTH)
    );

    tree.focus(list)?;
    send(&mut tree, key(KeyCode::ArrowRight, true))?;
    assert_eq!(selection.get(), 1);
    choice.set_selected(&mut tree, 1)?;
    assert_eq!(tree.focused_node(), Some(table));
    let table_sem = tree.semantics(table)?.ok_or("missing segment")?;
    assert_eq!(table_sem.role, oxiview_core::SemanticRole::Radio);
    assert_eq!(table_sem.checked, Some(oxiview_core::CheckedState::Checked));
    assert_eq!(table_sem.selected, Some(true));
    let list_sem = tree.semantics(list)?.ok_or("missing list segment")?;
    assert_eq!(
        list_sem.checked,
        Some(oxiview_core::CheckedState::Unchecked)
    );
    assert_eq!(list_sem.selected, Some(false));

    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(table)?.background.to_srgb()[3], 0.);
    assert_eq!(
        fills(&mut tree, LinearPalette::dark().container_high)?.len(),
        1
    );
    assert!(tree.interaction_state(table)?.focused);
    assert_eq!(
        ring_width(&mut tree, LinearPalette::dark().focus_ring)?,
        Some(LinearMetrics::FOCUS_WIDTH)
    );
    Ok(())
}

#[test]
fn segmented_bound_view_syncs_two_way_and_clamps_initial_selection()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::{CheckedState, SemanticRole};
    use oxiview_reactive::signal;

    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(false)?;
    let selected = signal(9_usize)?;
    let enabled = signal(true)?;
    let choice = Segmented::default();
    let view = choice.bound_view("Mode", ["Preview", "Source"], typography(), selected)?;
    let view = choice.bind_enabled(view, enabled);
    let group_id = tree.mount(tree.root(), view)?;

    let group_sem = tree.semantics(group_id)?.ok_or("missing group semantics")?;
    assert_eq!(group_sem.role, SemanticRole::RadioGroup);
    assert_eq!(group_sem.label, "Mode");

    let first = choice.node(0).ok_or("missing first segment")?;
    let second = choice.node(1).ok_or("missing second segment")?;
    tree.layout(VIEWPORT)?;
    let thumb = fills(&mut tree, LinearPalette::light().elevated)?;
    let [(rect, transform)] = thumb.as_slice() else {
        return Err("expected one thumb on initial mount".into());
    };
    assert_eq!(*rect, tree.bounds(second)?);
    assert_eq!(*transform, oxiview_base::Affine::IDENTITY);
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(
        tree.semantics(second)?.ok_or("missing second")?.checked,
        Some(CheckedState::Checked)
    );
    assert_eq!(
        tree.semantics(second)?.ok_or("missing second")?.selected,
        Some(true)
    );

    // Arrow key updates Signal<usize> and transfers focus to option 0.
    tree.focus(second)?;
    send(&mut tree, key(KeyCode::ArrowLeft, true))?;
    assert_eq!(selected.get()?, 0);
    assert_eq!(tree.focused_node(), Some(first));
    assert_eq!(
        tree.semantics(first)?.ok_or("missing first")?.checked,
        Some(CheckedState::Checked)
    );

    // External Signal<usize> mutation transfers focus back to option 1.
    selected.set(1)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(tree.focused_node(), Some(second));
    assert_eq!(
        tree.semantics(second)?.ok_or("missing second")?.selected,
        Some(true)
    );

    enabled.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(tree.interaction_state(second)?.disabled);
    Ok(())
}

fn assert_track_layout(
    tree: &mut UiTree,
    list: NodeId,
    table: NodeId,
) -> Result<(), Box<dyn std::error::Error>> {
    tree.layout(VIEWPORT)?;
    let thumb = LinearPalette::light().elevated;
    let track = tree.parent(list)?.ok_or("missing track")?;
    assert_eq!(
        tree.style(track)?.background,
        LinearPalette::light().container
    );
    assert_eq!(tree.style(list)?.background.to_srgb()[3], 0.);
    assert_eq!(tree.style(list)?.z_index, Some(1));
    assert_eq!(tree.style(track)?.layout.border_width, Edges::all(1.));
    assert_eq!(tree.bounds(track)?.size().height(), 32.);
    assert!(tree.style(list)?.box_shadow.is_empty());
    let selected_bounds = tree.bounds(list)?;
    let other_bounds = tree.bounds(table)?;
    assert_eq!(selected_bounds.size(), other_bounds.size());
    assert_eq!(selected_bounds.size().height(), 28.);
    assert_eq!(other_bounds.edges()[0], selected_bounds.edges()[2]);
    for (id, rect) in [(list, selected_bounds), (table, other_bounds)] {
        assert_eq!(
            tree.hit_test(Point::new(rect.origin().x() + 5., rect.origin().y() + 10.))?,
            Some(id)
        );
    }
    assert_eq!(
        selected_bounds.origin().y() - tree.bounds(track)?.origin().y(),
        2.
    );
    assert_eq!(
        selected_bounds.edges()[0] - tree.bounds(track)?.edges()[0],
        3.
    );
    let thumbs = fills(tree, thumb)?;
    assert_eq!(thumbs.len(), 1);
    for (rect, transform) in thumbs {
        assert_eq!(rect, selected_bounds);
        assert_contained(tree.bounds(track)?, rect, transform);
    }

    Ok(())
}
