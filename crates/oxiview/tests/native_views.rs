//! Native airspace through the public facade, without a native window or player.

use oxiview::style::{Length, Position, Style};
use oxiview::{
    NativeViewHandle, OverlayLayer, OverlayOptions, OverlayPlacement, Point, Rect, ScrollArea,
    Size, UiError, UiTree, node,
};

const WINDOW: Size = Size::new(400., 240.);

fn box_at(x: f64, y: f64, width: f64, height: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(width);
    style.layout.height = Length::Points(height);
    style
}

#[test]
fn scroll_area_preserves_full_player_size_and_reports_only_visible_overlaps()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::new()?;
    let handle = NativeViewHandle::placeholder();
    let area = ScrollArea::default();
    let native = node().style(box_at(0., 0., 320., 180.)).native_view(handle);
    let content = node().style(box_at(0., 0., 320., 900.)).child(native);
    let host = tree.mount(
        tree.root(),
        area.vertical("Video", content)?
            .style(box_at(10., 20., 375., 160.)),
    )?;
    let viewport = area.viewport_node().ok_or("missing viewport")?;
    let overlay_at = |x, y| {
        OverlayOptions::new(
            OverlayLayer::Overlay,
            OverlayPlacement::at_point(Point::new(x, y)),
        )
    };
    let overlay = tree.mount(
        tree.root(),
        node()
            .style(box_at(0., 0., 20., 20.))
            .overlay(overlay_at(30., 40.)),
    )?;
    let sample = |tree: &mut UiTree| -> Result<_, Box<dyn std::error::Error>> {
        Ok(tree
            .paint(WINDOW, 2.)?
            .native_views
            .placements
            .into_iter()
            .next()
            .ok_or("missing placement")?)
    };
    let initial = sample(&mut tree)?;
    assert!(initial.visible);
    assert_eq!(initial.frame, Rect::new(10., 20., 330., 200.));
    assert_eq!(initial.clip, Rect::new(10., 20., 330., 180.));
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 1);
    tree.set_overlay(overlay, Some(overlay_at(360., 205.)))?;
    sample(&mut tree)?;
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 0);
    tree.set_overlay(overlay, Some(overlay_at(30., 40.)))?;
    assert!(tree.set_scroll_offset(viewport, Point::new(0., 90.))?);
    let scrolled = sample(&mut tree)?;
    assert_eq!(scrolled.frame, Rect::new(10., -70., 330., 110.));
    assert_eq!(scrolled.clip, Rect::new(10., 20., 330., 110.));
    assert!(scrolled.visible);
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 1);
    tree.set_visible(host, false)?;
    assert!(!sample(&mut tree)?.visible);
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 0);
    tree.set_visible(host, true)?;
    let mut style = box_at(10., 20., 375., 160.);
    style.opacity = 0.;
    tree.set_style(host, style)?;
    assert!(!sample(&mut tree)?.visible);
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 0);
    tree.set_style(host, box_at(10., 20., 375., 160.))?;
    sample(&mut tree)?;
    assert!(tree.set_scroll_offset(viewport, Point::new(0., 300.))?);
    let outside = sample(&mut tree)?;
    assert!(!outside.visible);
    assert_eq!(outside.clip.size().height(), 0.);
    assert_eq!(tree.diagnostics().native_view_overlay_overlaps, 0);
    Ok(())
}

#[test]
fn duplicate_mount_rolls_back_and_detachment_releases_ownership()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview::input::FocusPolicy;
    let mut first = UiTree::new()?;
    let mut second = UiTree::new()?;
    let view = NativeViewHandle::placeholder();
    let node_a = first.mount(first.root(), node().native_view(view.clone()))?;
    for tree in [&mut first, &mut second] {
        assert!(
            matches!(tree.mount(tree.root(), node().native_view(view.clone())),Err(UiError::NativeViewUnavailable(id)) if id == view.id())
        );
    }
    let frame = first.paint(WINDOW, 1.)?;
    first.remove(node_a)?;
    assert!(view.try_acquire().is_none());
    drop(frame);
    let explicit = second.mount(
        second.root(),
        node()
            .focusable(FocusPolicy::None)
            .native_view(view.clone()),
    )?;
    assert!(matches!(
        second.focus(explicit),
        Err(UiError::FocusUnavailable)
    ));
    second.remove(explicit)?;
    view.invalidate();
    assert!(
        matches!(second.mount(second.root(), node().native_view(view.clone())), Err(UiError::NativeViewUnavailable(id)) if id == view.id())
    );
    Ok(())
}

#[test]
fn show_remounts_the_player_and_siblings_follow_paint_order()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview::{Scope, show, signal};
    let scope = Scope::new()?;
    let visible = scope.run(|| signal(true))?;
    let mut tree = UiTree::new()?;
    let front = NativeViewHandle::placeholder();
    let back = NativeViewHandle::placeholder();
    let front_id = front.id();
    let mut style = box_at(0., 0., 200., 100.);
    style.z_index = Some(5);
    tree.mount(
        tree.root(),
        show(visible, move || {
            Ok(node().native_view(front.clone()).style(style.clone()))
        }),
    )?;
    tree.mount(
        tree.root(),
        node()
            .native_view(back.clone())
            .style(box_at(0., 0., 200., 100.)),
    )?;
    let order = |tree: &mut UiTree| -> Result<Vec<_>, UiError> {
        Ok(tree
            .paint(WINDOW, 1.)?
            .native_views
            .placements
            .into_iter()
            .map(|p| p.lease.handle().id())
            .collect())
    };
    assert_eq!(order(&mut tree)?, [back.id(), front_id]);
    visible.set(false)?;
    tree.flush_updates(WINDOW, |_, _, _| {})?;
    assert_eq!(order(&mut tree)?, [back.id()]);
    visible.set(true)?;
    tree.flush_updates(WINDOW, |_, _, _| {})?;
    assert_eq!(order(&mut tree)?, [back.id(), front_id]);
    Ok(())
}
