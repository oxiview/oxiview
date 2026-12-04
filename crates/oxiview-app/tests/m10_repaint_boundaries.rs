//! Isolated and pass-through blending through the retained tree on both rasterizers.

use oxiview_base::{Affine, Color, CornerRadii, LayerId, PixelSize, Size};
use oxiview_core::{UiTree, node};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_render_wgpu::RenderContext;
use oxiview_style::{BlendMode, Length, Overflow, Position, Style};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness, compare};
use std::path::Path;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const SIZE: PixelSize = PixelSize {
    width: 160,
    height: 80,
};
fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}
fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}
fn clear() -> Color {
    Color::from_rgba8(0, 0, 0, 0)
}

fn tile(x: f64, y: f64, w: f64, h: f64, color: Color) -> Style {
    let mut style = Style {
        background: color,
        ..Default::default()
    };
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(w);
    style.layout.height = Length::Points(h);
    style
}

fn render_pair(tree: &mut UiTree) -> Result<RgbaImage> {
    let frame = tree.paint(Size::new(160.0, 80.0), 1.0)?;
    let cpu = CpuRenderer.render(&frame.scene, frame.root, SIZE)?;
    let gpu = RenderContext::new()?.render(&frame.scene, frame.root, SIZE)?;
    let image =
        |v: oxiview_base::RgbaImage| RgbaImage::new(v.width(), v.height(), v.pixels().to_vec());
    let cpu = image(cpu)?;
    let (comparison, _) = compare(
        &cpu,
        &image(gpu)?,
        &CompareOptions {
            channel_tolerance: 3,
            allowed_diff_ratio: 0.002,
        },
    )?;
    assert!(comparison.passed, "{comparison:?}");
    Ok(cpu)
}

fn pixel(image: &RgbaImage, x: usize, y: usize) -> &[u8] {
    let at = (y * SIZE.width as usize + x) * 4;
    &image.pixels()[at..at + 4]
}

#[test]
fn nested_repaint_boundaries_isolate_child_blends_on_both_renderers() -> Result {
    let mut tree = UiTree::new()?;
    tree.set_style(
        tree.root(),
        Style {
            background: blue(),
            ..Default::default()
        },
    )?;
    for (x, isolated) in [(6.0, true), (84.0, false)] {
        let panel = Style {
            overflow: Overflow::Clip,
            border_radii: CornerRadii::uniform(10.0),
            transform: Affine::new([1.0, 0.0, 0.0, 1.0, 1.0, 2.0]),
            ..tile(x, 6.0, 64.0, 64.0, clear())
        };
        let panel = node().style(panel);
        let panel = tree.mount(
            tree.root(),
            if isolated {
                panel.repaint_boundary()
            } else {
                panel
            },
        )?;
        tree.append(
            panel,
            Style {
                blend_mode: BlendMode::Multiply,
                ..tile(0.0, 0.0, 64.0, 64.0, red())
            },
        )?;
        let overlay = Style {
            opacity: 0.5,
            blend_mode: BlendMode::Screen,
            ..tile(20.0, 16.0, 42.0, 28.0, clear())
        };
        let nested = tree.mount(panel, node().style(overlay).layer(LayerId::allocate()))?;
        tree.append(
            nested,
            tile(0.0, 0.0, 42.0, 28.0, Color::from_rgba8(0, 255, 0, 255)),
        )?;
        tree.append(
            nested,
            Style {
                blend_mode: BlendMode::Screen,
                ..tile(20.0, 8.0, 28.0, 32.0, blue())
            },
        )?;
    }
    let image = render_pair(&mut tree)?;
    assert_eq!(pixel(&image, 16, 24), &[255, 0, 0, 255]);
    assert_eq!(pixel(&image, 94, 24), &[0, 0, 0, 255]);
    assert_eq!(pixel(&image, 7, 8), &[0, 0, 255, 255]);
    let overlap = pixel(&image, 52, 40);
    assert_eq!(overlap[0], 255);
    assert!((187..=189).contains(&overlap[1]) && (187..=189).contains(&overlap[2]));
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot(
        "m10-nested-repaint-boundaries",
        &image,
        &CompareOptions::default(),
    )?;
    Ok(())
}

#[test]
fn backdrop_blur_samples_only_the_current_repaint_boundary() -> Result {
    let mut tree = UiTree::new()?;
    tree.set_style(
        tree.root(),
        Style {
            background: blue(),
            ..Default::default()
        },
    )?;
    tree.append(tree.root(), tile(0.0, 0.0, 80.0, 80.0, red()))?;
    let panel = tree.mount(
        tree.root(),
        node()
            .style(tile(40.0, 10.0, 80.0, 25.0, clear()))
            .repaint_boundary(),
    )?;
    let blur = Style {
        backdrop_blur: 3.0,
        ..tile(0.0, 0.0, 80.0, 25.0, clear())
    };
    tree.append(panel, blur)?;
    tree.append(
        tree.root(),
        Style {
            backdrop_blur: 3.0,
            ..tile(40.0, 45.0, 80.0, 25.0, clear())
        },
    )?;
    let image = render_pair(&mut tree)?;
    assert_eq!(pixel(&image, 80, 20), &[0, 0, 255, 255]);
    let mixed = pixel(&image, 80, 55);
    assert!(mixed[0] > 100 && mixed[2] > 100);
    Ok(())
}
