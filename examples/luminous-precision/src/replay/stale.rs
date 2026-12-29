//! Regressions for pointer feedback that outlives a replaced studio subtree.

use super::{KeyCode, KeyModifiers, PhysicalSize, Point, Replay, Result, STEP, WindowEvent};
use oxiview::{
    NodeId, UiTree,
    desktop::{ResizeToken, WindowId},
};

fn large_stage() -> Result<Replay> {
    let mut r = Replay::new(false)?;
    r.send(WindowEvent::Resized {
        display_sync: false,
        physical_size: PhysicalSize {
            width: 2553,
            height: 1322,
        },
        scale_factor: 1.,
        predicted_presentation_timestamp: r.time + STEP,
        refresh_interval: STEP,
        token: ResizeToken::new(WindowId::new(1), 1),
    })?;
    r.advance_frames(64)?;
    // Nested mounts drain their own batches before Host::event sees the outer report.
    r.window
        .tree_mut()
        .set_batch_report_handler(|batch, _, _| {
            for outcome in &batch.outcomes {
                assert!(outcome.result.is_ok(), "failed studio update: {outcome:?}");
            }
        })?;
    Ok(r)
}

fn descendant(tree: &UiTree, root: NodeId, label: &str) -> Result<NodeId> {
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if tree.semantics(id)?.is_some_and(|s| s.label == label) {
            return Ok(id);
        }
        pending.extend_from_slice(tree.children(id)?);
    }
    Err(format!("Missing {label} in {root:?}").into())
}

fn hover_grid(r: &mut Replay, grid: NodeId) -> Result<()> {
    let [l, t, right, b] = r.window.tree().bounds(grid)?.edges();
    r.move_to(Point::new((l + right) * 0.5, (t + b) * 0.5))?;
    assert!(r.window.tree().hover_path().contains(&grid));
    Ok(())
}

#[test]
fn replacing_the_hovered_stage_and_filter_keeps_the_new_grid_live() -> Result<()> {
    let mut r = large_stage()?;
    for _ in 0..2 {
        r.click(r.region("浅/深色")?)?;
        r.advance_frames(64)?;
    }
    let pointer = Point::new(1732., 430.);
    r.move_to(pointer)?;
    for _ in 0..8 {
        r.send(WindowEvent::Wheel {
            position: pointer,
            delta_x: 0.,
            delta_y: 95.,
            timestamp: r.time + STEP,
        })?;
        r.frame()?;
    }
    let keys = KeyModifiers::default();
    let original = r.region("Cursor Glowing Grid")?;
    hover_grid(&mut r, original)?;
    r.key(KeyCode::KeyT, keys)?;
    r.advance_frames(64)?;
    assert!(!r.window.tree().contains(original));
    let themed = r.region("Cursor Glowing Grid")?;
    hover_grid(&mut r, themed)?;
    let filter = r.region("Primitive category filter")?;
    r.window.tree_mut().focus(filter)?;
    r.key(KeyCode::ArrowRight, keys)?;
    assert!(!r.window.tree().contains(themed));
    // The shorter filtered grid clamps its scroll position and animates the card handoff.
    r.time += std::time::Duration::from_secs(1);
    r.advance_frames(2)?;
    let filtered = r.region("Cursor Glowing Grid")?;
    hover_grid(&mut r, filtered)?;
    r.key(KeyCode::Digit2, keys)?;
    assert_eq!(r.window.host().state.active_view.get()?, 1);
    assert!(!r.window.tree().contains(filtered));
    Ok(())
}

#[test]
fn dismissing_a_hovered_grid_inspector_leaves_command_search_usable() -> Result<()> {
    let mut r = large_stage()?;
    for name in [
        "RM: 关",
        "RM: 开",
        "浅/深色",
        "浅/深色",
        "Power mode",
        "Power mode",
    ] {
        r.click(r.region(name)?)?;
        r.advance_frames(16)?;
    }
    let keys = KeyModifiers::default();
    r.key(KeyCode::KeyM, keys)?;
    for name in [
        "光学边框 & 聚光",
        "灵动形态 & 模糊",
        "拓扑光束 & 字符",
        "全部 (8)",
    ] {
        r.click(r.region(name)?)?;
        r.advance_frames(4)?;
    }
    let source = r.region("primitive-02")?;
    let inspect = descendant(r.window.tree(), source, "Inspect card")?;
    r.click(inspect)?;
    r.advance_frames(45)?;
    r.click(r.region("Show interactive example")?)?;
    r.advance_frames(20)?;
    let tree = r.window.tree();
    let modal = *tree
        .active_overlays()
        .last()
        .ok_or("Missing grid inspector")?;
    let grid = descendant(tree, modal, "Cursor Glowing Grid")?;
    hover_grid(&mut r, grid)?;
    r.key(KeyCode::Escape, keys)?;
    r.advance_frames(22)?;
    assert!(!r.window.tree().contains(grid));
    assert!(r.window.tree().contains(source));
    r.key(
        KeyCode::KeyK,
        KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    )?;
    let command = KeyModifiers {
        meta: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Default::default()
    };
    r.key(KeyCode::KeyK, command)?;
    assert!(!r.window.host().state.palette_open.get()?);
    r.advance_frames(20)?;
    r.key(KeyCode::KeyK, command)?;
    r.text_input("theme")?;
    r.key(KeyCode::Enter, keys)?;
    assert!(!r.window.host().state.palette_open.get()?);
    Ok(())
}

#[test]
fn switching_views_cancels_a_drag_before_removing_its_target() -> Result<()> {
    use oxiview::desktop::PointerButton;
    let mut r = large_stage()?;
    let keys = KeyModifiers::default();
    for (label, destination) in [
        ("Telemetry time range scrubber", KeyCode::Digit2),
        ("Gallery time range", KeyCode::KeyC),
        ("Split curtain divider", KeyCode::Digit4),
    ] {
        let id = r.region(label)?;
        let [x, y, right, bottom] = r.window.tree().bounds(id)?.edges();
        let position = Point::new((x + right) * 0.5, (y + bottom) * 0.5);
        r.move_to(position)?;
        r.send(WindowEvent::PointerButton {
            position,
            button: PointerButton::Primary,
            pressed: true,
            timestamp: r.time + STEP,
        })?;
        assert_eq!(r.window.tree().capture_holder(), Some(id), "{label}");
        r.key(destination, keys)?;
        r.advance_frames(3)?;
        assert!(!r.window.tree().contains(id));
        assert_eq!(r.window.tree().capture_holder(), None);
        r.send(WindowEvent::PointerButton {
            position,
            button: PointerButton::Primary,
            pressed: false,
            timestamp: r.time + STEP,
        })?;
    }
    Ok(())
}
