//! Retained paragraph overflow under viewport, content, and theme updates.

use oxiview_base::{Color, Point, Size};
use oxiview_core::{
    NodeId, RichText, TextOverflow, TextSpan, TextSpanStyle, TextStyle, TextSystem, UiTree, View,
    rich_text, text,
};
use oxiview_scene::{EncodedNode, Primitive};
use oxiview_style::{LayoutPatch, Length, Position, StylePatch, Theme};
use oxiview_text::GlyphImage;
use std::{cell::RefCell, rc::Rc};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fixture() -> Result<(UiTree, TextStyle), Box<dyn std::error::Error>> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    let tree = UiTree::with_text_system(Rc::new(RefCell::new(system)))?;
    let style = TextStyle {
        family: Some("Noto Sans".into()),
        ..Default::default()
    };
    Ok((tree, style))
}

fn label(view: View) -> View {
    view.theme_type("label").style_patch(StylePatch {
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            width: Some(Length::Percent(1.0)),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn assert_visible_text(
    tree: &mut UiTree,
    id: NodeId,
    width: f64,
    expected: &RichText,
    style: &TextStyle,
) -> TestResult {
    let scene = tree.paint(Size::new(width, 200.0), 1.0)?;
    let actual: Vec<_> = scene
        .scene
        .encode(scene.root)?
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Image(rect, image),
                ..
            } => Some(GlyphImage { rect, image }),
            _ => None,
        })
        .collect();
    let system = tree.text_system();
    let mut system = system.borrow_mut();
    let layout = system.layout_rich(expected, style, Some(width))?;
    assert_eq!(
        tree.text_size(id)?,
        Size::new(width, layout.size().height())
    );
    let glyphs = system.glyph_images(&layout, Point::new(0.0, 0.0), 1.0)?;
    assert!(!glyphs.is_empty());
    assert!(actual == glyphs, "painted glyphs differ at width {width}");
    Ok(())
}

#[test]
fn ellipsis_viewport_resize_restores_full_source_and_original_cut() -> TestResult {
    let (mut tree, style) = fixture()?;
    let source = RichText::plain("WWWWWWWW");
    let cut = RichText::plain("WWW…");
    let narrow = tree
        .text_system()
        .borrow_mut()
        .layout_rich(&cut, &style, None)?
        .size()
        .width()
        .ceil();
    let id = tree.mount(
        tree.root(),
        label(text(source.as_str(), style.clone()).ellipsis()),
    )?;
    for (width, visible) in [(narrow, &cut), (400.0, &source), (narrow, &cut)] {
        assert_visible_text(&mut tree, id, width, visible, &style)?;
        assert_eq!(tree.text_source(id)?, source.as_str());
    }
    tree.set_text(id, "OK")?;
    assert_visible_text(&mut tree, id, narrow, &RichText::plain("OK"), &style)
}

#[test]
fn rich_line_clamp_content_and_theme_updates_refresh_geometry_and_glyphs() -> TestResult {
    let (mut tree, style) = fixture()?;
    let span = TextSpan {
        range: 0..5,
        style: TextSpanStyle {
            weight: Some(700),
            color: Some(Color::from_rgba8(180, 10, 20, 255)),
            ..Default::default()
        },
    };
    let source = RichText::new("First\nSecond\nThird", vec![span.clone()])?;
    let id = tree.mount(
        tree.root(),
        label(rich_text(source, style.clone()).line_clamp(2)),
    )?;
    let visible = RichText::new("First\nSecond…", vec![span.clone()])?;
    assert_visible_text(&mut tree, id, 140.0, &visible, &style)?;

    tree.set_rich_text(
        id,
        RichText::new("Other\nLabel\nHidden", vec![span.clone()])?,
    )?;
    let visible = RichText::new("Other\nLabel…", vec![span])?;
    assert_visible_text(&mut tree, id, 140.0, &visible, &style)?;
    for (size, weight) in [(22, 400), (22, 800)] {
        tree.set_theme(Theme::from_toml(&format!(
            "version = 1\n[rules.label]\ntext_size = {size}\ntext_weight = {weight}"
        ))?)?;
        let themed = TextStyle {
            font_size: f64::from(size),
            weight,
            ..style.clone()
        };
        assert_visible_text(&mut tree, id, 140.0, &visible, &themed)?;
    }
    Ok(())
}

#[test]
fn overflow_clip_after_line_clamp_keeps_two_lines_without_marker() -> TestResult {
    let (mut tree, style) = fixture()?;
    let id = tree.mount(
        tree.root(),
        label(
            text("First\nSecond\nThird", style.clone())
                .ellipsis()
                .max_lines(2)
                .text_overflow(TextOverflow::Clip),
        ),
    )?;
    assert!(tree.set_max_lines(id, Some(0)).is_err());
    assert_visible_text(
        &mut tree,
        id,
        140.0,
        &RichText::plain("First\nSecond"),
        &style,
    )?;
    tree.set_max_lines(id, None)?;
    assert_visible_text(
        &mut tree,
        id,
        140.0,
        &RichText::plain("First\nSecond\nThird"),
        &style,
    )?;
    tree.set_text_overflow(id, TextOverflow::Ellipsis)?;
    assert_visible_text(&mut tree, id, 140.0, &RichText::plain("First…"), &style)
}
