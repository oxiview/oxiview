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
