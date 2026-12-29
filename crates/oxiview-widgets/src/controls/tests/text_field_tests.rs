//! Single-opacity field composition and accessible validation badge regressions.

use super::*;
use oxiview_core::SemanticRole;

#[test]
fn disabled_field_composites_its_contents_once() -> Result<(), Box<dyn std::error::Error>> {
    for validated in [false, true] {
        let mut tree = UiTree::with_text_system(system()?)?;
        tree.set_state_transitions_enabled(false)?;
        let field = TextField::new("Query");
        let view = if validated {
            field.view_with_validation("Search", typography())
        } else {
            field.view("Search", typography())
        };
        let host = tree.mount(tree.root(), view)?;
        let editor = field.node().ok_or("missing editor")?;
        field.set_enabled(&mut tree, false)?;
        assert!(tree.interaction_state(editor)?.disabled);
        if validated {
            // An alert added to a disabled field also inherits the host's state.
            field.set_error(&mut tree, Some("Enter a valid query"))?;
            assert_eq!(tree.style(editor)?.opacity, 1.);
            let alert = *tree.children(host)?.last().ok_or("missing alert")?;
            assert!(tree.interaction_state(alert)?.disabled);
            assert_eq!(tree.style(alert)?.opacity, 1.);
        }
        assert_eq!(tree.style(host)?.opacity, LinearMetrics::DISABLED_OPACITY);
        let painted = tree.paint(VIEWPORT, 1.)?;
        let groups = painted
            .scene
            .encode(painted.root)?
            .nodes
            .into_iter()
            .filter_map(|node| match node {
                EncodedNode::BeginOpacity(value) => Some(value),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(groups, [LinearMetrics::DISABLED_OPACITY]);
        field.set_enabled(&mut tree, true)?;
        assert!(!tree.interaction_state(editor)?.disabled);
        assert_eq!(tree.style(host)?.opacity, 1.);
    }
    Ok(())
}

#[test]
fn alert_message_and_palette_updates_preserve_the_icon() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let field = TextField::new("Query");
    let host = tree.mount(
        tree.root(),
        field.view_with_validation("Search", typography()),
    )?;
    field.set_error(&mut tree, Some("Too short"))?;
    let &[shell, alert] = tree.children(host)? else {
        return Err("missing alert".into());
    };
    let icon = *tree.children(shell)?.last().ok_or("missing inline icon")?;
    field.set_error(&mut tree, Some("Enter a valid query"))?;
    assert_eq!(tree.children(shell)?.last(), Some(&icon));
    assert_eq!(tree.text_source(alert)?, "Enter a valid query");
    let semantics = tree.semantics(alert)?.ok_or("missing Alert semantics")?;
    assert_eq!(semantics.role, SemanticRole::Alert);
    assert_eq!(semantics.label, "Enter a valid query");
    let caption = Theme::from_toml(CONTROL_THEME)?.resolve(
        "text-field-validation",
        oxiview_style::InteractionState::default(),
        oxiview_style::ThemeEnvironment::default(),
    );
    assert_eq!(caption.text_weight, Some(500));
    assert!(tree.semantics(icon)?.is_none());
    assert!(!tree.style(icon)?.hit_test);
    for (mode, palette) in [
        (AppearanceMode::Light, LinearPalette::light()),
        (AppearanceMode::Dark, LinearPalette::dark()),
    ] {
        tree.set_appearance_mode(mode)?;
        let painted = tree.paint(VIEWPORT, 1.5)?;
        let ink = painted.scene.encode(painted.root)?;
        assert_eq!(tree.style(icon)?.background.to_srgb()[3], 0.);
        assert_eq!(tree.bounds(icon)?.size(), Size::new(15., 15.));
        assert_eq!(
            tree.bounds(shell)?.edges()[2] - tree.bounds(icon)?.edges()[2],
            13.
        );
        let strokes = ink
            .nodes
            .iter()
            .filter_map(|draw| match draw {
                EncodedNode::Draw {
                    primitive: Primitive::StrokePath(path, style, Brush::Solid(color)),
                    transform,
                    clips,
                    ..
                } if clips.iter().all(|clip| {
                    let (oxiview_scene::Clip::Rect(rect)
                    | oxiview_scene::Clip::RoundedRect(rect, _)) = clip.shape;
                    rect.size().width() > 0. && rect.size().height() > 0.
                }) =>
                {
                    Some((path, style, color, transform))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        let [
            (ring, ring_style, ring_color, transform),
            (mark, mark_style, mark_color, _),
        ] = strokes.as_slice()
        else {
            return Err("expected one hollow circle and one exclamation stroke".into());
        };
        assert_eq!(
            transform.transform_point(oxiview_base::Point::new(0., 0.)),
            oxiview_base::Point::new(
                tree.bounds(icon)?.origin().x() * 1.5,
                tree.bounds(icon)?.origin().y() * 1.5
            )
        );
        assert_eq!(ring_style.width, 1.4);
        assert!(ring.commands().contains(&oxiview_base::PathCommand::Close));
        assert_eq!(**mark_style, oxiview_scene::StrokeStyle::round(1.5));
        assert_eq!(mark.commands().len(), 4);
        assert!(!mark.commands().contains(&oxiview_base::PathCommand::Close));
        assert_eq!(**ring_color, palette.error);
        assert_eq!(**mark_color, palette.error);
    }
    field.set_error(&mut tree, None)?;
    assert!(!tree.contains(icon));
    assert!(!tree.contains(alert));
    Ok(())
}

#[test]
fn empty_field_hint_updates_without_changing_the_input_session()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let field = TextField::default().with_placeholder("Find");
    tree.mount(tree.root(), field.view("Search", typography()))?;
    let editor = field.node().ok_or("missing editor")?;
    tree.focus(editor)?;
    let state = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing session")?;
    let glyphs = |tree: &mut UiTree| -> Result<usize, Box<dyn std::error::Error>> {
        let paint = tree.paint(VIEWPORT, 8.)?;
        Ok(paint.scene.encode(paint.root)?.nodes.iter().filter(|draw| matches!(draw,
            EncodedNode::Draw { primitive: Primitive::Glyph(glyph), .. } if glyph.color == tree.linear_palette().text_muted
        )).count())
    };
    assert_eq!(glyphs(&mut tree)?, 4);
    assert!(field.set_placeholder(&mut tree, "Q")?);
    assert_eq!(glyphs(&mut tree)?, 1);
    assert!(tree.set_editor_source(editor, "typed")?);
    assert_eq!(glyphs(&mut tree)?, 0);
    assert!(tree.set_editor_source(editor, "")?);
    assert_eq!(glyphs(&mut tree)?, 1);
    assert!(field.set_placeholder(&mut tree, "")?);
    assert_eq!(glyphs(&mut tree)?, 0);
    assert_eq!(
        tree.semantics(editor)?.ok_or("missing semantics")?.value,
        ""
    );
    assert_eq!(
        tree.focused_editor_state(VIEWPORT)?
            .ok_or("session ended")?
            .session,
        state.session
    );
    Ok(())
}

#[test]
fn field_padding_and_decoration_presses_focus_editor_inside_compact_shell()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Point;
    use oxiview_platform::{PointerButton, WindowEvent};
    use oxiview_style::LayoutPatch;
    let mut tree = UiTree::with_text_system(system()?)?;
    let slot = || {
        oxiview_core::node().style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(px(18.)),
                height: Some(px(14.)),
                ..Default::default()
            },
            ..Default::default()
        })
    };
    let field = TextField::default().with_leading(slot).with_trailing(slot);
    let view = field.view("Search", typography()).style_patch(StylePatch {
        layout: LayoutPatch {
            height: Some(px(28.)),
            ..Default::default()
        },
        ..Default::default()
    });
    let host = tree.mount(tree.root(), view)?;
    let editor = field.node().ok_or("missing editor")?;
    tree.layout(VIEWPORT)?;
    let shell = tree.parent(editor)?.ok_or("missing shell")?;
    let &[_, leading, inside, trailing] = tree.children(shell)? else {
        return Err("missing text field slots".into());
    };
    assert_eq!(inside, editor);
    let bounds = tree.bounds(shell)?;
    assert_eq!(bounds.size(), Size::new(VIEWPORT.width(), 28.));
    assert_eq!(
        tree.bounds(editor)?.edges()[0] - tree.bounds(leading)?.edges()[2],
        6.
    );
    assert_eq!(
        tree.bounds(trailing)?.edges()[0] - tree.bounds(editor)?.edges()[2],
        6.
    );
    for x in [
        bounds.edges()[0] + 2.,
        tree.bounds(leading)?.edges()[0] + 1.,
        tree.bounds(trailing)?.edges()[0] + 1.,
    ] {
        for pressed in [true, false] {
            tree.dispatch(
                &WindowEvent::PointerButton {
                    button: PointerButton::Primary,
                    position: Point::new(x, bounds.origin().y() + 14.),
                    pressed,
                    timestamp: Duration::ZERO,
                },
                VIEWPORT,
                |_, _, _| {},
            )?;
        }
        assert_eq!(tree.focused_node(), Some(editor));
        let (rect, _) =
            ring(&mut tree, LinearPalette::light().focus_ring)?.ok_or("missing shell ring")?;
        assert_eq!(rect.edges()[0], bounds.edges()[0] - 3.);
        assert_eq!(rect.edges()[2], bounds.edges()[2] + 3.);
        tree.clear_focus()?;
        assert!(ring(&mut tree, LinearPalette::light().focus_ring)?.is_none());
    }
    field.set_error(&mut tree, Some("Enter a search term"))?;
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(shell)?, bounds);
    let alert = *tree.children(host)?.last().ok_or("missing message")?;
    assert_eq!(tree.bounds(alert)?.edges()[1] - bounds.edges()[3], 5.);
    let icon = *tree.children(shell)?.last().ok_or("missing icon")?;
    assert_eq!(
        tree.bounds(icon)?.edges()[0] - tree.bounds(trailing)?.edges()[2],
        6.
    );
    tree.focus(editor)?;
    assert_eq!(tree.focused_node(), field.node());
    let (error_ring, _) =
        ring(&mut tree, LinearPalette::light().error)?.ok_or("missing error ring")?;
    assert_eq!(
        error_ring.edges(),
        [
            bounds.edges()[0] - 3.,
            bounds.edges()[1] - 3.,
            bounds.edges()[2] + 3.,
            bounds.edges()[3] + 3.
        ]
    );
    Ok(())
}

#[test]
fn explicit_taller_field_style_sizes_the_whole_shell() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let field = TextField::default();
    let view = field.view("Search", typography()).style_patch(StylePatch {
        layout: oxiview_style::LayoutPatch {
            height: Some(px(44.)),
            ..Default::default()
        },
        ..Default::default()
    });
    tree.mount(tree.root(), view)?;
    field.set_error(&mut tree, Some("Enter a search term"))?;
    tree.layout(VIEWPORT)?;
    let editor = field.node().ok_or("missing editor")?;
    let shell = tree.parent(editor)?.ok_or("missing shell")?;
    assert_eq!(tree.bounds(shell)?.size(), Size::new(VIEWPORT.width(), 44.));
    Ok(())
}

#[test]
fn removing_a_focused_field_cancels_its_pending_outline_update()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let mounted = oxiview_reactive::signal(true)?;
    let field = TextField::new("Query");
    let input = field.clone();
    tree.mount(
        tree.root(),
        oxiview_core::show(mounted, move || Ok(input.view("Search", typography()))),
    )?;
    tree.layout(VIEWPORT)?;
    let editor = field.node().ok_or("missing editor")?;
    tree.focus(editor)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    mounted.set(false)?;
    let dispatch = tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(!tree.contains(editor));
    assert!(
        dispatch
            .reports
            .iter()
            .flat_map(|batch| &batch.outcomes)
            .all(|outcome| outcome.result.is_ok())
    );
    assert!(
        dispatch
            .reports
            .iter()
            .any(|batch| batch.canceled_bindings > 0)
    );
    tree.paint(VIEWPORT, 1.)?;
    let before = tree.diagnostics().layout_passes;
    let next = tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(next.reports.is_empty() && !next.changed);
    assert_eq!(tree.diagnostics().layout_passes, before);
    Ok(())
}
