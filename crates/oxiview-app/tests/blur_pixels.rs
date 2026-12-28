//! Checks a retained frosted panel through both renderers at two display scales.

use oxiview_base::{Color, CornerRadii, Size};
use oxiview_core::UiTree;
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{PixelSize, RgbaImage};
use oxiview_style::{Length, Position, Style};

fn box_style(at: [f64; 2], extent: [f64; 2], color: Color) -> Style {
    let mut style = Style {
        background: color,
        ..Default::default()
    };
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(at[0]);
    style.layout.inset.top = Length::Points(at[1]);
    style.layout.width = Length::Points(extent[0]);
    style.layout.height = Length::Points(extent[1]);
    style
}

fn pixel(image: &RgbaImage, scale: u32, x: u32, y: u32) -> &[u8] {
    let offset = (scale * y * image.width() + scale * x) as usize * 4;
    &image.pixels()[offset..offset + 4]
}

#[test]
fn frosted_panel_samples_across_its_edge_before_painting_tint_and_content()
-> Result<(), Box<dyn std::error::Error>> {
    let gpu = RenderContext::new()?;
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let black = Color::from_rgba8(0, 0, 0, 255);
    let white = Color::from_rgba8(255, 255, 255, 255);
    let blue = Color::from_rgba8(0, 0, 255, 255);
    tree.append(root, box_style([0.0, 0.0], [64.0, 48.0], black))?;
    tree.append(root, box_style([32.0, 0.0], [32.0, 48.0], white))?;
    let tint = Color::from_rgba8(255, 0, 0, 64);
    let panel = tree.append(
        root,
        Style {
            backdrop_blur: 8.0,
            border_radii: CornerRadii::uniform(8.0),
            ..box_style([32.0, 8.0], [28.0, 32.0], tint)
        },
    )?;
    tree.append(panel, box_style([16.0, 8.0], [2.0, 16.0], blue))?;

    for scale in [1, 2] {
        let frame = tree.paint(Size::new(64.0, 48.0), f64::from(scale))?;
        let size = PixelSize {
            width: 64 * scale,
            height: 48 * scale,
        };
        for image in [
            CpuRenderer.render(&frame.scene, frame.root, size)?,
            gpu.render(&frame.scene, frame.root, size)?,
        ] {
            assert_eq!(pixel(&image, scale, 32, 8), [255; 4], "rounded corner");
            assert_eq!(pixel(&image, scale, 31, 24), [0, 0, 0, 255], "outside");
            assert_eq!(pixel(&image, scale, 48, 24), [0, 0, 255, 255], "foreground");
            // The mask starts exactly on a black/white step. At its first pixel center
            // the kernel integrates just over half white, then the red tint composites.
            let edge = pixel(&image, scale, 32, 24);
            assert!(
                (207..=212).contains(&edge[0]) && (164..=171).contains(&edge[1]),
                "scale {scale}, panel edge {edge:?}"
            );
            assert_eq!((edge[1], edge[3]), (edge[2], 255));
            // One logical standard deviation farther into white gives ~84% white
            // before tint at either display scale.
            let inner = pixel(&image, scale, 40, 24);
            assert!(
                (240..=245).contains(&inner[0]) && (207..=212).contains(&inner[1]),
                "scale {scale}, one sigma inside {inner:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn progressive_masked_bands_match_across_backends_at_two_scales()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::{Point, Rect};
    use oxiview_scene::{Brush, ColorStop, Primitive};

    let gpu = RenderContext::new()?;
    let mut tree = UiTree::new()?;
    let base = Color::from_rgba8(20, 40, 60, 255);
    let bright = Color::from_rgba8(230, 205, 175, 255);
    tree.append(tree.root(), box_style([0.0, 0.0], [192.0, 144.0], base))?;
    tree.append(tree.root(), box_style([96.0, 0.0], [96.0, 144.0], bright))?;
    let panel = tree.append(
        tree.root(),
        box_style([71.0, 53.0], [56.0, 48.0], Color::from_rgba8(0, 0, 0, 0)),
    )?;
    let bands = [1.5, 4.0, 9.0, 16.0]
        .into_iter()
        .enumerate()
        .map(|(index, sigma)| Primitive::MaskedBackdropBlur {
            rect: Rect::new(0.0, 0.0, 56.0, 48.0),
            radii: CornerRadii::default(),
            sigma,
            mask: Brush::LinearGradient(
                Point::new(0.0, 0.0),
                Point::new(0.0, 48.0),
                vec![
                    ColorStop {
                        position: 0.0,
                        color: Color::from_rgba8(255, 255, 255, 255),
                    },
                    ColorStop {
                        position: 1.0 - index as f64 * 0.18,
                        color: Color::from_rgba8(255, 255, 255, 0),
                    },
                ],
            ),
        })
        .collect();
    tree.set_content(panel, bands)?;
    for scale in [1, 2] {
        let frame = tree.paint(Size::new(192.0, 144.0), f64::from(scale))?;
        let size = PixelSize {
            width: 192 * scale,
            height: 144 * scale,
        };
        let cpu = CpuRenderer.render(&frame.scene, frame.root, size)?;
        let device = gpu.render(&frame.scene, frame.root, size)?;
        for y in 52..102 {
            for x in 70..128 {
                let actual = pixel(&cpu, scale, x, y);
                let expected = pixel(&device, scale, x, y);
                assert!(
                    actual
                        .iter()
                        .zip(expected)
                        .all(|(a, b)| a.abs_diff(*b) <= 3),
                    "at {x},{y} scale {scale}: CPU {actual:?} GPU {expected:?}"
                );
            }
        }
        for image in [&cpu, &device] {
            assert_eq!(pixel(image, scale, 95, 52), [20, 40, 60, 255]);
            assert!(pixel(image, scale, 95, 54)[0] > 130);
            assert!(pixel(image, scale, 95, 100)[0] < 45);
        }
    }
    Ok(())
}
