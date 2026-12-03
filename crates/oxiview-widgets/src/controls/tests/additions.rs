//! Mounted regression coverage for standard control input, focus and model synchronization.

use super::*;
use oxiview_core::{CheckedState, SemanticRole};
use oxiview_reactive::signal;
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn flush(tree: &mut UiTree) -> TestResult {
    for report in tree.flush_updates(VIEWPORT, |_, _, _| {})?.reports {
        for outcome in report.outcomes {
            outcome.result?;
        }
    }
    Ok(())
}
fn press(tree: &mut UiTree, code: KeyCode) -> TestResult {
    for down in [true, false] {
        send(tree, key(code, down))?;
    }
    flush(tree)
}
fn find(tree: &UiTree, role: SemanticRole, label: &str) -> Option<NodeId> {
    let mut pending = vec![tree.root()];
    while let Some(id) = pending.pop() {
        if tree
            .semantics(id)
            .ok()
            .flatten()
            .is_some_and(|s| s.role == role && s.label == label)
        {
            return Some(id);
        }
        pending.extend(tree.children(id).ok()?);
    }
    None
}
fn click(tree: &mut UiTree, id: NodeId) -> TestResult {
    tree.layout(VIEWPORT)?;
    let [l, t, r, b] = tree.bounds(id)?.edges();
    for down in [true, false] {
        send(tree, pointer(Point::new((l + r) / 2., (t + b) / 2.), down))?;
    }
    flush(tree)
}

#[test]
fn mixed_checkbox_uses_retained_state_and_shared_keyboard_activation() -> TestResult {
    let mut tree = UiTree::with_text_system(system()?)?;
    let state = signal(CheckedState::Mixed)?;
    let toggle = Toggle::default();
    let id = tree.mount(
        tree.root(),
        toggle.bound_mixed_view("All", typography(), state),
    )?;
    assert_eq!(
        tree.semantics(id)?.and_then(|s| s.checked),
        Some(CheckedState::Mixed)
    );
    tree.focus(id)?;
    press(&mut tree, KeyCode::Space)?;
    assert_eq!(state.get()?, CheckedState::Checked);
    click(&mut tree, id)?;
    assert_eq!(state.get()?, CheckedState::Unchecked);
    Ok(())
}

#[test]
fn radio_skips_unavailable_choices_and_wraps() -> TestResult {
    let mut tree = UiTree::with_text_system(system()?)?;
    let state = signal(0)?;
    let group = RadioGroup::new(
        state,
        vec![
            RadioOption::new(1, "First"),
            RadioOption::new(2, "Unavailable").disabled(true),
            RadioOption::new(3, "Third"),
        ],
    )
    .view(typography())?;
    tree.mount(tree.root(), group)?;
    press(&mut tree, KeyCode::Tab)?;
    assert_eq!(
        tree.focused_node(),
        find(&tree, SemanticRole::Radio, "First")
    );
    press(&mut tree, KeyCode::ArrowUp)?;
    assert_eq!(state.get()?, 3);
    assert_eq!(
        tree.focused_node(),
        find(&tree, SemanticRole::Radio, "Third")
    );
    press(&mut tree, KeyCode::ArrowRight)?;
    assert_eq!(state.get()?, 1);
    Ok(())
}

#[test]
fn number_steps_commits_clamps_and_restores_invalid_drafts() -> TestResult {
    let mut tree = UiTree::with_text_system(system()?)?;
    let value = signal(1.)?;
    tree.mount(
        tree.root(),
        NumberInput::new(value, 0.0..=10.)
            .precision(2)
            .step(0.5)
            .unit("px")
            .view(typography()),
    )?;
    flush(&mut tree)?;
    let id = find(&tree, SemanticRole::SpinButton, "Value").ok_or("missing number")?;
    tree.focus(id)?;
    press(&mut tree, KeyCode::PageUp)?;
    assert_eq!(value.get()?, 6.);
    tree.set_editor_source(id, "999")?;
    press(&mut tree, KeyCode::Enter)?;
    assert_eq!(value.get()?, 10.);
    let plus = find(&tree, SemanticRole::Button, "Increase").ok_or("missing stepper")?;
    assert!(tree.interaction_state(plus)?.disabled);
    tree.set_editor_source(id, "invalid")?;
    press(&mut tree, KeyCode::Enter)?;
    assert_eq!(
        tree.focused_editor_state(VIEWPORT)?
            .ok_or("missing editor")?
            .text,
        "10.00"
    );
    tree.set_editor_source(id, "3.75")?;
    tree.clear_focus()?;
    flush(&mut tree)?;
    assert_eq!(value.get()?, 3.75);
    let minus = find(&tree, SemanticRole::Button, "Decrease").ok_or("missing stepper")?;
    click(&mut tree, minus)?;
    assert_eq!(value.get()?, 3.25);
    Ok(())
}

#[test]
fn multiline_count_limits_commits_and_preserves_composition() -> TestResult {
    let mut tree = UiTree::with_text_system(system()?)?;
    let value = signal("é\n猫xy".to_owned())?;
    let area = TextArea::default()
        .max_chars(Some(4))
        .show_character_count(true);
    tree.mount(tree.root(), area.bound_view("Notes", typography(), value))?;
    flush(&mut tree)?;
    assert_eq!(value.get()?, "é\n猫x");
    let id = area.node().ok_or("missing editor")?;
    let shell = tree.parent(id)?.ok_or("missing shell")?;
    let counter = *tree.children(shell)?.last().ok_or("missing count")?;
    assert_eq!(tree.text_source(counter)?, "4 / 4");
    tree.focus(id)?;
    let initial = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing session")?;
    tree.apply_text_input_event(
        TextInputEvent {
            session: TextInputSession(initial.session),
            revision: initial.input_revision,
            sequence: 1,
            edit: TextInputEdit::SetMarked {
                range: 0..0,
                text: "shi".into(),
                selection: 3..3,
            },
            timestamp: Duration::ZERO,
        },
        VIEWPORT,
    )?;
    assert!(area.set_error(&mut tree, Some("Review"))?);
    assert!(!area.set_error(&mut tree, Some("Review"))?);
    press(&mut tree, KeyCode::Enter)?;
    assert!(area.editor().borrow().presentation().marked.is_some());
    assert_eq!(tree.bounds(shell)?.size().height(), 88.);
    value.set("稿".to_owned())?;
    flush(&mut tree)?;
    assert_eq!(tree.text_source(counter)?, "4 / 4");
    let composing = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing preedit")?;
    let range = composing.marked.ok_or("missing marked text")?;
    tree.apply_text_input_event(
        TextInputEvent {
            session: TextInputSession(composing.session),
            revision: composing.input_revision,
            sequence: 2,
            edit: TextInputEdit::Commit {
                range,
                text: "诗".into(),
                kind: TextCommitKind::Composition,
            },
            timestamp: Duration::from_millis(1),
        },
        VIEWPORT,
    )?;
    flush(&mut tree)?;
    assert_eq!(area.editor().borrow().source(), "稿");
    assert_eq!(tree.text_source(counter)?, "1 / 4");
    assert!(area.set_enabled(&mut tree, false)?);
    assert!(!area.set_enabled(&mut tree, false)?);
    Ok(())
}

#[test]
fn tree_expansion_focus_and_activation_are_independent() -> TestResult {
    let mut tree = UiTree::with_text_system(system()?)?;
    let selected = signal(Some(1))?;
    let expanded = signal(BTreeSet::new())?;
    let calls = Rc::new(Cell::new(0));
    let observed = calls.clone();
    let view = TreeView::new(
        vec![
            TreeNode::new(1, "Parent")
                .child(TreeNode::new(2, "Disabled").disabled(true))
                .child(TreeNode::new(3, "Child")),
            TreeNode::new(4, "Sibling"),
        ],
        selected,
    )
    .expanded(expanded)
    .on_activate(move |key| observed.set(key))
    .view(typography());
    tree.mount(tree.root(), view)?;
    flush(&mut tree)?;
    let parent = find(&tree, SemanticRole::TreeItem, "Parent").ok_or("missing parent")?;
    tree.focus(parent)?;
    press(&mut tree, KeyCode::ArrowRight)?;
    assert!(expanded.get()?.contains(&1));
    press(&mut tree, KeyCode::ArrowRight)?;
    assert_eq!(
        tree.focused_node(),
        find(&tree, SemanticRole::TreeItem, "Child")
    );
    assert_eq!(selected.get()?, Some(1));
    let child = tree.focused_node();
    tree.clear_focus()?;
    press(&mut tree, KeyCode::Tab)?;
    assert_eq!(tree.focused_node(), child);
    assert_eq!(selected.get()?, Some(1));
    press(&mut tree, KeyCode::Enter)?;
    assert_eq!(selected.get()?, Some(3));
    assert_eq!(calls.get(), 3);
    press(&mut tree, KeyCode::ArrowLeft)?;
    assert_eq!(tree.focused_node(), Some(parent));
    press(&mut tree, KeyCode::ArrowLeft)?;
    assert!(find(&tree, SemanticRole::TreeItem, "Child").is_none());
    let sibling = find(&tree, SemanticRole::TreeItem, "Sibling").ok_or("missing sibling")?;
    click(&mut tree, sibling)?;
    assert_eq!(selected.get()?, Some(4));
    let disclosure =
        find(&tree, SemanticRole::Button, "Toggle Parent").ok_or("missing disclosure")?;
    click(&mut tree, disclosure)?;
    assert!(expanded.get()?.contains(&1));
    assert_eq!(selected.get()?, Some(4));
    assert_eq!(calls.get(), 4);
    Ok(())
}

#[test]
fn number_stepper_opacity_depends_on_the_disabling_control() -> TestResult {
    for disabled in [false, true] {
        let mut tree = UiTree::with_text_system(system()?)?;
        let value = signal(0.)?;
        let host = tree.mount(
            tree.root(),
            NumberInput::new(value, 0.0..=10.)
                .disabled(disabled)
                .view(typography()),
        )?;
        for number in [0., 5., 10.] {
            value.set(number)?;
            flush(&mut tree)?;
            assert_eq!(tree.style(host)?.opacity, if disabled { 0.5 } else { 1. });
            for (name, bound) in [("Decrease", 0.), ("Increase", 10.)] {
                let step = find(&tree, SemanticRole::Button, name).ok_or("missing stepper")?;
                assert_eq!(
                    tree.style(step)?.opacity,
                    if !disabled && number == bound {
                        0.5
                    } else {
                        1.
                    }
                );
            }
        }
    }
    Ok(())
}
