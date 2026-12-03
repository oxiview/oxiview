//! Exercises retained inline keycaps through paragraph reflow, paint, pointer routing and clipping.

use oxiview_base::{Affine, Color, CornerRadii, Point, Rect, Size};
use oxiview_core::{
    Action, ActionSource, FocusPolicy, InlineView, NodeId, NodeSemantics, RichText, SemanticRole,
    TextOverflow, TextSpan, TextSpanStyle, TextStyle, TextSystem, UiTree, node, rich_text_inlines,
    text,
};
use oxiview_platform::{KeyCode, KeyModifiers, PointerButton, WindowEvent};
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{Edges, LayoutStyle, Length, Position, Style};
use oxiview_window::PaintedScene;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const WIDE: Size = Size::new(360.0, 160.0);
const NARROW: Size = Size::new(79.0, 160.0);
const SOURCE: &str = "Press  to run";
const PAD: f64 = 5.0;

fn keycap_fill() -> Color {
    Color::from_rgba8(75, 130, 188, 255)
}

fn code_fill() -> Color {
    Color::from_rgba8(178, 100, 36, 255)
}

fn border() -> Color {
    Color::from_rgba8(120, 24, 52, 255)
}

struct Paragraph {
    tree: UiTree,
    paragraph: NodeId,
    keycap: NodeId,
    actions: Rc<RefCell<Vec<ActionSource>>>,
}

fn fixture() -> TestResult<Paragraph> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(system)))?;
    let actions = Rc::new(RefCell::new(Vec::new()));
    let record = Rc::clone(&actions);
    let font = TextStyle {
        family: Some("Noto Sans".into()),
        ..Default::default()
    };
    let mounted = Rc::new(Cell::new(None));
    let keycap_id = Rc::clone(&mounted);
    let control = node()
        .child(text("[Space]", font.clone()).style(Style {
            hit_test: false,
            ..Default::default()
        }))
        .style(Style {
            background: keycap_fill(),
            layout: LayoutStyle {
                padding: Edges::all(Length::Points(2.0)),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::Button, "Space"))
        .focusable(FocusPolicy::Tab)
        .on_action(Action::new("test.run", "Run"), move |event, _, _| {
            record.borrow_mut().push(event.source);
        })
        .activate_with("test.run")
        .on_mount(move |id| keycap_id.set(Some(id)));
    let content = RichText::new(
        SOURCE,
        vec![TextSpan {
            range: SOURCE.len() - 3..SOURCE.len(),
            style: TextSpanStyle {
                background: Some(code_fill()),
                border_color: Some(border()),
                border_width: 1.0,
                corner_radii: CornerRadii::uniform(4.0),
                horizontal_padding: 2.0,
                color: Some(Color::from_rgba8(24, 86, 37, 255)),
                ..Default::default()
            },
        }],
    )?;
    let view = rich_text_inlines(
        content,
        font,
        vec![InlineView::new("Press ".len(), control)],
    )
    .style(Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Percent(1.0),
            padding: Edges::all(Length::Points(PAD)),
            ..Default::default()
        },
        ..Default::default()
    });
    let paragraph = tree.mount(tree.root(), view)?;
    let keycap = mounted.get().ok_or("inline control did not mount")?;
    Ok(Paragraph {
        tree,
        paragraph,
        keycap,
        actions,
    })
}

fn device_rect(rect: Rect, transform: Affine) -> Rect {
    let [x0, y0, x1, y1] = rect.edges();
    let start = transform.transform_point(Point::new(x0, y0));
    let end = transform.transform_point(Point::new(x1, y1));
    Rect::new(start.x(), start.y(), end.x(), end.y())
}

fn fill_bounds(scene: &PaintedScene, color: Color) -> TestResult<Option<Rect>> {
    Ok(scene
        .scene
        .encode(scene.root)?
        .nodes
        .into_iter()
        .find_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(ink)),
                transform,
                ..
            } if ink == color => Some(device_rect(rect, transform)),
            _ => None,
        }))
}

fn assert_code_paint(scene: &PaintedScene, scale: f64) -> TestResult {
    let mut capsule = None;
    let mut stroke_seen = false;
    let mut glyphs_seen = 0;
    for node in scene.scene.encode(scene.root)?.nodes {
        let EncodedNode::Draw {
            primitive,
            transform,
            ..
        } = node
        else {
            continue;
        };
        match primitive {
            Primitive::Fill(rect, radii, Brush::Solid(ink)) if ink == code_fill() => {
                let rect = device_rect(rect, transform);
                for edge in rect.edges() {
                    assert!(
                        (edge.round() - edge).abs() < 1e-5,
                        "fractional capsule edge: {edge}"
                    );
                }
                let x_scale = transform.coefficients()[0];
                assert_eq!(radii.values()[0] * x_scale, 4.0 * scale);
                capsule = Some(rect);
            }
            Primitive::Stroke(_, _, width, Brush::Solid(ink)) if ink == border() => {
                assert!(capsule.is_some());
                assert_eq!(width * transform.coefficients()[0], scale);
                stroke_seen = true;
            }
            Primitive::Image(rect, image)
                if image
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[..3] == [24, 86, 37] && pixel[3] > 128) =>
            {
                let capsule = capsule.ok_or("code glyph painted before its background")?;
                assert!(stroke_seen, "code glyph painted before its stroke");
                let [left, top, right, bottom] = device_rect(rect, transform).edges();
                let [x0, y0, x1, y1] = capsule.edges();
                assert!(x0 <= left && right <= x1 && y0 <= top && bottom <= y1);
                glyphs_seen += 1;
            }
            _ => {}
        }
    }
    assert_eq!(glyphs_seen, 3);
    Ok(())
}

#[test]
fn rich_inline_reflows_padded_control_and_routes_click_to_its_action() -> TestResult {
    let Paragraph {
        mut tree,
        paragraph,
        keycap,
        actions,
    } = fixture()?;
    tree.paint(WIDE, 1.0)?;
    let first = tree.bounds(keycap)?;
    assert!(first.origin().x() > PAD + 20.0);
    let wide_height = tree.bounds(paragraph)?.size().height();
    let narrow = tree.paint(NARROW, 1.0)?;
    let after = tree.bounds(keycap)?;
    assert_eq!(first.size(), after.size());
    assert!(after.size().width() > 40.0 && after.size().height() > 16.0);
    let first_line = tree
        .text_system()
        .borrow_mut()
        .layout(
            "Press",
            &TextStyle {
                family: Some("Noto Sans".into()),
                ..Default::default()
            },
            None,
        )?
        .size()
        .height();
    assert!((after.origin().y() - PAD - first_line).abs() < 1e-4);
    assert_eq!(after.origin().x(), PAD);
    assert!(tree.bounds(paragraph)?.size().height() > wide_height);
    assert_eq!(fill_bounds(&narrow, keycap_fill())?, Some(after));
    assert_code_paint(&narrow, 1.0)?;
    assert_code_paint(&tree.paint(NARROW, 2.0)?, 2.0)?;
    let position = Point::new(after.origin().x() + 6.0, after.origin().y() + 6.0);
    assert_eq!(tree.hit_test(position)?, Some(keycap));
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                timestamp: Duration::from_millis(if pressed { 10 } else { 11 }),
            },
            NARROW,
            |_, _, _| {},
        )?;
    }
    assert_eq!(*actions.borrow(), [ActionSource::Pointer]);
    assert!(tree.hover_path().contains(&paragraph));
    assert_eq!(tree.hover_path().last(), Some(&keycap));
    assert_eq!(
        tree.semantics(keycap)?
            .ok_or("missing keycap semantics")?
            .role,
        SemanticRole::Button
    );
    tree.focus(keycap)?;
    assert_eq!(tree.focused_node(), Some(keycap));
    Ok(())
}

#[test]
fn ellipsis_hides_keycap_paint_and_hit_until_it_fits_again() -> TestResult {
    let Paragraph {
        mut tree,
        paragraph,
        keycap,
        ..
    } = fixture()?;
    tree.paint(NARROW, 1.0)?;
    let rect = tree.bounds(keycap)?;
    let old = Point::new(rect.origin().x() + 2.0, rect.origin().y() + 2.0);
    assert_eq!(tree.hit_test(old)?, Some(keycap));
    tab(&mut tree, NARROW)?;
    assert_eq!(tree.focused_node(), Some(keycap));
    tree.set_text_overflow(paragraph, TextOverflow::Ellipsis)?;
    let clipped = tree.paint(NARROW, 1.0)?;
    assert_eq!(fill_bounds(&clipped, keycap_fill())?, None);
    assert_ne!(tree.hit_test(old)?, Some(keycap));
    assert!(tree.contains(keycap));
    assert_ne!(tree.focused_node(), Some(keycap));
    tab(&mut tree, NARROW)?;
    assert_ne!(tree.focused_node(), Some(keycap));
    let restored = tree.paint(WIDE, 1.0)?;
    assert_eq!(
        fill_bounds(&restored, keycap_fill())?,
        Some(tree.bounds(keycap)?)
    );
    let origin = tree.bounds(keycap)?.origin();
    assert_eq!(
        tree.hit_test(Point::new(origin.x() + 2.0, origin.y() + 2.0))?,
        Some(keycap)
    );
    tab(&mut tree, WIDE)?;
    assert_eq!(tree.focused_node(), Some(keycap));
    Ok(())
}

fn tab(tree: &mut UiTree, size: Size) -> TestResult {
    let event = WindowEvent::Key {
        code: KeyCode::Tab,
        logical: KeyCode::Tab.us_logical_key(),
        modifiers: KeyModifiers::default(),
        pressed: true,
        repeat: false,
        timestamp: Duration::from_millis(15),
    };
    tree.dispatch(&event, size, |_, _, _| {})?;
    Ok(())
}

#[test]
fn changing_nested_keycap_label_remeasures_and_reflows_the_paragraph() -> TestResult {
    let Paragraph {
        mut tree, keycap, ..
    } = fixture()?;
    let viewport = Size::new(130.0, 160.0);
    tree.paint(viewport, 1.0)?;
    let short = tree.bounds(keycap)?;
    assert!(short.origin().x() > PAD);
    let label = tree.children(keycap)?[0];
    tree.set_text(label, "[Space key]")?;
    tree.paint(viewport, 1.0)?;
    let long = tree.bounds(keycap)?;
    assert!(long.size().width() > short.size().width());
    assert_eq!(long.origin().x(), PAD);
    assert!(long.origin().y() > short.origin().y());
    tree.set_text(label, "[Space]")?;
    tree.paint(viewport, 1.0)?;
    assert_eq!(tree.bounds(keycap)?, short);
    Ok(())
}

#[test]
fn absolute_keycap_reserves_its_declared_width_and_reflows_after_style_change() -> TestResult {
    let Paragraph {
        mut tree, keycap, ..
    } = fixture()?;
    let size = Size::new(130.0, 160.0);
    let mut style = tree.style(keycap)?.clone();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(210.0);
    style.layout.inset.top = Length::Points(70.0);
    style.layout.width = Length::Points(60.0);
    tree.set_style(keycap, style.clone())?;
    tree.paint(size, 1.0)?;
    let first = tree.bounds(keycap)?;
    assert!(first.origin().x() > PAD && first.edges()[2] <= size.width() - PAD);
    assert_eq!(first.size().width(), 60.0);
    style.layout.width = Length::Points(95.0);
    tree.set_style(keycap, style)?;
    tree.paint(size, 1.0)?;
    let next = tree.bounds(keycap)?;
    assert_eq!(next.origin().x(), PAD);
    assert_eq!(next.size().width(), 95.0);
    assert!(next.origin().y() > first.origin().y());
    Ok(())
}

#[test]
fn inline_view_centers_optically_on_line_cap_height_and_vector_labels_center_ink() -> TestResult {
    let Paragraph {
        mut tree,
        paragraph,
        keycap,
        ..
    } = fixture()?;
    tree.paint(WIDE, 1.0)?;
    let baseline = PAD
        + tree
            .text_system()
            .borrow_mut()
            .layout(
                "Press",
                &TextStyle {
                    family: Some("Noto Sans".into()),
                    ..Default::default()
                },
                None,
            )?
            .first_baseline()
            .ok_or("missing baseline")?;
    let [_, top, _, bottom] = tree.bounds(keycap)?.edges();
    // An optically centered inline box extends below the baseline rather than sitting on top of it.
    assert!(
        bottom > baseline + 2.0,
        "inline box bottom {bottom} should extend below {baseline}"
    );
    assert!(
        top < baseline - 6.0,
        "inline box top {top} should extend above {baseline}"
    );
    let _ = paragraph;

    let style = TextStyle {
        font_size: 12.0,
        line_height: 1.0,
        family: Some("Noto Sans".into()),
        ..Default::default()
    };
    let mut box_style = Style::default();
    box_style.layout.height = Length::Points(28.0);
    let plain = tree.mount(
        tree.root(),
        text("Space", style.clone()).style(box_style.clone()),
    )?;
    let centered = tree.mount(
        tree.root(),
        text("Space", style)
            .center_single_line_ink()
            .style(box_style),
    )?;
    let painted = tree.paint(WIDE, 8.0)?;
    let glyph_y = |node: NodeId| -> TestResult<f64> {
        let root = tree
            .painted_content_node(node)
            .ok_or("missing content node")?;
        for child in painted.scene.children(Some(root))? {
            if let oxiview_scene::NodeKind::Draw(Primitive::Glyph(g)) =
                painted.scene.content(*child)?
            {
                return Ok(g.origin.y());
            }
        }
        Err("missing vector glyph".into())
    };
    assert!(
        glyph_y(centered)? > glyph_y(plain)? + 4.0,
        "vector glyph should shift down into 28pt box center"
    );
    Ok(())
}
