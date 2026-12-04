//! Window-free composition of an independently rendered racing frame and self-drawn HUD.

use oxiview_app::{TextStyle, TextSystem, render_headless_scene, text};
use oxiview_base::{Color, CornerRadii, PixelSize, RgbaImage, Size, UnderlayContent};
use oxiview_core::{UiTree, View, node};
use oxiview_style::{Alignment, Edges, Length, Position, Style};
use oxiview_testing::{CompareOptions, SnapshotHarness};
use std::{cell::RefCell, path::Path, rc::Rc};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const SIZE: PixelSize = PixelSize {
    width: 320,
    height: 180,
};

fn game_pixel(x: i32, y: i32) -> [u8; 4] {
    let distance = y - 87;
    let center = 160 + (90 - distance).max(0).pow(2) / 180;
    let offset = (x - center).abs();
    let ridge = 70 + ((x + 32) % 96 - 48).abs() / 3;
    let rgb = if y < ridge {
        if (x - 244).pow(2) + (y - 58).pow(2) < 16 * 16 {
            [255, 211, 142]
        } else {
            [88 + y as u8, 125 + y as u8 / 2, 201]
        }
    } else if y < 87 {
        [75, 91, 124]
    } else if offset > 5 + distance * 2 {
        if distance / 7 % 2 == 0 {
            [53, 119, 111]
        } else {
            [61, 130, 116]
        }
    } else if offset >= distance * 2 {
        if distance / 6 % 2 == 0 {
            [231, 129, 109]
        } else {
            [246, 225, 190]
        }
    } else if offset < 1 + distance / 30 && distance / 9 % 2 == 0 {
        [237, 216, 166]
    } else {
        [52, 60, 77]
    };
    [rgb[0], rgb[1], rgb[2], 255]
}

fn badge(label: &str) -> View {
    let mut style = Style {
        background: Color::from_rgba8(40, 49, 67, 225),
        border_color: Color::from_rgba8(161, 182, 205, 255),
        border_radii: CornerRadii::uniform(4.0),
        ..Default::default()
    };
    style.layout.padding = Edges::all(Length::Points(4.0));
    style.layout.border_width = Edges::all(1.0);
    node().style(style).child(text(
        label,
        TextStyle {
            font_size: 12.0,
            family: Some("Noto Sans".into()),
            color: Color::from_rgba8(248, 249, 252, 255),
            ..Default::default()
        },
    ))
}

#[test]
fn m10_underlay_hud() -> Result {
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
    let pixels = (0..180)
        .flat_map(|y| (0..320).flat_map(move |x| game_pixel(x, y)))
        .collect();
    let content = UnderlayContent::default();
    content.publish_fallback(Some(RgbaImage::new(SIZE, pixels)?));
    let mut game = Style::default();
    game.layout.width = Length::Percent(1.0);
    game.layout.height = Length::Percent(1.0);
    game.layout.position = Position::Absolute;
    tree.mount(tree.root(), node().style(game).underlay(content))?;
    let mut bar = Style {
        backdrop_blur: 10.0,
        border_color: Color::from_rgba8(231, 237, 246, 255),
        background: Color::from_rgba8(228, 235, 246, 190),
        ..Default::default()
    };
    bar.layout.position = Position::Absolute;
    bar.layout.width = Length::Percent(1.0);
    bar.layout.padding = Edges::all(Length::Points(6.0));
    bar.layout.column_gap = Length::Points(8.0);
    bar.layout.align_items = Alignment::Center;
    bar.layout.border_width.bottom = 1.0;
    tree.mount(
        tree.root(),
        node()
            .style(bar)
            .child(badge("SCORE   012480"))
            .child(badge("120 FPS")),
    )?;
    let frame = tree.paint(Size::new(320.0, 180.0), 1.0)?;
    assert!(!frame.scene.encode(frame.root)?.has_blurs());
    let pixels = render_headless_scene(&frame, SIZE)?;
    assert_eq!(
        &pixels.pixels()[pixels.pixels().len() - 4..],
        &game_pixel(319, 179)
    );
    let actual =
        oxiview_testing::RgbaImage::new(SIZE.width, SIZE.height, pixels.pixels().to_vec())?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &root.join("../..").canonicalize()?,
        root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot("m10-underlay-hud", &actual, &CompareOptions::default())?;
    Ok(())
}

#[test]
fn offset_underlay_blends_straight_srgb_beneath_the_scaled_ui() -> Result {
    let mut tree = UiTree::new()?;
    let content = UnderlayContent::default();
    content.publish_fallback(Some(RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![0, 0, 255, 128],
    )?));
    let mut parent = Style::default();
    parent.layout.position = Position::Absolute;
    parent.layout.inset.left = Length::Points(1.0);
    parent.layout.width = Length::Points(4.0);
    parent.layout.height = Length::Points(2.0);
    let mut child = parent.clone();
    child.layout.width = Length::Points(2.0);
    tree.mount(
        tree.root(),
        node()
            .style(parent)
            .child(node().style(child).underlay(content.clone())),
    )?;
    let mut hud = Style {
        background: Color::from_rgba8(255, 0, 0, 128),
        ..Default::default()
    };
    hud.layout.position = Position::Absolute;
    hud.layout.width = Length::Percent(1.0);
    hud.layout.height = Length::Percent(1.0);
    tree.mount(tree.root(), node().style(hud))?;
    let frame = tree.paint(Size::new(6.0, 2.0), 2.0)?;
    assert_eq!(
        content.physical_size(),
        PixelSize {
            width: 4,
            height: 4
        }
    );
    let pixels = render_headless_scene(
        &frame,
        PixelSize {
            width: 12,
            height: 4,
        },
    )?;
    for (x, pixel) in pixels
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .take(12)
        .enumerate()
    {
        let expected = if (4..8).contains(&x) {
            [170, 0, 85, 192]
        } else {
            [255, 0, 0, 128]
        };
        assert_eq!(*pixel, expected, "physical column {x}");
    }
    Ok(())
}
