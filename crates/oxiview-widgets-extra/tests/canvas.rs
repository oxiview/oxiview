//! Camera math, retained hit testing and dispatched input behavior.
#![cfg(feature = "canvas")]

use oxiview_base::{Point, Rect, Size};
use oxiview_core::{UiTree, node};
use oxiview_platform::{PointerButton, WindowEvent};
use oxiview_reactive::signal;
use oxiview_style::{AppearanceMode, linear::LinearPalette};
use oxiview_widgets_extra::{canvas::*, palette::SeriesPalette, theme};
use std::{cell::Cell, rc::Rc, time::Duration};

type Test = Result<(), Box<dyn std::error::Error>>;
const SIZE: Size = Size::new(480., 320.);
fn button(x: f64, y: f64, pressed: bool) -> WindowEvent {
    WindowEvent::PointerButton {
        position: Point::new(x, y),
        pressed,
        button: PointerButton::Primary,
        timestamp: Duration::ZERO,
    }
}
fn moved(x: f64, y: f64) -> WindowEvent {
    WindowEvent::PointerMoved {
        position: Point::new(x, y),
        timestamp: Duration::ZERO,
    }
}
#[test]
fn camera_roundtrip_anchor_and_fit() {
    let v = Viewport2D::new(Point::new(24., -8.), 2.);
    let p = Point::new(101., -18.);
    assert_eq!(v.to_affine().transform_point(p), v.world_to_view(p));
    assert_eq!(v.view_to_world(v.world_to_view(p)), p);
    let zoom = v.zoom_around(p, 8., 0.2..=4.);
    assert_eq!(zoom.zoom(), 4.);
    assert_eq!(zoom.view_to_world(p), v.view_to_world(p));
    let bounds = Rect::new(10., 20., 110., 70.);
    let fit = Viewport2D::fit_bounds(bounds, Size::new(220., 120.), 10., 0.2..=4.);
    assert_eq!(
        fit.world_rect_to_view(bounds),
        Rect::new(10., 10., 210., 110.)
    );
    assert_eq!(
        fit.view_rect_to_world(fit.world_rect_to_view(bounds)),
        bounds
    );
    assert_eq!(
        Viewport2D::new(Point::new(f64::NAN, 2.), f64::INFINITY),
        Viewport2D::default()
    );
}
#[test]
fn grid_and_palette_are_bounded() {
    for step in [f64::MIN_POSITIVE, f64::MAX, 24., f64::NAN] {
        let grid = paint_grid(
            CanvasGridStyle::Dots,
            Viewport2D::default(),
            SIZE,
            step,
            LinearPalette::dark(),
        );
        assert!(!grid.is_empty() && grid.len() < 700);
    }
    for mode in [AppearanceMode::Light, AppearanceMode::Dark] {
        let p = SeriesPalette::for_mode(mode);
        for i in 0..8 {
            assert_eq!(p.color(i), p.color(i + 8));
            for j in 0..i {
                assert_ne!(p.color(i), p.color(j));
            }
        }
        assert_eq!(p.fill_tint(2, f32::NAN).to_srgb()[3], 0.);
    }
}
#[test]
fn retained_canvas_routes_pointer_and_wheel() -> Test {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let c = signal(Viewport2D::default())?;
    let appearance = signal(AppearanceMode::Light)?;
    let painted = Rc::new(Cell::new(None));
    let p = painted.clone();
    oxiview_widgets::theme::install_theme(&mut t)?;
    let root = t.mount(
        t.root(),
        InteractiveCanvas::new(c)
            .appearance(appearance)
            .paint_world(move |_, size, palette| {
                p.set(Some((size, palette)));
                vec![]
            })
            .view(),
    )?;
    t.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(painted.get(), Some((SIZE, LinearPalette::light())));
    appearance.set(AppearanceMode::Dark)?;
    t.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(painted.get(), Some((SIZE, LinearPalette::dark())));
    assert!(!theme::install_theme(&mut t)?);
    assert_eq!(t.style(root)?.background, LinearPalette::light().canvas);
    t.dispatch(&button(100., 80., true), SIZE, |_, _, _| {})?;
    assert_eq!(t.capture_holder(), Some(root));
    t.dispatch(&moved(130., 95.), SIZE, |_, _, _| {})?;
    assert_eq!(c.get()?.pan(), Point::new(30., 15.));
    t.dispatch(&button(130., 95., false), SIZE, |_, _, _| {})?;
    assert_eq!(t.capture_holder(), None);
    let anchor = Point::new(130., 95.);
    let before = c.get()?.view_to_world(anchor);
    t.dispatch(
        &WindowEvent::Wheel {
            position: anchor,
            delta_x: 0.,
            delta_y: -10.,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    assert!(c.get()?.zoom() > 1.);
    let after = c.get()?.view_to_world(anchor);
    assert!((after.x() - before.x()).abs() < 1e-8 && (after.y() - before.y()).abs() < 1e-8);
    Ok(())
}
#[test]
fn marquee_and_minimap_update_world_coordinates() -> Test {
    let mut t = UiTree::new()?;
    t.layout(SIZE)?;
    let c = signal(Viewport2D::default())?;
    let selection = signal(None)?;
    let done = Rc::new(Cell::new(None));
    let output = done.clone();
    let bounds = Rect::new(0., 0., 1000., 1000.);
    let child = CanvasWorldItem::new(Point::new(200., 100.), Size::new(60., 40.), node());
    t.mount(
        t.root(),
        InteractiveCanvas::new(c)
            .world_items(vec![child])
            .world_bounds(bounds)
            .minimap(CanvasMinimapOptions::default())
            .marquee_selection(selection, move |r| output.set(Some(r)))
            .view(),
    )?;
    t.dispatch(&button(20., 20., true), SIZE, |_, _, _| {})?;
    t.dispatch(&moved(80., 70.), SIZE, |_, _, _| {})?;
    assert_eq!(selection.get()?, Some(Rect::new(20., 20., 80., 70.)));
    t.dispatch(&button(80., 70., false), SIZE, |_, _, _| {})?;
    assert_eq!(selection.get()?, None);
    assert_eq!(done.get(), Some(Rect::new(20., 20., 80., 70.)));
    t.dispatch(&button(400., 264., true), SIZE, |_, _, _| {})?;
    t.dispatch(&button(400., 264., false), SIZE, |_, _, _| {})?;
    let center = c.get()?.view_to_world(Point::new(240., 160.));
    assert!(
        (center.x() - 500.).abs() < 0.01 && (center.y() - 500.).abs() < 0.01,
        "{center:?}"
    );
    Ok(())
}

#[test]
fn world_pins_keep_retained_identity_and_scaled_hit_geometry() -> Test {
    use oxiview_style::{Length, Style};
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let camera = signal(Viewport2D::new(Point::default(), 2.))?;
    let mut items = vec![];
    let mut ids = vec![];
    for (x, mode) in [
        (10., CanvasPinMode::ScaleWithZoom),
        (90., CanvasPinMode::ScreenScale),
    ] {
        let mounted = Rc::new(Cell::new(None));
        ids.push(mounted.clone());
        let mut style = Style::default();
        style.layout.width = Length::Percent(1.);
        style.layout.height = Length::Percent(1.);
        let child = node()
            .style(style)
            .on_mount(move |id| mounted.set(Some(id)));
        items.push(
            CanvasWorldItem::new(Point::new(x, 10.), Size::new(40., 20.), child).pin_mode(mode),
        );
    }
    let canvas = tree.mount(
        tree.root(),
        InteractiveCanvas::new(camera)
            .world_items(items)
            .show_hud(true)
            .view(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(tree.hit_test(Point::new(95., 54.))?, ids[0].get());
    assert_eq!(tree.hit_test(Point::new(218., 38.))?, ids[1].get());
    assert_eq!(tree.hit_test(Point::new(230., 38.))?, Some(canvas));
    let p = Point::new(218., 38.);
    tree.dispatch(&moved(p.x(), p.y()), SIZE, |_, _, _| {})?;
    let w = camera.get()?.view_to_world(p);
    tree.dispatch(
        &WindowEvent::Wheel {
            position: p,
            delta_x: 0.,
            delta_y: -12.,
            timestamp: Duration::ZERO,
        },
        SIZE,
        |_, _, _| {},
    )?;
    assert!(camera.get()?.zoom() > 2.);
    let new = camera.get()?.view_to_world(p);
    assert!((w.x() - new.x()).abs() < 1e-8 && (w.y() - new.y()).abs() < 1e-8);
    camera.set(Viewport2D::default())?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(tree.hit_test(Point::new(48., 28.))?, ids[0].get());
    Ok(())
}

#[test]
fn default_canvas_tracks_window_palette_in_retained_and_painted_content() -> Test {
    use oxiview_scene::{Brush, NodeKind, Primitive};
    let mut tree = UiTree::new()?;
    tree.layout(SIZE)?;
    let canvas = tree.mount(
        tree.root(),
        InteractiveCanvas::new(signal(Viewport2D::default())?).view(),
    )?;
    for (mode, palette) in [
        (AppearanceMode::Light, LinearPalette::light()),
        (AppearanceMode::Dark, LinearPalette::dark()),
    ] {
        tree.set_appearance_mode(mode)?;
        tree.flush_updates(SIZE, |_, _, _| {})?;
        assert_eq!(tree.style(canvas)?.background, palette.canvas);
        let painted = tree.paint(SIZE, 1.)?;
        let mut pending = vec![painted.root];
        let mut dots = 0;
        while let Some(id) = pending.pop() {
            if let NodeKind::Draw(Primitive::Fill(rect, _, Brush::Solid(ink))) =
                painted.scene.content(id)?
                && rect.size() == Size::new(1.5, 1.5)
            {
                assert_eq!(*ink, palette.border_subtle);
                dots += 1;
            }
            pending.extend(painted.scene.children(Some(id))?);
        }
        assert!(dots > 0);
    }
    Ok(())
}

#[test]
fn extension_mount_preserves_existing_custom_fallback_role() -> Test {
    let mut tree = UiTree::new()?;
    tree.set_theme_fallback(oxiview_style::Theme::from_toml(
        "version = 1\n[rules.brand]\nbackground = \"#123456\"",
    )?)?;
    let brand = tree.mount(tree.root(), node().theme_type("brand"))?;
    let expected = oxiview_base::Color::from_rgba8(0x12, 0x34, 0x56, 255);
    assert_eq!(tree.style(brand)?.background, expected);
    tree.mount(
        tree.root(),
        InteractiveCanvas::new(signal(Viewport2D::default())?).view(),
    )?;
    tree.flush_updates(SIZE, |_, _, _| {})?;
    assert_eq!(tree.style(brand)?.background, expected);
    Ok(())
}
