//! Hermetic headless `UiTree` tests for Stage 8 [`ClearGlassStudio`] dual-rail Frosted Matte
//! Acrylic vs. Clear Liquid Glass workbench showcase.

use oxiview_base::{PixelSize, Point, Size};
use oxiview_core::{ReducedMotionPolicy, UiTree};
use oxiview_luminous::{
    ClearGlassStudio, LuminousPalette, ScenicBackdropPreset, render_scenic_backdrop,
};
use oxiview_platform::WindowEvent;
use std::time::Duration;

const VIEWPORT: Size = Size::new(1280.0, 760.0);

fn step_clock(tree: &mut UiTree, start_ms: u64, end_ms: u64, step_ms: u64) {
    let mut t = start_ms;
    while t <= end_ms {
        let res = tree.advance_style_transitions(Duration::from_millis(t));
        assert!(res.is_ok(), "advance style transitions failed: {res:?}");
        t += step_ms;
    }
}

#[test]
fn clear_glass_toggle_interpolates_sigma_tint_rim_and_settles_to_zero_fps() {
    let mut tree = UiTree::new().expect("ui tree");
    let studio = ClearGlassStudio::new(LuminousPalette::default()).expect("clear glass studio");
    let handle = studio.handle();

    let root = tree.root();
    tree.mount(root, studio.view()).expect("mount studio");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");

    // Resting state: Clear glass OFF (Frosted Matte Acrylic: sigma ~ 30pt, denser tint ~ 0.58).
    assert!(!handle.is_clear_glass());
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    assert!((handle.sidebar_blur_sigma() - 30.0).abs() < 0.1);
    assert!((handle.sidebar_tint_alpha() - 0.58).abs() < 0.02);
    assert!((handle.sidebar_rim_alpha() - 0.10).abs() < 0.02);

    // Toggle Clear glass ON -> spring transitions to sigma ~ 16pt, crystal tint ~ 0.08, rim ~ 0.26.
    handle
        .set_clear_glass(&mut tree, true, Duration::from_millis(16))
        .expect("enable clear glass");
    assert!(handle.is_clear_glass());
    step_clock(&mut tree, 32, 96, 16);
    assert!(!handle.is_settled());
    assert!(tree.frame_demand().style_animation);
    let mid_sigma = handle.sidebar_blur_sigma();
    assert!(
        mid_sigma > 16.0 && mid_sigma < 29.5,
        "mid_sigma = {mid_sigma}"
    );

    // Settle completely to 0.0 FPS.
    step_clock(&mut tree, 112, 1600, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    assert!(
        (handle.sidebar_blur_sigma() - 16.0).abs() < 0.25,
        "settled sigma = {}",
        handle.sidebar_blur_sigma()
    );
    assert!(
        (handle.sidebar_tint_alpha() - 0.08).abs() < 0.02,
        "settled tint = {}",
        handle.sidebar_tint_alpha()
    );
    assert!(
        (handle.sidebar_rim_alpha() - 0.26).abs() < 0.02,
        "settled rim = {}",
        handle.sidebar_rim_alpha()
    );

    let sidebar_id = handle.sidebar_node().expect("sidebar mounted");
    let style = tree.style(sidebar_id).expect("sidebar style");
    assert!((style.backdrop_blur - 16.0).abs() < 0.25);
    assert!(style.background_gradient.is_some());
}

#[test]
fn focus_mode_hover_pill_preset_sync_and_reduced_motion_settle() {
    let mut tree = UiTree::new().expect("ui tree");
    let studio = ClearGlassStudio::new(LuminousPalette::default()).expect("clear glass studio");
    let handle = studio.handle();

    let root = tree.root();
    tree.mount(root, studio.view()).expect("mount studio");
    tree.layout(VIEWPORT).expect("layout");
    tree.advance_style_transitions(Duration::from_millis(0))
        .expect("init tick");

    // Toggle Focus mode ON and verify settlement.
    handle
        .set_focus_mode(&mut tree, true, Duration::from_millis(16))
        .expect("enable focus mode");
    assert!(handle.is_focus_mode());
    step_clock(&mut tree, 32, 1500, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);

    // Hover Overview (index 0) -> translucent liquid-glass hover pill with top catchlight.
    let overview_id = handle.nav_node(0).expect("overview nav node");
    let [x0, y0, x1, y1] = tree.bounds(overview_id).expect("overview bounds").edges();
    let _ = tree
        .dispatch(
            &WindowEvent::PointerMoved {
                position: Point::new((x0 + x1) * 0.5, (y0 + y1) * 0.5),
                timestamp: Duration::from_millis(1520),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("hover overview");
    assert_eq!(handle.hovered_nav(), Some(0));
    let hovered_style = tree.style(overview_id).expect("overview hovered style");
    assert!(hovered_style.background.to_srgb()[3] > 0.12);
    assert!(!hovered_style.box_shadow.is_empty());

    // Switch shot preset and verify wallpaper preset syncs & renders distinct pixels.
    handle
        .set_preset(&mut tree, ScenicBackdropPreset::SunsetDolomites)
        .expect("sunset dolomites");
    assert_eq!(handle.preset(), ScenicBackdropPreset::SunsetDolomites);
    let alpine_img = render_scenic_backdrop(
        ScenicBackdropPreset::AlpinePineRidge,
        PixelSize {
            width: 48,
            height: 32,
        },
        0.0,
        0.0,
    );
    let sunset_img = render_scenic_backdrop(
        ScenicBackdropPreset::SunsetDolomites,
        PixelSize {
            width: 48,
            height: 32,
        },
        0.0,
        0.0,
    );
    assert_ne!(alpine_img.pixels(), sunset_img.pixels());

    // Under Reduce Motion, toggling Clear glass settles immediately on the same turn.
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .expect("enable reduced motion");
    handle
        .set_clear_glass(&mut tree, true, Duration::from_millis(1600))
        .expect("clear glass reduced");
    tree.advance_style_transitions(Duration::from_millis(1600))
        .expect("tick reduced");
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    assert!((handle.sidebar_blur_sigma() - 16.0).abs() < 0.05);
}

#[test]
fn studio_preserves_panorama_across_tint_pan_and_scale_changes() {
    use oxiview_scene::{NodeKind, Primitive};
    let mut tree = UiTree::new().unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default()).unwrap();
    let handle = studio.handle();
    tree.mount(tree.root(), studio.view()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    let textures = |tree: &mut UiTree, scale| {
        let painted = tree.paint(VIEWPORT, scale).unwrap();
        let mut frames = Vec::new();
        let mut stack = vec![(painted.root, oxiview_base::Affine::IDENTITY)];
        while let Some((id, mut world)) = stack.pop() {
            match painted.scene.content(id).unwrap() {
                NodeKind::Transform(matrix)
                | NodeKind::Composite {
                    transform: matrix, ..
                } => world = matrix.then(world),
                NodeKind::Draw(Primitive::Image(rect, image))
                    if rect.size().height() >= 65. && image.width() >= 180 =>
                {
                    let size = rect.size();
                    assert!((size.width() * 2. - f64::from(image.width())).abs() < 1.);
                    assert!((size.height() * 2. - f64::from(image.height())).abs() < 1.);
                    let origin = world.transform_point(rect.origin());
                    frames.push((
                        Point::new(origin.x() / scale, origin.y() / scale),
                        image.clone(),
                    ));
                }
                _ => {}
            }
            stack.extend(
                painted
                    .scene
                    .children(Some(id))
                    .unwrap()
                    .iter()
                    .map(|child| (*child, world)),
            );
        }
        frames.sort_by_key(|(_, img)| img.width());
        frames
    };
    let frosted = textures(&mut tree, 1.0);
    assert_eq!(frosted.len(), 6);
    handle
        .set_clear_glass(&mut tree, true, Duration::from_secs(1))
        .unwrap();
    step_clock(&mut tree, 1000, 2000, 50);
    let clear = textures(&mut tree, 2.0);
    let layers = |tree: &mut UiTree| {
        let frame = tree.paint(VIEWPORT, 2.).unwrap();
        frame
            .scene
            .encode(frame.root)
            .unwrap()
            .repaint_boundaries()
            .iter()
            .map(|b| (b.id, b.subtree_revision))
            .collect::<Vec<_>>()
    };
    let stable = layers(&mut tree);
    assert_eq!(stable.len(), 2);
    handle.set_backdrop_pan(&mut tree, 1., -1.).unwrap();
    let pan = textures(&mut tree, 2.);
    assert_eq!(layers(&mut tree), stable);
    for (index, (origin, image)) in frosted.iter().enumerate() {
        assert_eq!(*origin, clear[index].0);
        assert_eq!(image.pixels().as_ptr(), clear[index].1.pixels().as_ptr());
        assert_eq!(image.pixels().as_ptr(), pan[index].1.pixels().as_ptr());
        assert_eq!(*origin != pan[index].0, index == 5);
    }
    handle
        .set_preset(&mut tree, ScenicBackdropPreset::SunsetDolomites)
        .unwrap();
    let updated = layers(&mut tree);
    for (previous, next) in stable.iter().zip(&updated) {
        assert_eq!(previous.0, next.0);
        assert_ne!(previous.1, next.1);
    }
}

#[test]
fn studio_navigation_and_switches_respond_to_input_after_idle() {
    use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
    let mut tree = UiTree::new().unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default()).unwrap();
    let handle = studio.handle();
    tree.mount(tree.root(), studio.view()).unwrap();
    tree.layout(VIEWPORT).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    let mut stack = vec![tree.root()];
    let mut targets = Vec::new();
    let mut toggle = None;
    while let Some(id) = stack.pop() {
        if let Some(sem) = tree.semantics(id).unwrap() {
            if sem.label == "Inbox" {
                targets.push(id);
            }
            if sem.label == "Clear glass" {
                toggle = Some(id);
            }
        }
        stack.extend_from_slice(tree.children(id).unwrap());
    }
    let row = handle.nav_node(2).unwrap();
    let rail = targets.into_iter().find(|id| *id != row).unwrap();
    tree.focus(rail).unwrap();
    tree.dispatch(
        &WindowEvent::Key {
            code: KeyCode::Enter,
            logical: LogicalKey::Named(KeyCode::Enter),
            modifiers: KeyModifiers::default(),
            pressed: true,
            repeat: false,
            timestamp: Duration::from_secs(4),
        },
        VIEWPORT,
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(handle.active_nav(), 2);
    assert_eq!(tree.semantics(row).unwrap().unwrap().selected, Some(true));
    let [a, b, c, d] = tree.bounds(toggle.unwrap()).unwrap().edges();
    for pressed in [true, false] {
        let event = WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed,
            position: Point::new((a + c) * 0.5, (b + d) * 0.5),
            timestamp: Duration::from_secs(8),
        };
        tree.dispatch(&event, VIEWPORT, |_, _, _| {}).unwrap();
    }
    assert!(handle.is_clear_glass());
    step_clock(&mut tree, 8000, 8064, 16);
    assert!((16.1..29.9).contains(&handle.sidebar_blur_sigma()));
    step_clock(&mut tree, 8080, 9600, 80);
    assert!((handle.sidebar_blur_sigma() - 16.0).abs() < 0.05);
    assert!(!tree.frame_demand().style_animation);
}

#[test]
fn navigation_shade_preserves_contrast_even_over_white_wallpaper() {
    use oxiview_base::Color;
    use oxiview_luminous::contrast_ratio;
    use oxiview_style::BackgroundGradient;
    let mut tree = UiTree::new().unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default()).unwrap();
    let handle = studio.handle();
    tree.mount(tree.root(), studio.view()).unwrap();
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    let sidebar = handle.sidebar_node().unwrap();
    let shade = tree.children(sidebar).unwrap()[0];
    let color = match tree
        .style(shade)
        .unwrap()
        .background_gradient
        .as_ref()
        .unwrap()
    {
        BackgroundGradient::Linear { stops, .. } => stops[1].color,
        _ => panic!("expected a horizontal reading shade"),
    };
    // Use full white as the upper bound after wallpaper, focus tint and reflections.
    // Linear blending with white gives a stricter bound than straight sRGB blending.
    let over = |fg: Color, bg: Color| {
        let f = fg.to_linear();
        let b = bg.to_linear();
        let c = |i: usize| f[i] * f[3] + b[i] * (1.0 - f[3]);
        Color::from_linear([c(0), c(1), c(2), 1.0])
    };
    let white = Color::from_rgba8(255, 255, 255, 255);
    let bg = over(color, white);
    for hover in [None, Some(0)] {
        handle.set_hovered_nav(&mut tree, hover).unwrap();
        let row = handle.nav_node(0).unwrap();
        let label = tree.children(row).unwrap()[0];
        let text = tree.rich_text_source(label).unwrap();
        let fg = text.spans()[0].style.color.unwrap();
        let under = over(tree.style(row).unwrap().background, bg);
        let ratio = contrast_ratio(fg, under);
        assert!(ratio >= 4.5, "{hover:?} {ratio}");
    }
}

#[test]
fn sidebar_clicks_retain_layout_and_both_scenic_revisions() {
    use oxiview_platform::PointerButton;
    let mut tree = UiTree::new().unwrap();
    tree.set_state_transitions_enabled(true).unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default()).unwrap();
    let handle = studio.handle();
    tree.mount(tree.root(), studio.view()).unwrap();
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    tree.advance_style_transitions(Duration::ZERO).unwrap();
    let frame = |tree: &mut UiTree| {
        let painted = tree.paint(VIEWPORT, 2.).unwrap();
        painted
            .scene
            .encode(painted.root)
            .unwrap()
            .repaint_boundaries()
            .iter()
            .map(|layer| (layer.id, layer.subtree_revision))
            .collect::<Vec<_>>()
    };
    let stable = frame(&mut tree);
    assert_eq!(stable.len(), 2);
    let baseline = tree.diagnostics();
    for (step, index) in [0, 2, 4, 1, 3, 3].into_iter().enumerate() {
        let row = handle.nav_node(index).unwrap();
        let [a, b, c, d] = tree.bounds(row).unwrap().edges();
        let position = Point::new((a + c) * 0.5, (b + d) * 0.5);
        let timestamp = Duration::from_millis(100 + step as u64 * 100);
        tree.dispatch(
            &WindowEvent::PointerMoved {
                position,
                timestamp,
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .unwrap();
        for pressed in [true, false] {
            tree.dispatch(
                &WindowEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed,
                    position,
                    timestamp,
                },
                VIEWPORT,
                |_, _, _| {},
            )
            .unwrap();
        }
        tree.advance_style_transitions(timestamp + Duration::from_millis(16))
            .unwrap();
        assert_eq!(handle.active_nav(), index);
        assert_eq!(frame(&mut tree), stable);
        for candidate in 0..5 {
            let node = handle.nav_node(candidate).unwrap();
            assert_eq!(
                tree.semantics(node).unwrap().unwrap().selected,
                Some(candidate == index)
            );
        }
    }
    let after = tree.diagnostics();
    assert_eq!(
        (
            after.layout_passes,
            after.measured_nodes,
            after.scene_builds
        ),
        (
            baseline.layout_passes,
            baseline.measured_nodes,
            baseline.scene_builds
        ),
        "before {baseline:?}, after {after:?}"
    );
}

#[test]
fn progressive_scenery_finishes_exact_pixels_after_resize_and_reuses_them_at_rest() {
    use oxiview_scene::{NodeKind, Primitive};
    let wallpaper = |tree: &mut UiTree| {
        let paint = tree.paint(VIEWPORT, 2.).unwrap();
        let mut stack = vec![paint.root];
        while let Some(id) = stack.pop() {
            if let NodeKind::Draw(Primitive::Image(rect, image)) = paint.scene.content(id).unwrap()
                && rect.size().width() > VIEWPORT.width()
            {
                return (rect.size(), image.clone());
            }
            stack.extend(paint.scene.children(Some(id)).unwrap().iter().copied());
        }
        panic!("missing panoramic wallpaper")
    };
    let mut tree = UiTree::new().unwrap();
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default())
        .unwrap()
        .prewarm_scenery(None);
    let handle = studio.handle();
    tree.mount(tree.root(), studio.view()).unwrap();
    tree.flush_updates(Size::new(1040., 720.), |_, _, _| {})
        .unwrap();
    step_clock(&mut tree, 0, 32, 16);
    assert!(!handle.is_settled());
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    let (_, preview) = wallpaper(&mut tree);
    assert!(preview.width() <= 320);
    step_clock(&mut tree, 48, 1600, 16);
    assert!(handle.is_settled());
    assert!(!tree.frame_demand().style_animation);
    let (bounds, full) = wallpaper(&mut tree);
    let size = PixelSize {
        width: (bounds.width() * 2.).ceil() as u32,
        height: (bounds.height() * 2.).ceil() as u32,
    };
    let expected = render_scenic_backdrop(handle.preset(), size, 0., 0.);
    assert!(full.pixels() == expected.pixels());

    let mut next = UiTree::new().unwrap();
    let studio = ClearGlassStudio::new(LuminousPalette::default())
        .unwrap()
        .prewarm_scenery(Some(&handle));
    let next_handle = studio.handle();
    next.mount(next.root(), studio.view()).unwrap();
    next.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    step_clock(&mut next, 0, 16, 16);
    assert!(next_handle.is_settled());
    assert!(!next.frame_demand().style_animation);
    let (_, reused) = wallpaper(&mut next);
    assert_eq!(full.pixels().as_ptr(), reused.pixels().as_ptr());
}

#[test]
fn changing_studio_language_preserves_preferences_after_the_old_owner_is_disposed() {
    use oxiview_luminous::LuminousLanguage;
    use oxiview_reactive::Scope;

    let mut tree = UiTree::new().unwrap();
    let previous = Scope::new().unwrap();
    let english = previous
        .run(|| {
            Ok(ClearGlassStudio::new(LuminousPalette::default())
                .unwrap()
                .prewarm_scenery(None))
        })
        .unwrap();
    let old = english.handle();
    let root = tree.mount(tree.root(), english.view()).unwrap();
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    assert_eq!(
        tree.semantics(old.nav_node(3).unwrap())
            .unwrap()
            .unwrap()
            .label,
        "Files"
    );
    old.set_active_nav(&mut tree, 3).unwrap();
    old.set_hovered_nav(&mut tree, Some(1)).unwrap();
    old.set_preset(&mut tree, ScenicBackdropPreset::NorthernTwilight)
        .unwrap();
    old.set_clear_glass(&mut tree, true, Duration::ZERO)
        .unwrap();
    old.set_focus_mode(&mut tree, true, Duration::ZERO).unwrap();
    old.set_backdrop_pan(&mut tree, 0.4, -0.2).unwrap();
    tree.remove(root).unwrap();
    previous.dispose().unwrap();

    let chinese = ClearGlassStudio::new(LuminousPalette::default())
        .unwrap()
        .language(LuminousLanguage::Chinese)
        .restore_state(&old)
        .prewarm_scenery(Some(&old));
    let next = chinese.handle();
    assert!(next.nav_node(3).is_none());
    assert_eq!(next.hovered_nav(), None);
    let root = tree.mount(tree.root(), chinese.view()).unwrap();
    tree.flush_updates(VIEWPORT, |_, _, _| {}).unwrap();
    tree.advance_style_transitions(Duration::from_millis(16))
        .unwrap();
    assert_eq!(next.active_nav(), 3);
    assert_eq!(next.preset(), ScenicBackdropPreset::NorthernTwilight);
    assert!(next.is_focus_mode() && next.is_clear_glass());
    assert!((next.sidebar_blur_sigma() - 16.).abs() < 0.01);
    let row = tree.semantics(next.nav_node(3).unwrap()).unwrap().unwrap();
    assert_eq!(row.label, "文件");
    assert_eq!(row.selected, Some(true));
    let mut nodes = vec![root];
    let mut copy = Vec::new();
    while let Some(id) = nodes.pop() {
        if let Some(semantics) = tree.semantics(id).unwrap() {
            copy.push(semantics.label.clone());
        }
        if let Ok(label) = tree.text_source(id) {
            copy.push(label);
        }
        nodes.extend_from_slice(tree.children(id).unwrap());
    }
    for expected in [
        "专注模式",
        "清透玻璃",
        "文件  /  春季发布",
        "04 · 北境暮光",
        "模糊 σ · 16pt (清透)",
    ] {
        assert!(
            copy.iter().any(|label| label == expected),
            "missing {expected}"
        );
    }
}
