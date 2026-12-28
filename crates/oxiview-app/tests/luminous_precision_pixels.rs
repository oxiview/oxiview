//! CPU pixel verification for gradient borders, alpha masks, and zero-copy subtree references.

use oxiview_base::{Affine, Color, CornerRadii, PixelSize, Point, Size};
use oxiview_core::{UiTree, node};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_style::{
    BackgroundGradient, Edges, GradientStop, Length, LinearGradient, Overflow, Style,
};

fn stop(position: f64, color: Color) -> GradientStop {
    GradientStop { position, color }
}

fn pixel_at(image: &oxiview_base::RgbaImage, width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    let slice = &image.pixels()[at..at + 4];
    [slice[0], slice[1], slice[2], slice[3]]
}

#[test]
fn border_gradient_renders_radial_stroke_on_rounded_box() {
    let mut tree = UiTree::new().unwrap();
    let mut style = Style::default();
    style.layout.width = Length::Points(64.0);
    style.layout.height = Length::Points(64.0);
    style.layout.border_width = Edges::all(6.0);
    style.border_radii = CornerRadii::uniform(12.0);
    style.background = Color::from_rgba8(0, 0, 0, 0);
    style.border_color = Color::from_rgba8(0, 0, 0, 0);
    style.border_gradient = Some(BackgroundGradient::Radial {
        start_center: Point::new(10.0, 3.0),
        start_radius: 0.0,
        end_center: Point::new(10.0, 3.0),
        end_radius: 70.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(20, 40, 220, 255)),
        ],
    });
    tree.append(tree.root(), style).unwrap();

    let painted = tree.paint(Size::new(64.0, 64.0), 1.0).unwrap();
    let image = CpuRenderer
        .render(
            &painted.scene,
            painted.root,
            PixelSize {
                width: 64,
                height: 64,
            },
        )
        .unwrap();

    // Near the radial focus on the top border: bright white.
    let near_focus = pixel_at(&image, 64, 12, 3);
    assert!(
        near_focus[0] > 230 && near_focus[1] > 230 && near_focus[2] > 230 && near_focus[3] == 255,
        "expected bright radial start near (12, 3), got {near_focus:?}"
    );

    // Far from the radial focus on the bottom border: blue-shifted end stop.
    let far_edge = pixel_at(&image, 64, 50, 61);
    assert!(
        far_edge[2] > far_edge[0] + 100 && far_edge[3] == 255,
        "expected blue-shifted radial end near (50, 61), got {far_edge:?}"
    );

    // Interior remains transparent.
    assert_eq!(pixel_at(&image, 64, 32, 32), [0, 0, 0, 0]);
}

#[test]
fn alpha_mask_fades_node_subtree_pixels_smoothly() {
    let mut tree = UiTree::new().unwrap();
    let mut style = Style::default();
    style.layout.width = Length::Points(64.0);
    style.layout.height = Length::Points(32.0);
    style.background = Color::from_rgba8(255, 64, 32, 255);

    let mask = LinearGradient {
        angle_deg: 90.0,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(255, 255, 255, 0)),
        ],
    };
    tree.mount(tree.root(), node().style(style).alpha_mask(mask))
        .unwrap();

    let painted = tree.paint(Size::new(64.0, 32.0), 1.0).unwrap();
    let image = CpuRenderer
        .render(
            &painted.scene,
            painted.root,
            PixelSize {
                width: 64,
                height: 32,
            },
        )
        .unwrap();

    let left = pixel_at(&image, 64, 1, 16);
    let mid = pixel_at(&image, 64, 32, 16);
    let right = pixel_at(&image, 64, 62, 16);
    assert!(left[3] > 240, "expected opaque left edge, got {left:?}");
    assert!(
        (90..=165).contains(&mid[3]),
        "expected ~50% masked center alpha, got {mid:?}"
    );
    assert!(right[3] < 20, "expected faded right edge, got {right:?}");
}

#[test]
fn subtree_reference_renders_magnified_target_inside_clipped_loupe() {
    let mut tree = UiTree::new().unwrap();
    let mut stage_style = Style::default();
    stage_style.layout.width = Length::Points(20.0);
    stage_style.layout.height = Length::Points(20.0);
    stage_style.background = Color::from_rgba8(0, 220, 80, 255);

    let mut loupe_style = Style::default();
    loupe_style.layout.width = Length::Points(40.0);
    loupe_style.layout.height = Length::Points(40.0);
    loupe_style.overflow = Overflow::Clip;
    loupe_style.background = Color::from_rgba8(0, 0, 0, 0);

    let stage = tree.append(tree.root(), stage_style).unwrap();
    let loupe = tree.append(tree.root(), loupe_style).unwrap();
    // Default root is a flex row: stage occupies x=0..20, y=0..20 and loupe x=20..60, y=0..40.
    // Mirror stage scaled 2x directly into loupe's clipped bounds (x=20..60, y=0..40).
    tree.set_subtree_reference(
        loupe,
        Some((stage, Affine::new([2.0, 0.0, 0.0, 2.0, 20.0, 0.0]))),
    )
    .unwrap();

    let painted = tree.paint(Size::new(64.0, 64.0), 1.0).unwrap();
    let image = CpuRenderer
        .render(
            &painted.scene,
            painted.root,
            PixelSize {
                width: 64,
                height: 64,
            },
        )
        .unwrap();

    // Original stage pixel at (10, 10) is green; below stage at (10, 30) is transparent.
    assert_eq!(pixel_at(&image, 64, 10, 10), [0, 220, 80, 255]);
    assert_eq!(pixel_at(&image, 64, 10, 30), [0, 0, 0, 0]);

    // Inside the loupe at (40, 20) (mapped from stage (10, 10) under 2x + x=20): green!
    assert_eq!(pixel_at(&image, 64, 40, 20), [0, 220, 80, 255]);
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn sized_box(width: f64, height: f64) -> Style {
    let mut style = Style::default();
    style.layout.width = Length::Points(width);
    style.layout.height = Length::Points(height);
    style
}

fn render_both(
    tree: &mut UiTree,
    gpu: &oxiview_render_wgpu::RenderContext,
) -> TestResult<[oxiview_base::RgbaImage; 2]> {
    let frame = tree.paint(Size::new(64.0, 64.0), 1.0)?;
    let size = PixelSize {
        width: 64,
        height: 64,
    };
    Ok([
        CpuRenderer.render(&frame.scene, frame.root, size)?,
        gpu.render(&frame.scene, frame.root, size)?,
    ])
}

#[test]
fn parent_mask_fades_child_pixels_after_repaint_and_clears_without_clipping() -> TestResult {
    let mut tree = UiTree::new()?;
    let gpu = oxiview_render_wgpu::RenderContext::new()?;
    let fade = |angle_deg| LinearGradient {
        angle_deg,
        stops: vec![
            stop(0.0, Color::from_rgba8(255, 255, 255, 255)),
            stop(1.0, Color::from_rgba8(255, 255, 255, 0)),
        ],
    };
    let parent = tree.append(tree.root(), sized_box(64.0, 32.0))?;
    let mut child = sized_box(64.0, 32.0);
    child.background = Color::from_rgba8(255, 64, 32, 255);
    let child_id = tree.append(parent, child.clone())?;
    tree.set_alpha_mask(parent, Some(fade(90.0)))?;
    for frame in render_both(&mut tree, &gpu)? {
        assert!((120..=135).contains(&pixel_at(&frame, 64, 32, 16)[3]));
        assert!(pixel_at(&frame, 64, 61, 16)[3] < 20);
    }
    let builds = tree.diagnostics().scene_builds;
    tree.set_alpha_mask(parent, Some(fade(270.0)))?;
    child.background = Color::from_rgba8(0, 255, 0, 255);
    tree.set_style(child_id, child)?;
    for frame in render_both(&mut tree, &gpu)? {
        assert!(pixel_at(&frame, 64, 2, 16)[3] < 20);
        let pixel = pixel_at(&frame, 64, 61, 16);
        assert!(pixel[3] > 240 && pixel[1] > 250);
    }
    assert_eq!(tree.diagnostics().scene_builds, builds);
    tree.set_alpha_mask(parent, None)?;
    for frame in render_both(&mut tree, &gpu)? {
        assert_eq!(pixel_at(&frame, 64, 2, 16), [0, 255, 0, 255]);
    }
    Ok(())
}

#[test]
fn subtree_loupe_tracks_nested_repaints_and_releases_a_removed_target() -> TestResult {
    let mut tree = UiTree::new()?;
    let gpu = oxiview_render_wgpu::RenderContext::new()?;
    let stage = tree.append(tree.root(), sized_box(20.0, 20.0))?;
    let card = tree.append(stage, sized_box(20.0, 20.0))?;
    let mut ink = sized_box(20.0, 20.0);
    ink.background = Color::from_rgba8(0, 220, 80, 255);
    let leaf = tree.append(card, ink.clone())?;
    let mut lens = sized_box(40.0, 40.0);
    lens.overflow = Overflow::Clip;
    let loupe = tree.append(tree.root(), lens)?;
    tree.set_subtree_reference(
        loupe,
        Some((stage, Affine::new([2.0, 0.0, 0.0, 2.0, 20.0, 0.0]))),
    )?;
    for frame in render_both(&mut tree, &gpu)? {
        assert_eq!(pixel_at(&frame, 64, 40, 20), [0, 220, 80, 255]);
    }
    let builds = tree.diagnostics().scene_builds;
    ink.background = Color::from_rgba8(255, 0, 0, 255);
    tree.set_style(leaf, ink)?;
    tree.set_subtree_reference(
        loupe,
        Some((stage, Affine::new([2.0, 0.0, 0.0, 2.0, 32.0, 0.0]))),
    )?;
    for frame in render_both(&mut tree, &gpu)? {
        assert_eq!(pixel_at(&frame, 64, 25, 20), [0; 4]);
        assert_eq!(pixel_at(&frame, 64, 40, 20), [255, 0, 0, 255]);
        assert_eq!(pixel_at(&frame, 64, 62, 20), [0; 4]);
    }
    assert_eq!(tree.diagnostics().scene_builds, builds);
    tree.remove(stage)?;
    assert_eq!(tree.subtree_reference(loupe)?, None);
    for frame in render_both(&mut tree, &gpu)? {
        assert_eq!(pixel_at(&frame, 64, 35, 20), [0; 4]);
    }
    Ok(())
}
