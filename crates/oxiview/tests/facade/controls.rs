//! Exercises public standard controls through the facade and headless renderer.

use super::*;

#[test]
fn controls_render_linear_precision_without_install_theme() -> Result<(), String> {
    let fonts = fonts()?;
    let mut tree = UiTree::with_text_system(Rc::clone(&fonts)).map_err(text_of)?;
    assert!(!tree.has_theme_fallback());
    assert!(Rc::ptr_eq(&tree.text_system(), &fonts));

    let button = Button::default();
    let button_id = tree
        .mount(tree.root(), button.view("Open", label_style(), || {}))
        .map_err(text_of)?;
    assert_eq!(button.node(), Some(button_id));
    assert!(tree.has_theme_fallback());

    let field = TextField::new("Hello");
    let field_host = tree
        .mount(tree.root(), field.view("Name", label_style()))
        .map_err(text_of)?;
    let editor_id = field.node().ok_or("missing mounted editor")?;
    let field_id = tree
        .parent(editor_id)
        .map_err(text_of)?
        .ok_or("missing editor shell")?;
    assert_eq!(tree.parent(field_id).map_err(text_of)?, Some(field_host));
    assert!(tree.has_theme_fallback());

    let palette = LinearPalette::light();
    let button_style = tree.style(button_id).map_err(text_of)?;
    assert_eq!(button_style.background, palette.elevated);
    assert_eq!(button_style.border_color, palette.border_subtle);
    let field_style = tree.style(field_id).map_err(text_of)?;
    assert_eq!(field_style.background, palette.elevated);
    assert_eq!(field_style.border_color, palette.border_subtle);

    let viewport = Size::new(320.0, 160.0);
    tree.layout(viewport).map_err(text_of)?;
    let painted = tree.paint(viewport, 1.0).map_err(text_of)?;
    assert!(contains_fill(&painted, palette.elevated)?);
    let image = oxiview::headless::render_headless_scene(
        &painted,
        oxiview::headless::PixelSize {
            width: 320,
            height: 160,
        },
    )
    .map_err(text_of)?;
    let elevated = srgb_bytes(palette.elevated);
    assert_eq!(
        sample_padding(&image, tree.bounds(button_id).map_err(text_of)?)?,
        elevated
    );
    assert_eq!(
        sample_padding(&image, tree.bounds(field_id).map_err(text_of)?)?,
        elevated
    );
    Ok(())
}

#[test]
fn search_error_renders_a_hollow_warning_after_the_trailing_keycap() -> Result<(), String> {
    use oxiview::style::AppearanceMode;
    use oxiview::widgets::controls::keycap;

    let mut tree = UiTree::with_text_system(fonts()?).map_err(text_of)?;
    let field = TextField::default()
        .with_placeholder("Search")
        .with_trailing(|| keycap("⌘F"));
    tree.mount(tree.root(), field.view("Query", TextStyle::default()))
        .map_err(text_of)?;
    field
        .set_error(&mut tree, Some("Unknown filter"))
        .map_err(text_of)?;
    let editor = field.node().ok_or("missing editor")?;
    let shell = tree
        .parent(editor)
        .map_err(text_of)?
        .ok_or("missing shell")?;
    let [.., cap, warning] = *tree.children(shell).map_err(text_of)? else {
        return Err("missing trailing keycap and warning".into());
    };
    let viewport = Size::new(180., 80.);
    for appearance in [AppearanceMode::Light, AppearanceMode::Dark] {
        tree.set_appearance_mode(appearance).map_err(text_of)?;
        let painted = tree.paint(viewport, 2.).map_err(text_of)?;
        let image = oxiview::headless::render_headless_scene(
            &painted,
            oxiview::headless::PixelSize {
                width: 360,
                height: 160,
            },
        )
        .map_err(text_of)?;
        let bounds = tree.bounds(warning).map_err(text_of)?;
        let gap = bounds.origin().x() - tree.bounds(cap).map_err(text_of)?.edges()[2];
        assert_eq!(gap, 6.);
        let sample = |x, y| {
            pixel(
                &image,
                finite_pixel(2. * (bounds.origin().x() + x))?,
                finite_pixel(2. * (bounds.origin().y() + y))?,
            )
        };
        let palette = tree.linear_palette();
        assert_eq!(sample(1.5, 7.5)?, srgb_bytes(palette.error)); // Circle
        assert_eq!(sample(4., 7.5)?, srgb_bytes(palette.elevated)); // Open interior
        assert_eq!(sample(7.5, 6.)?, srgb_bytes(palette.error)); // Exclamation stroke
    }
    Ok(())
}

#[test]
fn facade_scroll_area_reactive_controls_and_typed_semantics_work_end_to_end() -> Result<(), String>
{
    use oxiview::input::{NodeSemantics, NumericSemantics, SemanticRole};
    use oxiview::layout::{ScrollAxes, ScrollState};
    use oxiview::style::{FlexDirection, LayoutPatch, StylePatch};
    use oxiview::widgets::controls::{ScrollArea, Toggle, ToggleKind};

    assert!(ScrollAxes::VERTICAL.any());
    let mut tree = UiTree::with_text_system(fonts()?).map_err(text_of)?;
    let viewport = Size::new(320.0, 140.0);

    let notifications = oxiview::signal(false).map_err(text_of)?;
    let username = oxiview::signal("ada".to_string()).map_err(text_of)?;
    let username_error = oxiview::signal(None::<String>).map_err(text_of)?;

    let toggle = Toggle::default();
    let field = TextField::default();
    let area = ScrollArea::default();

    let form = oxiview::node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Profile settings"))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(toggle.bound_view(
            "Enable alerts",
            label_style(),
            ToggleKind::Checkbox,
            notifications,
        ))
        .child(field.bound_view_with_validation(
            "Username",
            label_style(),
            username,
            username_error,
        ))
        .child(oxiview::node().style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(260.0)),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        }));

    let area_id = tree
        .mount(
            tree.root(),
            area.vertical("Settings scroll", form).map_err(text_of)?,
        )
        .map_err(text_of)?;
    tree.layout(viewport).map_err(text_of)?;

    let area_sem = tree
        .semantics(area_id)
        .map_err(text_of)?
        .ok_or("missing scroll area semantics")?;
    assert_eq!(area_sem.role, SemanticRole::ScrollArea);

    let vp_id = area.viewport_node().ok_or("missing viewport node")?;
    let scroll_state: ScrollState = tree.scroll_state(vp_id).map_err(text_of)?;
    assert!(scroll_state.max_offset.y() > 0.0);

    let track_id = area
        .vertical_scrollbar()
        .node()
        .ok_or("missing scrollbar track")?;
    let thumb_id = area
        .vertical_scrollbar()
        .thumb_node()
        .ok_or("missing scrollbar thumb")?;
    assert!(tree.bounds(thumb_id).map_err(text_of)?.size().height() > 0.0);
    assert_eq!(
        tree.semantics(track_id)
            .map_err(text_of)?
            .ok_or("missing scrollbar semantics")?
            .numeric,
        Some(NumericSemantics::new(0.0).range(0.0, scroll_state.max_offset.y()))
    );

    assert_bound_toggle_changes_state(&mut tree, &toggle, notifications, viewport)?;

    assert_bound_field_validation(&mut tree, &field, username, username_error, viewport)?;

    // Mounting the validation Alert also expanded the auto_scroll content extent!
    let updated_scroll = tree.scroll_state(vp_id).map_err(text_of)?;
    assert!(updated_scroll.max_offset.y() > scroll_state.max_offset.y());

    // Wheel scrolling updates ScrollArea offset and scrollbar NumericSemantics.
    tree.dispatch(
        &WindowEvent::Wheel {
            position: Point::new(40.0, 40.0),
            delta_x: 0.0,
            delta_y: 80.0,
            timestamp: Duration::from_millis(30),
        },
        viewport,
        |_, _, _| {},
    )
    .map_err(text_of)?;
    assert_eq!(tree.scroll_offset(vp_id).map_err(text_of)?.y(), 80.0);
    assert_eq!(
        tree.semantics(track_id)
            .map_err(text_of)?
            .ok_or("missing scrollbar semantics")?
            .numeric,
        Some(NumericSemantics::new(80.0).range(0.0, updated_scroll.max_offset.y()))
    );
    Ok(())
}

fn assert_bound_toggle_changes_state(
    tree: &mut UiTree,
    toggle: &oxiview::widgets::controls::Toggle,
    notifications: oxiview::Signal<bool>,
    viewport: Size,
) -> Result<(), String> {
    use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey};
    use oxiview::input::CheckedState;

    // Space activates Signal-bound Toggle and updates CheckedState.
    let toggle_id = toggle.node().ok_or("missing toggle node")?;
    tree.focus(toggle_id).map_err(text_of)?;
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::Space,
                logical: LogicalKey::Named(KeyCode::Space),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(10),
            },
            viewport,
            |_, _, _| {},
        )
        .map_err(text_of)?;
    }
    assert!(notifications.get().map_err(text_of)?);
    assert_eq!(
        tree.semantics(toggle_id)
            .map_err(text_of)?
            .ok_or("missing toggle semantics")?
            .checked,
        Some(CheckedState::Checked)
    );

    Ok(())
}

fn assert_bound_field_validation(
    tree: &mut UiTree,
    field: &TextField,
    username: oxiview::Signal<String>,
    username_error: oxiview::Signal<Option<String>>,
    viewport: Size,
) -> Result<(), String> {
    use oxiview::desktop::{TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession};

    // Typing into Signal-bound TextField updates Signal<String> and validation error signal updates `invalid`.
    let editor_id = field.node().ok_or("missing editor node")?;
    tree.focus(editor_id).map_err(text_of)?;
    let state = tree
        .focused_editor_state(viewport)
        .map_err(text_of)?
        .ok_or("missing editor state")?;
    tree.apply_text_input_event(
        TextInputEvent {
            session: TextInputSession(state.session),
            revision: state.input_revision,
            sequence: 1,
            edit: TextInputEdit::Commit {
                range: 3..3,
                text: "_lovelace".into(),
                kind: TextCommitKind::Typing,
            },
            timestamp: Duration::from_millis(20),
        },
        viewport,
    )
    .map_err(text_of)?;
    assert_eq!(username.get().map_err(text_of)?, "ada_lovelace");

    username_error
        .set(Some("Username is reserved".into()))
        .map_err(text_of)?;
    tree.flush_updates(viewport, |_, _, _| {})
        .map_err(text_of)?;
    assert!(
        tree.semantics(editor_id)
            .map_err(text_of)?
            .ok_or("missing editor semantics")?
            .invalid
    );

    Ok(())
}
