//! Exercises retained accessibility, editing, and scroll viewport behavior.

use super::*;
use oxiview_base::{Affine, Color, Point, Size};
use oxiview_layout::TaffyLayout;
use oxiview_platform::{
    KeyCode, KeyModifiers, LogicalKey, TextCommitKind, TextInputEdit, TextInputEvent,
    TextInputSession, WindowEvent,
};
use oxiview_reactive::signal;
use oxiview_style::{
    Display, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position, Style, Theme,
};
use oxiview_text::{EditMode, Selection, TextStyle, TextSystem};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

fn editor_fixture() -> (Rc<RefCell<TextSystem>>, TextStyle) {
    let mut system = TextSystem::without_system_fonts();
    system
        .register_font(include_bytes!("../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())
        .unwrap();
    let style = TextStyle {
        family: Some("Noto Sans".into()),
        color: Color::from_rgba8(32, 36, 44, 255),
        ..TextStyle::default()
    };
    (Rc::new(RefCell::new(system)), style)
}

fn native_event(state: &EditorWindowState, sequence: u64, edit: TextInputEdit) -> TextInputEvent {
    TextInputEvent {
        session: TextInputSession(state.session),
        revision: state.input_revision,
        sequence,
        edit,
        timestamp: Duration::from_millis(sequence),
    }
}

#[test]
fn typed_node_semantics_builders_and_canonical_roles() {
    let roles = [
        (SemanticRole::Generic, "generic"),
        (SemanticRole::Window, "window"),
        (SemanticRole::Group, "group"),
        (SemanticRole::Toolbar, "toolbar"),
        (SemanticRole::Region, "region"),
        (SemanticRole::Document, "document"),
        (SemanticRole::Heading, "heading"),
        (SemanticRole::Label, "label"),
        (SemanticRole::Link, "link"),
        (SemanticRole::Image, "image"),
        (SemanticRole::Button, "button"),
        (SemanticRole::ToggleButton, "togglebutton"),
        (SemanticRole::Checkbox, "checkbox"),
        (SemanticRole::Switch, "switch"),
        (SemanticRole::RadioGroup, "radiogroup"),
        (SemanticRole::Radio, "radio"),
        (SemanticRole::TextBox, "textbox"),
        (SemanticRole::SearchBox, "searchbox"),
        (SemanticRole::SpinButton, "spinbutton"),
        (SemanticRole::Slider, "slider"),
        (SemanticRole::ProgressBar, "progressbar"),
        (SemanticRole::Scrollbar, "scrollbar"),
        (SemanticRole::ScrollArea, "scrollarea"),
        (SemanticRole::List, "list"),
        (SemanticRole::ListItem, "listitem"),
        (SemanticRole::ListBox, "listbox"),
        (SemanticRole::OptionItem, "option"),
        (SemanticRole::ComboBox, "combobox"),
        (SemanticRole::Table, "table"),
        (SemanticRole::ColumnHeader, "columnheader"),
        (SemanticRole::RowHeader, "rowheader"),
        (SemanticRole::Row, "row"),
        (SemanticRole::Cell, "cell"),
        (SemanticRole::Tree, "tree"),
        (SemanticRole::TreeItem, "treeitem"),
        (SemanticRole::TabList, "tablist"),
        (SemanticRole::Tab, "tab"),
        (SemanticRole::TabPanel, "tabpanel"),
        (SemanticRole::Menu, "menu"),
        (SemanticRole::MenuItem, "menuitem"),
        (SemanticRole::Tooltip, "tooltip"),
        (SemanticRole::Popover, "popover"),
        (SemanticRole::Dialog, "dialog"),
        (SemanticRole::AlertDialog, "alertdialog"),
        (SemanticRole::Alert, "alert"),
        (SemanticRole::Status, "status"),
        (
            SemanticRole::Custom("diagram-canvas".into()),
            "diagram-canvas",
        ),
    ];
    for (role, expected) in roles {
        assert_eq!(role.as_str(), expected);
    }

    assert_eq!(CheckedState::from(false), CheckedState::Unchecked);
    assert_eq!(CheckedState::from(true), CheckedState::Checked);
    assert!(!CheckedState::Unchecked.is_checked());
    assert!(CheckedState::Checked.is_checked());
    assert!(!CheckedState::Mixed.is_checked());

    let sem = NodeSemantics::new(SemanticRole::Slider, "Volume")
        .with_value("75%")
        .with_checked(CheckedState::Mixed)
        .with_selected(true)
        .with_expanded(false)
        .with_busy(true)
        .with_invalid(true)
        .with_numeric(NumericSemantics::new(75.0).range(0.0, 100.0));
    assert_eq!(sem.role, SemanticRole::Slider);
    assert_eq!(sem.label, "Volume");
    assert_eq!(sem.value, "75%");
    assert_eq!(sem.checked, Some(CheckedState::Mixed));
    assert_eq!(sem.selected, Some(true));
    assert_eq!(sem.expanded, Some(false));
    assert!(sem.busy);
    assert!(sem.invalid);
    assert_eq!(
        sem.numeric,
        Some(NumericSemantics {
            value: 75.0,
            min: Some(0.0),
            max: Some(100.0),
        })
    );
}

#[test]
fn bind_semantics_and_deferred_semantics_preserve_registered_actions() {
    let mut tree = UiTree::new().unwrap();
    let busy = signal(false).unwrap();
    let checked = signal(CheckedState::Unchecked).unwrap();
    let clear_sem = signal(false).unwrap();

    let id = tree
        .mount(
            tree.root(),
            node()
                .on_action(Action::new("toggle.flip", "Flip toggle"), |ev, _, cmds| {
                    cmds.set_semantics(
                        ev.target,
                        Some(
                            NodeSemantics::new(SemanticRole::Checkbox, "Imperative")
                                .with_checked(CheckedState::Mixed)
                                .with_invalid(true),
                        ),
                    );
                })
                .bind_semantics(move || {
                    if clear_sem.get()? {
                        return Ok(None);
                    }
                    Ok(Some(
                        NodeSemantics::new(SemanticRole::Checkbox, "Sync")
                            .with_checked(checked.get()?)
                            .with_busy(busy.get()?),
                    ))
                }),
        )
        .unwrap();

    let sem = tree.semantics(id).unwrap().unwrap();
    assert_eq!(sem.role, SemanticRole::Checkbox);
    assert_eq!(sem.label, "Sync");
    assert_eq!(sem.checked, Some(CheckedState::Unchecked));
    assert!(!sem.busy);
    assert_eq!(sem.actions, ["toggle.flip"]);

    busy.set(true).unwrap();
    checked.set(CheckedState::Checked).unwrap();
    tree.flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    let sem = tree.semantics(id).unwrap().unwrap();
    assert_eq!(sem.checked, Some(CheckedState::Checked));
    assert!(sem.busy);
    assert_eq!(sem.actions, ["toggle.flip"]);

    // Deferred UiCommands::set_semantics inside Action handler preserves actions.
    assert!(tree.invoke_action(id, "toggle.flip").unwrap());
    let sem = tree.semantics(id).unwrap().unwrap();
    assert_eq!(sem.label, "Imperative");
    assert_eq!(sem.checked, Some(CheckedState::Mixed));
    assert!(sem.invalid);
    assert_eq!(sem.actions, ["toggle.flip"]);

    // UiCommandSender::set_semantics also preserves actions.
    let sender = tree.command_sender();
    sender
        .set_semantics(
            id,
            Some(
                NodeSemantics::new(SemanticRole::Switch, "Sender")
                    .with_numeric(NumericSemantics::new(1.0).range(0.0, 1.0)),
            ),
        )
        .unwrap();
    tree.flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    let sem = tree.semantics(id).unwrap().unwrap();
    assert_eq!(sem.role, SemanticRole::Switch);
    assert_eq!(sem.label, "Sender");
    assert_eq!(sem.actions, ["toggle.flip"]);

    // Clearing optional semantics on an action-bearing node keeps registered actions.
    clear_sem.set(true).unwrap();
    tree.flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    let sem = tree.semantics(id).unwrap().unwrap();
    assert_eq!(sem.role, SemanticRole::Generic);
    assert_eq!(sem.actions, ["toggle.flip"]);
}

#[test]
fn deferred_theme_composite_rotation_and_scoped_update_commands() {
    let mut tree = UiTree::new().unwrap();
    let theme = Theme::from_toml(
        r##"
        version = 1
        [rules.chip]
        background = "#224466"
        [rules.chip-active]
        border_color = "#ff8800"
        "##,
    )
    .unwrap();
    tree.set_theme(theme).unwrap();

    let target = tree
        .mount(
            tree.root(),
            node().theme_type("chip").style(Style {
                layout: LayoutStyle {
                    width: Length::Points(40.0),
                    height: Length::Points(20.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )
        .unwrap();

    let sender = tree.scoped_command_sender(target).unwrap();
    sender
        .set_theme_variant(target, "chip", "chip-active")
        .unwrap();
    sender
        .set_composite(target, Affine::new([1.0, 0.0, 0.0, 1.0, 6.0, 4.0]), 0.5)
        .unwrap();
    sender
        .set_repeating_rotation(target, Point::new(20.0, 10.0), Duration::from_millis(800))
        .unwrap();
    sender
        .update(target, move |tree| {
            let child = tree.mount(target, node())?;
            tree.set_visible(child, false)
        })
        .unwrap();

    let flushed = tree
        .flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    assert!(
        flushed
            .reports
            .iter()
            .flat_map(|r| &r.outcomes)
            .all(|o| o.result.is_ok())
    );
    assert_eq!(tree.children(target).unwrap().len(), 1);
    assert!(tree.is_composited(tree.node(target).unwrap()));

    sender.clear_composite(target).unwrap();
    sender.clear_repeating_rotation(target).unwrap();
    sender.set_theme_type(target, "chip").unwrap();
    tree.flush_updates(Size::new(200.0, 100.0), |_, _, _| {})
        .unwrap();
    assert!(!tree.is_composited(tree.node(target).unwrap()));
}

#[test]
fn editable_commit_sync_idempotent_source_and_ime_preedit_staging() {
    let vp = Size::new(320.0, 120.0);
    let (fonts, text_style) = editor_fixture();
    let mut tree = UiTree::with_text_system(fonts).unwrap();

    let commits: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let commits_clone = Rc::clone(&commits);
    let mirror = tree
        .mount(tree.root(), text("", text_style.clone()))
        .unwrap();

    let control = Editable::new("hello", EditMode::SingleLine);
    let field = tree
        .mount(
            tree.root(),
            editable_text(control.clone(), text_style)
                .semantics(NodeSemantics::new(SemanticRole::TextBox, "Title"))
                .style(Style {
                    layout: LayoutStyle {
                        width: Length::Points(240.0),
                        height: Length::Points(32.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_editor_commit(move |committed, _, cmds| {
                    commits_clone.borrow_mut().push(committed.to_owned());
                    cmds.set_text(mirror, committed.to_owned());
                }),
        )
        .unwrap();

    // Initial semantics value is populated from Editor::source().
    assert_eq!(tree.semantics(field).unwrap().unwrap().value, "hello");
    tree.focus(field).unwrap();
    control
        .editor()
        .borrow_mut()
        .set_selection(Selection::caret(5))
        .unwrap();
    tree.refresh_editor(field).unwrap();

    // Typing updates NodeSemantics.value, fires on_editor_commit, and drains emitted commands.
    let state = tree.focused_editor_state(vp).unwrap().unwrap();
    let typed = native_event(
        &state,
        1,
        TextInputEdit::Commit {
            range: 5..5,
            text: "!".into(),
            kind: TextCommitKind::Typing,
        },
    );
    assert!(tree.apply_text_input_event(typed, vp).unwrap());
    assert_eq!(tree.semantics(field).unwrap().unwrap().value, "hello!");
    assert_eq!(commits.borrow().as_slice(), ["hello!"]);
    assert_eq!(tree.rich_text_source(mirror).unwrap().as_str(), "hello!");

    // Calling set_editor_source with identical text is a no-op preserving caret & undo.
    control
        .editor()
        .borrow_mut()
        .set_selection(Selection::caret(2))
        .unwrap();
    assert!(control.editor().borrow().can_undo());
    assert!(!tree.set_editor_source(field, "hello!").unwrap());
    assert_eq!(control.editor().borrow().selection(), Selection::caret(2));
    assert!(control.editor().borrow().can_undo());
    assert_eq!(commits.borrow().len(), 1);

    // Programmatic set_editor_source while unmarked updates text & semantics without feedback loop.
    assert!(tree.set_editor_source(field, "alpha").unwrap());
    assert_eq!(control.editor().borrow().source(), "alpha");
    assert_eq!(tree.semantics(field).unwrap().unwrap().value, "alpha");
    assert_eq!(commits.borrow().len(), 1);

    assert_staged_source_applies_on_commit(&mut tree, &control, field, vp, &commits);

    // 5A-1 Part B: Staged external source also applies when Escape cancels active preedit!
    let state = tree.focused_editor_state(vp).unwrap().unwrap();
    let len = state.text.len();
    let mark2 = native_event(
        &state,
        state.acknowledged + 1,
        TextInputEdit::SetMarked {
            range: len..len,
            text: "ni".into(),
            selection: 2..2,
        },
    );
    assert!(tree.apply_text_input_event(mark2, vp).unwrap());
    assert!(
        !tree
            .set_editor_source(field, "staged-after-escape")
            .unwrap()
    );
    assert!(control.editor().borrow().presentation().marked.is_some());

    let esc = WindowEvent::Key {
        code: KeyCode::Escape,
        logical: LogicalKey::Named(KeyCode::Escape),
        modifiers: KeyModifiers::default(),
        pressed: true,
        repeat: false,
        timestamp: Duration::from_millis(50),
    };
    let res = tree.dispatch(&esc, vp, |_, _, _| {}).unwrap();
    assert!(res.key_handled);
    assert!(control.editor().borrow().presentation().marked.is_none());
    assert_eq!(control.editor().borrow().source(), "staged-after-escape");
    assert_eq!(
        tree.semantics(field).unwrap().unwrap().value,
        "staged-after-escape"
    );
}

fn assert_staged_source_applies_on_commit(
    tree: &mut UiTree,
    control: &Editable,
    field: NodeId,
    vp: Size,
    commits: &RefCell<Vec<String>>,
) {
    // 5A-1 Part A: External set_editor_source during active IME preedit stages until Commit.
    let state = tree.focused_editor_state(vp).unwrap().unwrap();
    let mark = native_event(
        &state,
        state.acknowledged + 1,
        TextInputEdit::SetMarked {
            range: 5..5,
            text: "beta".into(),
            selection: 4..4,
        },
    );
    assert!(tree.apply_text_input_event(mark, vp).unwrap());
    let marked_state = tree.focused_editor_state(vp).unwrap().unwrap();
    assert_eq!(marked_state.marked, Some(5..9));
    assert_eq!(marked_state.text, "alphabeta");

    // Stage via UiCommandSender during active preedit: preedit session & marked stay intact!
    tree.command_sender()
        .set_editor_source(field, "staged-after-commit")
        .unwrap();
    tree.flush_updates(vp, |_, _, _| {}).unwrap();
    let still_marked = tree.focused_editor_state(vp).unwrap().unwrap();
    assert_eq!(still_marked.session, marked_state.session);
    assert_eq!(still_marked.marked, Some(5..9));
    assert_eq!(control.editor().borrow().source(), "alpha");

    // Committing IME ends preedit and immediately applies the staged external source.
    let commit = native_event(
        &still_marked,
        still_marked.acknowledged + 1,
        TextInputEdit::Commit {
            range: 5..9,
            text: "BETA".into(),
            kind: TextCommitKind::Composition,
        },
    );
    assert!(tree.apply_text_input_event(commit, vp).unwrap());
    assert_eq!(control.editor().borrow().source(), "staged-after-commit");
    assert_eq!(
        tree.semantics(field).unwrap().unwrap().value,
        "staged-after-commit"
    );
    assert_eq!(
        commits.borrow().last().map(String::as_str),
        Some("staged-after-commit")
    );
}

#[test]
fn auto_scroll_scroll_signal_and_zero_lag_listener_settle_on_frame_one() {
    let mut tree = UiTree::new().unwrap();
    let (vp_id, thumb_id) = mount_scroll_fixture(&mut tree);

    let sig = tree.scroll_signal(vp_id).unwrap();

    // Attach a scroll listener that positions & sizes `thumb_id` synchronously on Frame 1.
    let notifications = Rc::new(Cell::new(0usize));
    let count = Rc::clone(&notifications);
    tree.add_scroll_listener(vp_id, move |state, tree| {
        count.set(count.get() + 1);
        let track_h = state.viewport.height();
        let (top, h) = if state.max_offset.y() <= 0.0 || track_h <= 0.0 {
            (0.0, 0.0)
        } else {
            let thumb_h = track_h * state.viewport.height() / state.content.height();
            let top = (track_h - thumb_h) * (state.offset.y() / state.max_offset.y());
            (top, thumb_h)
        };
        let mut inset = Edges::all(Length::Auto);
        inset.left = Length::Points(2.0);
        inset.top = Length::Points(top);
        tree.set_style(
            thumb_id,
            Style {
                layout: LayoutStyle {
                    position: Position::Absolute,
                    width: Length::Points(8.0),
                    height: Length::Points(h),
                    inset,
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        Ok(())
    })
    .unwrap();

    // Frame 1 layout:
    // Window is 212x104 -> scroller is 200x104 with 2pt border => padding box 196x100.
    // 3 visible children of 80pt + 10pt bottom margin each + 10pt top & 10pt bottom padding:
    // child 0: top 10..90, child 1: 100..180, child 2: 190..270 (+10 margin +10 pad = 290).
    let win = Size::new(212.0, 104.0);
    tree.layout(win).unwrap();

    let state = tree.scroll_state(vp_id).unwrap();
    assert_eq!(state.viewport, Size::new(196.0, 100.0));
    assert_eq!(state.content, Size::new(196.0, 290.0));
    assert_eq!(state.max_offset, Point::new(0.0, 190.0));
    assert_eq!(state.offset, Point::new(0.0, 0.0));
    assert_eq!(sig.get().unwrap(), state);

    // Zero Frame-1 lag: thumb's committed layout box is ALREADY settled in this same layout call!
    let expected_thumb_h = 100.0 * 100.0 / 290.0;
    let thumb_bounds = tree.bounds(thumb_id).unwrap();
    assert!((thumb_bounds.size().height() - expected_thumb_h).abs() < 1e-4);
    assert!((thumb_bounds.origin().y() - 0.0).abs() < 1e-4);

    // Wheel scroll synchronously updates ScrollState, scroll_signal, and thumb style.
    tree.dispatch(
        &WindowEvent::Wheel {
            position: Point::new(50.0, 50.0),
            delta_x: 0.0,
            delta_y: 95.0,
            timestamp: Duration::from_millis(16),
        },
        win,
        |_, _, _| {},
    )
    .unwrap();
    tree.layout(win).unwrap();
    let scrolled = tree.scroll_state(vp_id).unwrap();
    assert_eq!(scrolled.offset, Point::new(0.0, 95.0));
    assert_eq!(sig.get().unwrap().offset, Point::new(0.0, 95.0));
    let expected_top = (100.0 - expected_thumb_h) * 0.5;
    assert!((tree.bounds(thumb_id).unwrap().origin().y() - expected_top).abs() < 1e-4);

    // Shrinking window width keeps disabled horizontal axis equal to pad_w (never horizontally scrollable!),
    // and expanding height clamps scroll offset & settles with layout_with too!
    let mut external_engine = TaffyLayout::new();
    tree.layout_with(&mut external_engine, Size::new(152.0, 254.0))
        .unwrap();
    let resized = tree.scroll_state(vp_id).unwrap();
    assert_eq!(resized.viewport, Size::new(136.0, 250.0));
    assert_eq!(resized.content, Size::new(136.0, 290.0));
    assert_eq!(resized.max_offset, Point::new(0.0, 40.0));
    assert_eq!(resized.offset, Point::new(0.0, 40.0));
    let resized_thumb_h = 250.0 * 250.0 / 290.0;
    assert!((tree.bounds(thumb_id).unwrap().size().height() - resized_thumb_h).abs() < 1e-4);
    assert!((tree.bounds(thumb_id).unwrap().origin().y() - (250.0 - resized_thumb_h)).abs() < 1e-4);
}

fn mount_scroll_fixture(tree: &mut UiTree) -> (NodeId, NodeId) {
    let viewport_holder = Rc::new(Cell::new(None));
    let thumb_holder = Rc::new(Cell::new(None));
    let vp_cell = Rc::clone(&viewport_holder);
    let th_cell = Rc::clone(&thumb_holder);

    let row_style = Style {
        layout: LayoutStyle {
            height: Length::Points(80.0),
            flex_shrink: 0.0,
            margin: Edges {
                bottom: Length::Points(10.0),
                ..Edges::all(Length::Points(0.0))
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let mut hidden_style = row_style.clone();
    hidden_style.layout.display = Display::None;

    let scroller = node()
        .auto_scroll(ScrollAxes::VERTICAL)
        .style(Style {
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                border_width: Edges::all(2.0),
                padding: Edges::all(Length::Points(10.0)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(node().style(row_style.clone()))
        .child(node().style(row_style.clone()))
        .child(node().style(row_style))
        .child(node().style(hidden_style))
        .on_mount(move |id| vp_cell.set(Some(id)));

    let track = node()
        .style(Style {
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Points(12.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        width: Length::Points(8.0),
                        height: Length::Points(0.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_mount(move |id| th_cell.set(Some(id))),
        );

    tree.mount(
        tree.root(),
        node()
            .style(Style {
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Row,
                    width: Length::Percent(1.0),
                    height: Length::Percent(1.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(scroller)
            .child(track),
    )
    .unwrap();

    let vp_id = viewport_holder.get().unwrap();
    let thumb_id = thumb_holder.get().unwrap();
    (vp_id, thumb_id)
}

#[test]
fn blur_cancel_and_both_axis_auto_scroll_with_sender_offset() {
    let vp = Size::new(320.0, 120.0);
    let (fonts, text_style) = editor_fixture();
    let mut tree = UiTree::with_text_system(fonts).unwrap();

    let control = Editable::new("seed", EditMode::SingleLine);
    let field = tree
        .mount(
            tree.root(),
            editable_text(control.clone(), text_style)
                .semantics(NodeSemantics::new(SemanticRole::SearchBox, "Filter"))
                .style(Style {
                    layout: LayoutStyle {
                        width: Length::Points(200.0),
                        height: Length::Points(30.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        )
        .unwrap();
    tree.focus(field).unwrap();

    // Stage during IME mark, then cancel via TextInputEdit::Cancel -> staged source applies.
    let state = tree.focused_editor_state(vp).unwrap().unwrap();
    let mark = native_event(
        &state,
        state.acknowledged + 1,
        TextInputEdit::SetMarked {
            range: 4..4,
            text: "ing".into(),
            selection: 3..3,
        },
    );
    tree.apply_text_input_event(mark, vp).unwrap();
    assert!(!tree.set_editor_source(field, "after-cancel").unwrap());
    let marked = tree.focused_editor_state(vp).unwrap().unwrap();
    let cancel = native_event(&marked, marked.acknowledged + 1, TextInputEdit::Cancel);
    assert!(tree.apply_text_input_event(cancel, vp).unwrap());
    assert_eq!(control.editor().borrow().source(), "after-cancel");
    assert_eq!(
        tree.semantics(field).unwrap().unwrap().value,
        "after-cancel"
    );

    // Stage during IME mark, then blur -> staged source applies on focus loss.
    let state = tree.focused_editor_state(vp).unwrap().unwrap();
    let len = state.text.len();
    let mark_blur = native_event(
        &state,
        state.acknowledged + 1,
        TextInputEdit::SetMarked {
            range: len..len,
            text: "xyz".into(),
            selection: 3..3,
        },
    );
    tree.apply_text_input_event(mark_blur, vp).unwrap();
    assert!(!tree.set_editor_source(field, "after-blur").unwrap());
    tree.clear_focus().unwrap();
    assert_eq!(control.editor().borrow().source(), "after-blur");
    assert_eq!(tree.semantics(field).unwrap().unwrap().value, "after-blur");

    // ScrollAxes::BOTH + UiCommandSender::set_scroll_offset
    let area = tree
        .mount(
            tree.root(),
            node()
                .auto_scroll(ScrollAxes::BOTH)
                .style(Style {
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        width: Length::Points(100.0),
                        height: Length::Points(80.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(node().style(Style {
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        width: Length::Points(260.0),
                        height: Length::Points(190.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })),
        )
        .unwrap();
    tree.layout(vp).unwrap();
    assert_eq!(
        tree.scroll_state(area).unwrap(),
        ScrollState {
            viewport: Size::new(100.0, 80.0),
            content: Size::new(260.0, 190.0),
            max_offset: Point::new(160.0, 110.0),
            offset: Point::new(0.0, 0.0),
        }
    );
    tree.command_sender()
        .set_scroll_offset(area, Point::new(45.0, 70.0))
        .unwrap();
    tree.flush_updates(vp, |_, _, _| {}).unwrap();
    assert_eq!(
        tree.scroll_state(area).unwrap().offset,
        Point::new(45.0, 70.0)
    );
}
