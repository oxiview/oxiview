//! Editing, validation, and IME binding regressions.

use super::*;

#[test]
fn field_publishes_current_value() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    let search = TextField::new("before");
    tree.mount(tree.root(), search.view("Search", typography()))?;
    let id = search.node().ok_or("missing editor")?;
    search
        .editor()
        .borrow_mut()
        .replace(0..6, "after", Duration::ZERO)?;
    search.sync_value(&mut tree)?;
    let semantics = tree.semantics(id)?.ok_or("missing search semantics")?;
    assert_eq!(
        (&semantics.role, semantics.value.as_str(), semantics.invalid),
        (&oxiview_core::SemanticRole::TextBox, "after", false)
    );
    assert!(!semantics.actions.is_empty());
    Ok(())
}

#[test]
fn validation_field_inherits_app_base_styles_and_preserves_local_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.text-field]
        background = "#112233"
        text_color = "#aabbcc"
        padding = 1
        [rules.text-field-focused]
        border_color = "#445566"
        [rules.text-field-error-outline]
        border_color = "#667788"
        [rules.text-field-error]
        border_color = "#aa5544"
        "##,
    )?)?;
    let field = TextField::new("Invalid");
    let host = tree.mount(
        tree.root(),
        field.view_with_validation("Name", typography()),
    )?;
    let id = field.node().ok_or("missing editor")?;
    let shell = tree.parent(id)?.ok_or("missing shell")?;
    tree.focus(id)?;
    tree.layout(VIEWPORT)?;
    let bounds = tree.bounds(shell)?;
    let padding = tree.style(shell)?.layout.padding;
    assert_eq!(padding.left, Length::Points(LinearMetrics::SPACE_3));
    field.set_error(&mut tree, Some("Enter a valid name"))?;
    let explanation = tree.children(host)?[1];
    field.set_error(&mut tree, Some("Enter a valid name"))?;
    assert_eq!(tree.children(host)?, &[shell, explanation]);
    assert_eq!(field.node(), Some(id));
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(
        tree.style(shell)?.background,
        Color::from_rgba8(0x11, 0x22, 0x33, 255)
    );
    assert_eq!(
        tree.style(shell)?.border_color,
        Color::from_rgba8(0xaa, 0x55, 0x44, 255)
    );
    assert_eq!(tree.style(shell)?.layout.padding, padding);
    let (stroke, width) = ring(&mut tree, Color::from_rgba8(0x66, 0x77, 0x88, 255))?
        .ok_or("missing custom focus ring")?;
    assert_eq!(
        stroke.edges()[0],
        bounds.edges()[0] - LinearMetrics::FOCUS_OUTSET - width / 2.
    );
    // Use vector glyphs so the scene exposes the inherited foreground color.
    let painted = tree.paint(VIEWPORT, 8.)?;
    assert!(
        painted
            .scene
            .encode(painted.root)?
            .nodes
            .iter()
            .any(|draw| matches!(
                draw, EncodedNode::Draw { primitive: Primitive::Glyph(glyph), .. }
                if glyph.color == Color::from_rgba8(0xaa, 0xbb, 0xcc, 255)
            ))
    );
    field.set_error(&mut tree, None)?;
    assert_eq!(tree.children(host)?, &[shell]);
    assert_eq!(
        tree.style(shell)?.border_color,
        Color::from_rgba8(0x44, 0x55, 0x66, 255)
    );
    Ok(())
}

#[test]
fn field_error_and_palette_updates_preserve_preedit() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let search = TextField::new("Search");
    let container = tree.mount(
        tree.root(),
        search.view_with_validation("Query", typography()),
    )?;
    let id = search.node().ok_or("missing editor")?;
    let shell = tree.parent(id)?.ok_or("missing shell")?;
    tree.focus(id)?;
    let initial = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing input session")?;
    let session = TextInputSession(initial.session);
    let event = TextInputEvent {
        session,
        revision: initial.input_revision,
        sequence: 1,
        edit: TextInputEdit::SetMarked {
            range: 0..0,
            text: "shi".into(),
            selection: 3..3,
        },
        timestamp: Duration::ZERO,
    };
    assert!(tree.apply_text_input_event(event, VIEWPORT)?);
    let bounds = tree.bounds(shell)?;
    assert_eq!(
        bounds.size().height(),
        LinearMetrics::COMFORTABLE_CONTROL_MAX
    );
    search.set_error(&mut tree, Some("Enter a valid query"))?;
    let explanation = tree.children(container)?[1];
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    tree.layout(VIEWPORT)?;
    assert_eq!(search.node(), Some(id));
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(tree.bounds(shell)?, bounds);
    assert_eq!(
        tree.style(shell)?.layout.border_width,
        oxiview_style::Edges::all(LinearMetrics::BORDER_WIDTH)
    );
    assert_eq!(tree.style(shell)?.border_color, LinearPalette::dark().error);
    assert_eq!(
        tree.style(shell)?.background,
        LinearPalette::dark().elevated
    );
    assert_eq!(
        tree.bounds(explanation)?.origin().y() - bounds.edges()[3],
        5.
    );
    let alert = tree
        .semantics(explanation)?
        .ok_or("missing validation semantics")?;
    assert_eq!(alert.role, oxiview_core::SemanticRole::Alert);
    assert_eq!(alert.label, "Enter a valid query");
    assert!(tree.semantics(id)?.ok_or("missing semantics")?.invalid);
    assert_error_ring_and_preedit_underline(&mut tree, bounds)?;

    let marked = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("input session ended")?;
    assert_eq!(marked.session, initial.session);
    assert_eq!(marked.marked, Some(0..3));
    assert_eq!(&marked.text, "shiSearch");
    assert_eq!(
        tree.semantics(id)?.ok_or("missing semantics")?.value,
        "Search"
    );

    assert!(tree.apply_text_input_event(
        TextInputEvent {
            session,
            revision: marked.input_revision,
            sequence: 2,
            edit: TextInputEdit::Commit {
                range: 0..3,
                text: "是".into(),
                kind: TextCommitKind::Composition,
            },
            timestamp: Duration::from_millis(1),
        },
        VIEWPORT,
    )?);
    search.sync_value(&mut tree)?;
    assert_eq!(
        tree.semantics(id)?.ok_or("missing semantics")?.value,
        "是Search"
    );
    search.set_error(&mut tree, None)?;
    assert!(!tree.contains(explanation));
    assert!(!tree.semantics(id)?.ok_or("missing semantics")?.invalid);
    assert_eq!(
        tree.style(shell)?.border_color,
        LinearPalette::dark().focus_ring
    );
    Ok(())
}

fn assert_error_ring_and_preedit_underline(
    tree: &mut UiTree,
    bounds: oxiview_base::Rect,
) -> Result<(), Box<dyn std::error::Error>> {
    let (stroke, width) = ring(tree, LinearPalette::dark().error)?.ok_or("missing error ring")?;
    assert_eq!(
        stroke.edges()[0],
        bounds.edges()[0] - LinearMetrics::FOCUS_OUTSET - width / 2.
    );
    let painted = tree.paint(VIEWPORT, 1.)?;
    assert!(
        painted
            .scene
            .encode(painted.root)?
            .nodes
            .iter()
            .any(|draw| matches!(
                draw,
                EncodedNode::Draw {
                    primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                    ..
                } if *color == LinearPalette::dark().accent
                    && rect.size().height() == LinearMetrics::IME_UNDERLINE_WIDTH
            ))
    );
    Ok(())
}

#[test]
fn text_field_bound_view_with_validation_stages_external_signal_during_ime_preedit()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_reactive::signal;
    use std::rc::Rc;

    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_state_transitions_enabled(false)?;
    let value = signal("Initial".to_string())?;
    let error = signal(Some("Too short".to_string()))?;
    let enabled = signal(true)?;
    let commits = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let commits_cb = Rc::clone(&commits);

    let field = TextField::default();
    let view = field.bound_view_with_validation("Handle", typography(), value, error);
    let view = field.bind_enabled(view, enabled);
    let host = tree.mount(tree.root(), view)?;
    let editor_id = field.node().ok_or("missing editor")?;

    assert_initial_field_validation(&mut tree, &field, [host, editor_id], error)?;

    let session = type_bound_value(&mut tree, editor_id, value)?;

    // Start inline IME composition ("zhong"), then mutate `value` externally mid-composition!
    let pre_ime = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing editor session")?;
    assert!(tree.apply_text_input_event(
        TextInputEvent {
            session,
            revision: pre_ime.input_revision,
            sequence: 2,
            edit: TextInputEdit::SetMarked {
                range: 8..8,
                text: "zhong".into(),
                selection: 5..5,
            },
            timestamp: Duration::from_millis(10),
        },
        VIEWPORT,
    )?);
    value.set("RemoteOverride".into())?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;

    // Active IME preedit is untouched while external update is staged (5A-1)!
    let during_ime = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("IME session aborted")?;
    assert_eq!(during_ime.session, session.0);
    assert_eq!(during_ime.marked, Some(8..13));
    assert_eq!(during_ime.text, "Initial!zhong");
    assert_eq!(field.editor().borrow().source(), "Initial!");

    // Commit IME -> staged external source reconciles cleanly once marked clears!
    assert!(tree.apply_text_input_event(
        TextInputEvent {
            session,
            revision: during_ime.input_revision,
            sequence: 3,
            edit: TextInputEdit::Commit {
                range: 8..13,
                text: "中".into(),
                kind: TextCommitKind::Composition,
            },
            timestamp: Duration::from_millis(15),
        },
        VIEWPORT,
    )?);
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(field.editor().borrow().source(), "RemoteOverride");
    assert_eq!(value.get()?, "RemoteOverride");
    assert_eq!(
        tree.semantics(editor_id)?.ok_or("missing semantics")?.value,
        "RemoteOverride"
    );

    assert_standalone_field_change(&mut tree, commits_cb, &commits)?;

    enabled.set(false)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(tree.interaction_state(editor_id)?.disabled);
    Ok(())
}

fn assert_initial_field_validation(
    tree: &mut UiTree,
    field: &TextField,
    [host, editor_id]: [NodeId; 2],
    error: oxiview_reactive::Signal<Option<String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::SemanticRole;

    // Initial value & validation error applied on mount.
    assert_eq!(field.editor().borrow().source(), "Initial");
    let sem = tree.semantics(editor_id)?.ok_or("missing semantics")?;
    assert_eq!(sem.role, SemanticRole::TextBox);
    assert_eq!(sem.value, "Initial");
    assert!(sem.invalid);
    assert_eq!(tree.children(host)?.len(), 2);
    let alert_id = tree.children(host)?[1];
    assert_eq!(
        tree.semantics(alert_id)?.ok_or("missing alert")?.role,
        SemanticRole::Alert
    );

    // Clear error reactively.
    error.set(None)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(
        !tree
            .semantics(editor_id)?
            .ok_or("missing semantics")?
            .invalid
    );
    assert_eq!(tree.children(host)?.len(), 1);

    Ok(())
}

fn assert_standalone_field_change(
    tree: &mut UiTree,
    commits_cb: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    commits: &std::cell::RefCell<Vec<String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Also verify `on_change` works on standalone `field.view(...)`.
    let plain_field = TextField::new("abc");
    let plain_view = plain_field.on_change(
        plain_field.view("Plain", typography()),
        move |committed, _, _| {
            commits_cb.borrow_mut().push(committed.to_owned());
        },
    );
    tree.mount(tree.root(), plain_view)?;
    let plain_id = plain_field.node().ok_or("missing standalone editor")?;
    tree.set_editor_source(plain_id, "xyz")?;
    plain_field
        .editor()
        .borrow_mut()
        .replace(3..3, "!", Duration::ZERO)?;
    tree.refresh_editor(plain_id)?;
    assert_eq!(&*commits.borrow(), &["xyz!"]);

    Ok(())
}

fn type_bound_value(
    tree: &mut UiTree,
    editor_id: NodeId,
    value: oxiview_reactive::Signal<String>,
) -> Result<TextInputSession, Box<dyn std::error::Error>> {
    // Typing commit updates Signal<String>.
    tree.focus(editor_id)?;
    let state = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing editor session")?;
    let session = TextInputSession(state.session);
    assert!(tree.apply_text_input_event(
        TextInputEvent {
            session,
            revision: state.input_revision,
            sequence: 1,
            edit: TextInputEdit::Commit {
                range: 7..7,
                text: "!".into(),
                kind: TextCommitKind::Typing,
            },
            timestamp: Duration::from_millis(5),
        },
        VIEWPORT,
    )?);
    assert_eq!(value.get()?, "Initial!");
    assert_eq!(
        tree.semantics(editor_id)?.ok_or("missing semantics")?.value,
        "Initial!"
    );

    Ok(session)
}
