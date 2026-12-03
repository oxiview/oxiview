//! Exercises static text selection through retained input, paint and platform commands.

use oxiview_base::{Color, Point, PointerCursor, Rect, Size};
use oxiview_core::{
    FocusPolicy, RichText, TextSpan, TextSpanStyle, TextStyle, TextSystem, UiTree, rich_text, text,
};
use oxiview_platform::{
    ClipboardRequest, KeyCode, KeyModifiers, PlatformCommand, PointerButton, WindowEvent,
};
use oxiview_scene::{Brush, EncodedNode, EncodedNodes, Primitive};
use oxiview_style::{Edges, LayoutStyle, Length, Position, Style};
use oxiview_text::GlyphImage;
use std::{cell::RefCell, rc::Rc, time::Duration};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const VIEWPORT: Size = Size::new(240.0, 150.0);

fn fixture() -> TestResult<(UiTree, TextStyle)> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    let tree = UiTree::with_text_system(Rc::new(RefCell::new(system)))?;
    Ok((
        tree,
        TextStyle {
            family: Some("Noto Sans".into()),
            ..Default::default()
        },
    ))
}

fn label_style(width: f64, padding: f64) -> Style {
    Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(width),
            padding: Edges::all(Length::Points(padding)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn dispatch(tree: &mut UiTree, event: WindowEvent) -> TestResult {
    tree.dispatch(&event, VIEWPORT, |_, _, _| {})?;
    Ok(())
}

fn button(tree: &mut UiTree, position: Point, pressed: bool, ms: u64) -> TestResult {
    dispatch(
        tree,
        WindowEvent::PointerButton {
            button: PointerButton::Primary,
            position,
            pressed,
            timestamp: Duration::from_millis(ms),
        },
    )?;
    Ok(())
}

fn click(tree: &mut UiTree, position: Point, ms: u64) -> TestResult {
    button(tree, position, true, ms)?;
    button(tree, position, false, ms + 10)
}

fn move_to(tree: &mut UiTree, position: Point, ms: u64) -> TestResult {
    dispatch(
        tree,
        WindowEvent::PointerMoved {
            position,
            timestamp: Duration::from_millis(ms),
        },
    )?;
    Ok(())
}

fn key(tree: &mut UiTree, code: KeyCode, modifiers: KeyModifiers) -> TestResult {
    for pressed in [true, false] {
        dispatch(
            tree,
            WindowEvent::Key {
                code,
                logical: code.us_logical_key(),
                modifiers,
                pressed,
                repeat: false,
                timestamp: Duration::from_secs(10),
            },
        )?;
    }
    Ok(())
}

fn scene(tree: &mut UiTree) -> TestResult<EncodedNodes> {
    let painted = tree.paint(VIEWPORT, 1.0)?;
    Ok(painted.scene.encode(painted.root)?.nodes)
}

fn glyphs(nodes: &[EncodedNode]) -> Vec<GlyphImage> {
    nodes
        .iter()
        .filter_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Image(rect, image),
                ..
            } => Some(GlyphImage {
                rect: *rect,
                image: image.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[test]
fn static_text_requires_opt_in_and_respects_explicit_cursor() -> TestResult {
    let (mut tree, font) = fixture()?;
    let id = tree.mount(
        tree.root(),
        text("Select", font).style(label_style(90.0, 0.0)),
    )?;
    let point = Point::new(3.0, 8.0);
    let end = Point::new(50.0, 8.0);
    move_to(&mut tree, point, 0)?;
    let hit = tree.hit_test(point)?.ok_or("expected text under pointer")?;
    assert_eq!(hit, id);
    assert_eq!(tree.cursor_for_hit(hit)?, PointerCursor::Default);
    button(&mut tree, point, true, 10)?;
    move_to(&mut tree, end, 20)?;
    assert_eq!(tree.capture_holder(), None);
    button(&mut tree, end, false, 30)?;
    assert_eq!(tree.selected_text(id)?, None);

    tree.set_text_selectable(id, true)?;
    move_to(&mut tree, point, 50)?;
    assert_eq!(tree.cursor_for_hit(hit)?, PointerCursor::Text);
    let mut style = tree.style(id)?.clone();
    style.cursor = Some(PointerCursor::Crosshair);
    tree.set_style(id, style)?;
    assert_eq!(tree.cursor_for_hit(hit)?, PointerCursor::Crosshair);
    Ok(())
}

#[test]
fn captured_drag_wraps_and_paints_highlights_behind_both_glyph_rows() -> TestResult {
    let (mut tree, font) = fixture()?;
    let source = "Alpha Bravo";
    let pad = 8.0;
    let width = 65.0;
    let id = tree.mount(
        tree.root(),
        text(source, font)
            .selectable(true)
            .style(label_style(width, pad)),
    )?;
    let before = scene(&mut tree)?;
    let original_ink = glyphs(&before);
    assert!(!original_ink.is_empty());
    let [left, top, right, bottom] = tree.bounds(id)?.edges();
    let anchor = Point::new(left + pad + 0.25, top + pad + 5.0);
    let outside = Point::new(right + 10.0, bottom - pad - 5.0);
    button(&mut tree, anchor, true, 10)?;
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(tree.capture_holder(), Some(id));
    move_to(&mut tree, outside, 30)?;
    assert_eq!(tree.text_selection(id)?, Some(0..source.len()));
    let selected = scene(&mut tree)?;
    assert_eq!(glyphs(&selected), original_ink);

    let highlights: Vec<_> = selected
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                ..
            } if color.to_srgb()[3] > 0.0 && !before.contains(node) => Some((index, *rect)),
            _ => None,
        })
        .collect();
    assert_eq!(highlights.len(), 2);
    let first = highlights[0].1.edges();
    let second = highlights[1].1.edges();
    assert_eq!(first[1], pad);
    assert!(second[1] >= first[3] - 0.01);
    for (index, highlight) in highlights {
        assert_highlight_pixels(&selected, index, highlight);
    }
    button(&mut tree, outside, false, 40)?;
    assert_eq!(tree.capture_holder(), None);
    assert_eq!(tree.selected_text(id)?.as_deref(), Some(source));
    click(&mut tree, Point::new(180.0, 100.0), 100)?;
    assert_eq!(tree.text_selection(id)?, None);
    assert_eq!(scene(&mut tree)?, before);
    Ok(())
}

fn assert_highlight_pixels(nodes: &[EncodedNode], fill_index: usize, highlight: Rect) {
    let [left, top, right, bottom] = highlight.edges();
    let mut opaque_ink = false;
    let mut first_ink_y = bottom;
    for (index, node) in nodes.iter().enumerate() {
        let EncodedNode::Draw {
            primitive: Primitive::Image(rect, image),
            ..
        } = node
        else {
            continue;
        };
        let width = image.width() as usize;
        for (pixel, rgba) in image.pixels().as_chunks::<4>().0.iter().enumerate() {
            let x = rect.origin().x() + (pixel % width) as f64 + 0.5;
            let y = rect.origin().y() + (pixel / width) as f64 + 0.5;
            if rgba[3] > 0 && (left..right).contains(&x) && (top..bottom).contains(&y) {
                assert!(index > fill_index, "selection fill covers a glyph pixel");
                first_ink_y = first_ink_y.min(y);
                opaque_ink |= rgba[3] == 255;
            }
        }
    }
    assert!(
        opaque_ink,
        "expected visible glyph ink inside this line's selection"
    );
    assert!(
        right - left >= 1.0 && first_ink_y - top >= 1.0,
        "expected exposed highlight pixels above this line's ink"
    );
}

fn inside_trailing_edge(rect: Rect) -> Point {
    let [left, top, right, bottom] = rect.edges();
    Point::new(left + 0.85 * (right - left), top.midpoint(bottom))
}

#[test]
fn rich_text_double_click_copies_unicode_words_and_punctuation_exactly() -> TestResult {
    let (mut tree, font) = fixture()?;
    let source = "pick 界!Café today";
    let start = source.find("Café").ok_or("missing fixture word")?;
    let rich = RichText::new(
        source,
        vec![TextSpan {
            range: start..start + "Café".len(),
            style: TextSpanStyle {
                color: Some(Color::from_rgba8(120, 30, 20, 255)),
                ..Default::default()
            },
        }],
    )?;
    let width = 200.0;
    let layout = tree
        .text_system()
        .borrow_mut()
        .layout_rich(&rich, &font, Some(width))?;
    let id = tree.mount(
        tree.root(),
        rich_text(rich, font)
            .selectable(true)
            .style(label_style(width, 0.0)),
    )?;
    let mut ms = 0;
    for (cluster, word) in [("界", "界"), ("!", "!"), ("é", "Café")] {
        let start = source.find(cluster).ok_or("missing fixture cluster")?;
        let rect = *layout
            .selection_rects(start..start + cluster.len())
            .first()
            .ok_or("missing shaped cluster")?;
        let point = inside_trailing_edge(rect);
        click(&mut tree, point, ms)?;
        click(&mut tree, point, ms + 100)?;
        let start = source.find(word).ok_or("missing fixture word")?;
        assert_eq!(tree.text_selection(id)?, Some(start..start + word.len()));
        assert_eq!(tree.selected_text(id)?.as_deref(), Some(word));
        for modifiers in [
            KeyModifiers {
                meta: true,
                ..Default::default()
            },
            KeyModifiers {
                control: true,
                ..Default::default()
            },
        ] {
            key(&mut tree, KeyCode::KeyC, modifiers)?;
            let mut commands = Vec::new();
            tree.drain_text_clipboard_commands(&mut commands);
            assert!(
                matches!(commands.as_slice(), [PlatformCommand::Clipboard(ClipboardRequest::Write { text, .. })] if text == word)
            );
        }
        ms += 1000;
    }
    Ok(())
}

#[test]
fn triple_click_selects_paragraph_and_keyboard_selection_clears_on_blur_or_escape() -> TestResult {
    let (mut tree, font) = fixture()?;
    let source = "first\nselect this line\nlast";
    let width = 200.0;
    let layout = tree
        .text_system()
        .borrow_mut()
        .layout(source, &font, Some(width))?;
    let start = "first\n".len();
    let rect = *layout
        .selection_rects(start..start + 1)
        .first()
        .ok_or("missing middle line")?;
    let id = tree.mount(
        tree.root(),
        text(source, font)
            .selectable(true)
            .style(label_style(width, 0.0)),
    )?;
    for ms in [0, 100, 200] {
        click(&mut tree, inside_trailing_edge(rect), ms)?;
    }
    assert_eq!(tree.selected_text(id)?.as_deref(), Some("select this line"));
    for modifiers in [
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
        KeyModifiers {
            control: true,
            ..Default::default()
        },
    ] {
        key(&mut tree, KeyCode::KeyA, modifiers)?;
        assert_eq!(tree.selected_text(id)?.as_deref(), Some(source));
        key(&mut tree, KeyCode::Escape, KeyModifiers::default())?;
        assert_eq!(tree.text_selection(id)?, None);
        key(&mut tree, KeyCode::KeyC, modifiers)?;
        let mut commands = Vec::new();
        tree.drain_text_clipboard_commands(&mut commands);
        assert!(commands.is_empty());
    }
    key(
        &mut tree,
        KeyCode::KeyA,
        KeyModifiers {
            control: true,
            ..Default::default()
        },
    )?;
    tree.clear_focus()?;
    assert_eq!(tree.selected_text(id)?, None);
    Ok(())
}

#[test]
fn disabling_selection_or_replacing_text_interrupts_a_drag_on_a_tab_stop() -> TestResult {
    let (mut tree, font) = fixture()?;
    let source = "original text";
    let id = tree.mount(
        tree.root(),
        text(source, font)
            .focusable(FocusPolicy::Tab)
            .selectable(true)
            .style(label_style(120.0, 0.0)),
    )?;
    let start = Point::new(0.25, 8.0);
    let end = Point::new(115.0, 8.0);
    for (ms, replace_source) in [(0, false), (1000, true)] {
        button(&mut tree, start, true, ms)?;
        move_to(&mut tree, end, ms + 10)?;
        assert_eq!(tree.capture_holder(), Some(id));
        assert_eq!(tree.selected_text(id)?.as_deref(), Some(source));
        if replace_source {
            tree.set_text(id, "界")?;
        } else {
            tree.set_text_selectable(id, false)?;
            assert_eq!(tree.capture_holder(), None);
            assert_eq!(tree.cursor_for_hit(id)?, PointerCursor::Default);
        }
        move_to(&mut tree, end, ms + 20)?;
        assert_eq!(tree.focused_node(), Some(id));
        assert_eq!(tree.capture_holder(), None);
        assert_eq!(tree.text_selection(id)?, None);
        button(&mut tree, end, false, ms + 30)?;
        tree.set_text_selectable(id, true)?;
    }
    Ok(())
}
