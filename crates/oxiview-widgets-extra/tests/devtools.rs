//! Source and trace model invariants and native retained inspector behavior.
#![cfg(feature = "devtools")]

use oxiview_base::{Point, Size};
use oxiview_core::{NodeId, UiTree};
use oxiview_platform::{PointerButton, WindowEvent};
use oxiview_reactive::signal;
use oxiview_widgets_extra::devtools::*;
use std::time::Duration;
type Test = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(700., 400.);
fn span(id: &str, depth: usize, start_us: f64, duration_us: f64) -> FlameSpan {
    FlameSpan {
        id: id.into(),
        label: id.into(),
        category: "runtime".into(),
        depth,
        start_us,
        duration_us,
        self_us: None,
        detail: None,
    }
}
fn trace() -> Result<FlameTrace, oxiview_widgets_extra::Error> {
    FlameTrace::new(vec![
        span("root", 0, 0., 1000.),
        span("first", 1, 200., 200.),
        span("next", 1, 500., 250.),
    ])
}
fn find_text(t: &UiTree, id: NodeId, text: &str) -> Option<NodeId> {
    if t.text_source(id).is_ok_and(|s| s == text) {
        return Some(id);
    }
    t.children(id)
        .ok()?
        .iter()
        .find_map(|&n| find_text(t, n, text))
}
#[test]
fn unified_input_and_lcs_preserve_coordinates() {
    let doc = DiffDocument::from_unified(
        "--- a\n+++ b\n@@ -4,2 +7,2 @@ title\n same\n--- source\n+++ source\n",
    );
    assert_eq!((doc.old_label.as_str(), doc.new_label.as_str()), ("a", "b"));
    assert_eq!(
        (doc.hunk_count(), doc.removed_count(), doc.added_count()),
        (1, 1, 1)
    );
    assert_eq!(doc.hunks[0].lines[1].old_number, Some(5));
    assert_eq!(doc.hunks[0].lines[2].new_number, Some(8));
    for bad in [
        "@@",
        "@@ -x +1 @@\n+bad",
        "\0✖",
        "@@ -999999999999999999999 +0 @@",
    ] {
        let _ = DiffDocument::from_unified(bad);
    }
    let doc = DiffDocument::from_texts_with_context(
        "a",
        "a\nb\nc\nd\ne\nf\ng",
        "b",
        "A\nb\nc\nd\ne\nf\nG",
        1,
    );
    assert_eq!(
        (doc.hunk_count(), doc.removed_count(), doc.added_count()),
        (2, 2, 2)
    );
}
#[test]
fn exclusive_time_unions_overlapping_children() -> Test {
    let t = FlameTrace::new(vec![
        span("parent", 0, 0., 100.),
        span("b", 1, 20., 50.),
        span("a", 1, 10., 30.),
        span("leaf", 2, 25., 5.),
    ])?;
    assert_eq!(t.spans()[0].self_us, Some(40.));
    assert_eq!(t.matched_time_us("RUNTIME"), 100.);
    assert_eq!(t.max_depth(), 2);
    assert!(FlameTrace::new(vec![span("bad", 0, f64::NAN, 0.)]).is_err());
    assert!(FlameTrace::new(vec![span("x", 0, 0., 1.), span("x", 0, 1., 1.)]).is_err());
    Ok(())
}
#[test]
fn diff_switches_mode_expands_context_and_navigates() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let mode = signal(DiffLayoutMode::Unified)?;
    let active = signal(0)?;
    let doc = DiffDocument::from_texts_with_context("a", "a\nb\nc\nd\ne", "b", "A\nb\nc\nd\nE", 0);
    let root = tree.mount(
        tree.root(),
        DiffView::new(doc).active_hunk(active).mode(mode).view(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(find_text(&tree, root, "A").is_some());
    assert!(find_text(&tree, root, "c").is_none());
    let fold = find_text(&tree, root, "⋯ 3 unchanged lines").ok_or("missing fold")?;
    let rect = tree.bounds(fold)?;
    let p = Point::new(rect.origin().x() + 2., rect.origin().y() + 2.);
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                position: p,
                pressed,
                timestamp: Duration::ZERO,
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(find_text(&tree, root, "c").is_some());
    mode.set(DiffLayoutMode::Split)?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(find_text(&tree, root, "A").is_some());
    tree.invoke_action(root, "next-hunk")?;
    assert_eq!(active.get()?, 1);
    Ok(())
}
#[test]
fn profiler_click_focus_and_keyboard_traversal() -> Test {
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let focus = signal(None)?;
    let selection = signal(None)?;
    let query = signal(String::new())?;
    let layout = signal(FlameLayout::IcicleTopDown)?;
    let root = tree.mount(
        tree.root(),
        Flamegraph::new(trace()?)
            .focused_span(focus)
            .selected_span(selection)
            .search_query(query)
            .layout_direction(layout)
            .view(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let label = find_text(&tree, root, "first").ok_or("missing span")?;
    let r = tree.bounds(label)?;
    assert!(r.size().width() > 40., "{r:?}");
    let p = Point::new(r.origin().x() + 3., r.origin().y() + 4.);
    tree.dispatch(
        &WindowEvent::PointerButton {
            button: PointerButton::Primary,
            position: p,
            pressed: true,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    assert_eq!(focus.get()?.as_deref(), Some("first"));
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(tree.bounds(label)?.size().width() > r.size().width() * 3.);
    tree.dispatch(
        &WindowEvent::PointerButton {
            button: PointerButton::Primary,
            position: p,
            pressed: false,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    tree.dispatch(
        &WindowEvent::Key {
            code: oxiview_platform::KeyCode::ArrowRight,
            logical: oxiview_platform::LogicalKey::Named(oxiview_platform::KeyCode::ArrowRight),
            modifiers: Default::default(),
            pressed: true,
            repeat: false,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;

    assert_eq!(selection.get()?.as_deref(), Some("next"));
    tree.invoke_action(root, "parent")?;
    assert_eq!(selection.get()?.as_deref(), Some("root"));
    tree.invoke_action(root, "reset")?;
    assert_eq!(focus.get()?, None);
    query.set("FiRsT".into())?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(find_text(&tree, root, "Matched 200.00 µs (20.0%)").is_some());
    layout.set(FlameLayout::FlameBottomUp)?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert!(tree.bounds(label)?.origin().y() < r.origin().y());
    Ok(())
}

#[test]
fn diff_keyboard_reveals_the_next_hunk_and_paints_change_ink() -> Test {
    use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
    use oxiview_style::linear::LinearPalette;
    let old = (0..60).map(|n| format!("old {n}\n")).collect::<String>() + "shared\nending";
    let new = (0..60).map(|n| format!("new {n}\n")).collect::<String>() + "shared\nchanged";
    let doc = DiffDocument::from_texts_with_context("Old", &old, "New", &new, 0);
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let active = signal(0)?;
    let root = tree.mount(tree.root(), DiffView::new(doc).active_hunk(active).view())?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let heading = find_text(&tree, root, "Hunk 2").ok_or("missing hunk")?;
    let before = tree.bounds(heading)?;
    assert!(before.origin().y() > SIZE.height(), "{before:?}");
    tree.focus(root)?;
    tree.dispatch(
        &WindowEvent::Key {
            code: KeyCode::KeyJ,
            logical: LogicalKey::Character("j".into()),
            modifiers: KeyModifiers::default(),
            pressed: true,
            repeat: false,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    assert_eq!(active.get()?, 1);
    tree.flush_updates(SIZE, |_, _, _| {})?;
    let after = tree.bounds(heading)?;
    assert!(after.origin().y() < SIZE.height(), "{after:?}");
    let code = find_text(&tree, root, "changed").ok_or("missing row")?;
    let row = tree.parent(code)?.ok_or("missing cell")?;
    let bar = tree.children(row)?[0];
    assert_eq!(
        tree.style(row)?.background,
        LinearPalette::light().diff_add_bg
    );
    assert_eq!(
        tree.style(bar)?.background,
        LinearPalette::light().diff_add_accent
    );
    assert_eq!(tree.bounds(bar)?.size().width(), 2.);
    Ok(())
}

#[test]
fn diff_tab_reaches_selectable_lines_in_both_layouts() -> Test {
    use oxiview_platform::KeyCode;
    for mode in [DiffLayoutMode::Unified, DiffLayoutMode::Split] {
        let doc = DiffDocument::from_texts_with_context("Old", "before", "New", "after", 0);
        let selected = signal(Vec::new())?;
        let mut tree = UiTree::new()?;
        tree.layout(SIZE)?;
        let root = tree.mount(
            tree.root(),
            DiffView::new(doc)
                .mode(signal(mode)?)
                .on_select_line(move |i, line| {
                    let _ = selected.update(|v| v.push((i, line.text)));
                })
                .view(),
        )?;
        tree.flush_updates(SIZE, |_, _, _| {})?;
        let text = find_text(&tree, root, "after").ok_or("missing added text")?;
        let line = tree.parent(text)?.ok_or("missing added cell")?;
        let sem = tree.semantics(line)?.ok_or("missing line semantics")?;
        assert_eq!(sem.role, oxiview_core::SemanticRole::Button);
        assert_eq!(sem.label, "Line 1 + after");
        for _ in 0..16 {
            if tree.focused_node() == Some(line) {
                break;
            }
            diff_key(&mut tree, KeyCode::Tab)?;
        }
        assert_eq!(tree.focused_node(), Some(line));
        diff_key(&mut tree, KeyCode::Enter)?;
        diff_key(&mut tree, KeyCode::Space)?;
        assert_eq!(selected.get()?, vec![(0, "after".to_owned()); 2]);
    }
    Ok(())
}

fn diff_key(tree: &mut UiTree, key: oxiview_platform::KeyCode) -> Test {
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: key,
                logical: oxiview_platform::LogicalKey::Named(key),
                modifiers: Default::default(),
                pressed,
                repeat: false,
                timestamp: Duration::ZERO,
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    Ok(())
}
