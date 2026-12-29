//! Window-free gallery checks use the same controls and dispatch route as pointer and key input.

use crate::app::{Host, SIZE};
use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use oxiview::{NodeId, Point, Size, UiError, UiTree};
use std::time::Duration;

fn find(tree: &UiTree, label: &str) -> Option<NodeId> {
    let mut stack = vec![tree.root()];
    while let Some(id) = stack.pop() {
        if tree
            .semantics(id)
            .ok()
            .flatten()
            .is_some_and(|s| s.label == label)
        {
            return Some(id);
        }
        stack.extend_from_slice(tree.children(id).ok()?);
    }
    None
}

fn settle(tree: &mut UiTree, size: Size) -> Result<(), UiError> {
    for _ in 0..3 {
        tree.flush_updates(size, |_, _, _| {})?;
        tree.layout(size)?;
    }
    Ok(())
}

fn key(tree: &mut UiTree, code: KeyCode, ms: u64) -> Result<(), UiError> {
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code,
                logical: LogicalKey::Named(code),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(ms + u64::from(!pressed)),
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    settle(tree, SIZE)
}

#[test]
fn matrix_search_executes_and_reopens_after_dismissal() -> crate::Result<()> {
    let mut tree = UiTree::new()?;
    let host = Host::mount(&mut tree, crate::app::Mode::Preview)?;
    settle(&mut tree, SIZE)?;
    host.state.live_stream.set(false)?;
    host.state.active_view.set(1)?;
    host.state.gallery_screen.set(2)?;
    settle(&mut tree, SIZE)?;
    assert!(find(&tree, "Optical command search").is_some());
    let row = find(&tree, "OpticalGlass_Blur_Composite").ok_or("Missing pass")?;
    let size = tree.bounds(row)?.size();
    key(&mut tree, KeyCode::ArrowDown, 20)?;
    key(&mut tree, KeyCode::Enter, 40)?;
    assert!(find(&tree, "Optical command search").is_none());
    assert!(tree.bounds(row)?.size().height() > size.height());
    let finder = find(&tree, "Quick Find").ok_or("Missing Quick Find")?;
    tree.focus(finder)?;
    key(&mut tree, KeyCode::Enter, 60)?;
    assert!(find(&tree, "Optical command search").is_some());
    key(&mut tree, KeyCode::Escape, 80)?;
    assert!(find(&tree, "Optical command search").is_none());
    Ok(())
}

#[test]
fn gallery_presets_and_node_activation_stay_inside_the_frame() -> crate::Result<()> {
    let mut tree = UiTree::new()?;
    let host = Host::mount(&mut tree, crate::app::Mode::Preview)?;
    settle(&mut tree, SIZE)?;
    host.state.live_stream.set(false)?;
    host.state.active_view.set(1)?;
    for size in [Size::new(1024., 768.), SIZE, Size::new(1920., 1080.)] {
        for screen in [0, 1, 2] {
            host.state.gallery_screen.set(screen)?;
            settle(&mut tree, size)?;
            if screen == 2 {
                continue;
            }
            let plot = find(&tree, "Gallery frame timeline").ok_or("Missing chart")?;
            let bounds = tree.bounds(plot)?;
            assert!(bounds.size().width() > 380. && bounds.edges()[2] <= size.width());
            if screen == 1 {
                for name in ["SpringSolver", "OpticalGlass", "VelloScene"] {
                    let card = find(&tree, name).ok_or("Missing shader node")?;
                    let rect = tree.bounds(card)?;
                    assert!(rect.edges()[2] <= size.width());
                }
            }
        }
    }
    host.state.gallery_screen.set(1)?;
    settle(&mut tree, SIZE)?;
    let pulse = find(&tree, "Emit Test Pulse").ok_or("Missing pulse button")?;
    let [x, y, r, b] = tree.bounds(pulse)?.edges();
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position: Point::new((x + r) * 0.5, (y + b) * 0.5),
                timestamp: Duration::from_millis(40),
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    tree.advance_style_transitions(Duration::from_millis(60))?;
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_secs(2))?;
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}
