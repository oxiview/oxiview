//! Switch and checkbox geometry, interaction, and bindings.

use super::*;

#[test]
fn toggle_publishes_current_value() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_reduced_motion_policy(oxiview_core::ReducedMotionPolicy::Always)?;
    let parent = offset_parent(&mut tree)?;
    let switches = Toggle::default();
    let next = Rc::new(Cell::new(false));
    let changed = next.clone();
    let toggle = tree.mount(
        parent,
        switches.view(
            "Follow",
            typography(),
            ToggleKind::Switch,
            false,
            move |value| changed.set(value),
        ),
    )?;
    assert_eq!(
        tree.semantics(toggle)?.ok_or("missing switch")?.role,
        oxiview_core::SemanticRole::Switch
    );
    assert_eq!(
        tree.semantics(toggle)?.ok_or("missing switch")?.checked,
        Some(oxiview_core::CheckedState::Unchecked)
    );
    assert!(tree.invoke_action(toggle, ACTIVATE)?);
    assert!(next.get());
    switches.set_checked(&mut tree, ToggleKind::Switch, true)?;
    assert_eq!(
        tree.semantics(toggle)?.ok_or("missing switch")?.checked,
        Some(oxiview_core::CheckedState::Checked)
    );
    assert!(tree.invoke_action(toggle, ACTIVATE)?);
    assert!(!next.get());

    let mark = tree.children(toggle)?[0];
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(mark)?.size(), Size::new(30., 18.));
    let knob = tree.children(mark)?[0];
    let track = tree.bounds(mark)?;
    assert_contained(track, tree.bounds(knob)?, oxiview_base::Affine::IDENTITY);
    let knobs = fills(&mut tree, LinearPalette::light().on_accent)?;
    assert_eq!(knobs.len(), 1);
    for (rect, transform) in knobs {
        assert_contained(track, rect, transform);
        let origin = transform.transform_point(rect.origin());
        assert_eq!(rect.size(), Size::new(12., 12.));
        assert_eq!(origin.x() - track.origin().x(), 15.);
        assert_eq!(origin.y() - track.origin().y(), 3.);
    }
    assert_eq!(tree.style(mark)?.background, LinearPalette::light().accent);
    tree.focus(toggle)?;
    switches.set_checked(&mut tree, ToggleKind::Switch, false)?;
    assert_eq!(tree.focused_node(), Some(toggle));
    assert_eq!(
        tree.style(mark)?.background,
        LinearPalette::light().container_high
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        tree.style(mark)?.background,
        LinearPalette::dark().container_high
    );

    assert_dark_checkbox_selection(&mut tree, parent)?;

    Ok(())
}

fn assert_dark_checkbox_selection(
    tree: &mut UiTree,
    parent: NodeId,
) -> Result<(), Box<dyn std::error::Error>> {
    let checkbox = Toggle::default();
    let id = tree.mount(
        parent,
        checkbox.view(
            "Match case",
            typography(),
            ToggleKind::Checkbox,
            false,
            |_| {},
        ),
    )?;
    let border = tree.children(id)?[0];
    assert_eq!(
        tree.semantics(id)?.ok_or("missing checkbox")?.role,
        oxiview_core::SemanticRole::Checkbox
    );
    assert_eq!(
        tree.semantics(id)?.ok_or("missing checkbox")?.checked,
        Some(oxiview_core::CheckedState::Unchecked)
    );
    assert_eq!(
        tree.style(border)?.border_color,
        LinearPalette::dark().border_strong
    );
    checkbox.set_checked(tree, ToggleKind::Checkbox, true)?;
    assert_eq!(
        tree.semantics(id)?.ok_or("missing checkbox")?.checked,
        Some(oxiview_core::CheckedState::Checked)
    );
    assert_eq!(tree.style(border)?.background, LinearPalette::dark().accent);
    assert_eq!(
        tree.style(border)?.border_radii,
        oxiview_base::CornerRadii::uniform(4.5)
    );
    tree.layout(VIEWPORT)?;
    let box_bounds = tree.bounds(border)?;
    assert_eq!(
        box_bounds.size(),
        Size::new(LinearMetrics::ICON_MD, LinearMetrics::ICON_MD)
    );
    for scale in [1., 1.5, 2.] {
        let painted = tree.paint(VIEWPORT, scale)?;
        let draws = painted.scene.encode(painted.root)?;
        let mut checks = draws.nodes.iter().filter_map(|draw| match draw {
            EncodedNode::Draw {
                primitive: Primitive::StrokePath(path, stroke, Brush::Solid(color)),
                transform,
                ..
            } if *color == LinearPalette::dark().on_accent => Some((path, stroke, transform)),
            _ => None,
        });
        let (path, stroke, transform) = checks.next().ok_or("missing check stroke")?;
        assert!(checks.next().is_none());
        assert_eq!(*stroke, oxiview_scene::StrokeStyle::round(1.65));
        use oxiview_base::PathCommand::{LineTo, MoveTo};
        let p = |x, y| Point::new(x * 14. / 16., y * 14. / 16.);
        assert_eq!(
            path.commands(),
            [
                MoveTo(p(3.3, 8.4)),
                LineTo(p(6.5, 11.5)),
                LineTo(p(12.7, 4.6))
            ]
        );
        let inner = Rect::new(0., 0., 14., 14.);
        let [x0, y0, x1, y1] = box_bounds.edges();
        let physical_box = Rect::new(x0 * scale, y0 * scale, x1 * scale, y1 * scale);
        assert_contained(physical_box, inner, *transform);
    }
    Ok(())
}

#[test]
fn toggle_bound_view_syncs_two_way_without_subscribing_caller_effect()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::{CheckedState, SemanticRole};
    use oxiview_reactive::{effect, signal};

    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(false)?;
    let checked = signal(true)?;
    let enabled = signal(true)?;

    let outer_runs = Rc::new(Cell::new(0_u32));
    let outer_runs_cb = Rc::clone(&outer_runs);
    let built: Rc<std::cell::RefCell<Option<View>>> = Rc::new(std::cell::RefCell::new(None));
    let built_cb = Rc::clone(&built);
    let toggle = Toggle::default();
    let toggle_in_eff = toggle.clone();
    let _eff = effect(move || {
        outer_runs_cb.set(outer_runs_cb.get() + 1);
        let v = toggle_in_eff.bound_view("Auto save", typography(), ToggleKind::Switch, checked);
        let v = toggle_in_eff.bind_enabled(v, enabled);
        *built_cb.borrow_mut() = Some(v);
        Ok(())
    })?;
    assert_eq!(outer_runs.get(), 1);

    let view = built.borrow_mut().take().ok_or("missing built view")?;
    let id = tree.mount(tree.root(), view)?;
    assert_eq!(toggle.node(), Some(id));
    let sem = tree.semantics(id)?.ok_or("missing toggle semantics")?;
    assert_eq!(sem.role, SemanticRole::Switch);
    assert_eq!(sem.checked, Some(CheckedState::Checked));

    // User activation flips signal -> outer effect must NOT re-run!
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert!(!checked.get()?);
    assert_eq!(outer_runs.get(), 1);
    assert_eq!(
        tree.semantics(id)?.ok_or("missing toggle")?.checked,
        Some(CheckedState::Unchecked)
    );

    // External signal update pushes back to control.
    checked.set(true)?;
    assert_eq!(outer_runs.get(), 1);
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(
        tree.semantics(id)?.ok_or("missing toggle")?.checked,
        Some(CheckedState::Checked)
    );

    // Reactive disabled signal blocks activation.
    enabled.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(tree.interaction_state(id)?.disabled);
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    assert!(checked.get()?);
    Ok(())
}
