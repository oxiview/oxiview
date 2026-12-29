//! Reach real glyph layouts through the same hit tests used by browser input.
use super::*;
use oxiview::text::{TextShaping, TextStyle, TextSystem};

fn fonts() -> TextSystem {
    let mut fonts = TextSystem::without_system_fonts();
    for name in ["WebsiteSans", "WebsiteCJK"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../assets/fonts/{name}.ttf"));
        fonts.register_font(std::fs::read(path).unwrap()).unwrap();
    }
    fonts
}

fn layout(fonts: &mut TextSystem, text: &str, width: f64) -> Rc<TextLayout> {
    Rc::new(
        fonts
            .layout(
                text,
                &TextStyle {
                    family: Some("Website Sans, Website CJK".into()),
                    ..TextStyle::default()
                },
                Some(width),
            )
            .unwrap(),
    )
}

fn run(layout: Rc<TextLayout>, y: f64) -> Run {
    Run {
        layout,
        at: Point::new(0., y),
        clip: Box2::new(0., 0., 600., 500.),
        position: Position((y * 64.) as i64, 0),
        fixed: false,
    }
}

#[test]
fn optical_sizes_are_logical_and_keep_the_source() {
    let mut system = fonts();
    let text = "Pure Rust.";
    let style = TextStyle {
        family: Some("Website Sans".into()),
        weight: 620,
        font_size: 85.,
        tracking: -0.043 * 85.,
        ..TextStyle::default()
    };
    let original = system.layout(text, &style, None).unwrap();
    let display = system
        .layout_with_shaping(
            text,
            &style,
            TextShaping {
                optical_sizing: true,
                ..Default::default()
            },
            None,
        )
        .unwrap();
    assert!(display.size().width() + 10. < original.size().width());
    assert_eq!(display.source_text(), text);
    assert!(
        display.size().width() > 350. && display.size().width() < 367.,
        "{}",
        display.size().width()
    );
}

#[test]
fn word_hit_and_reverse_drag_preserve_unicode_and_soft_wraps() {
    let mut system = fonts();
    let text = "Native UI, 组件库 and examples";
    let first = layout(&mut system, text, 105.);
    assert!(first.line_count() > 1);
    let mut selection = Selection::default();
    selection.begin_frame(600.);
    selection.runs.push(run(first, 0.));
    selection
        .runs
        .push(run(layout(&mut system, "End", 240.), 105.));
    assert!(selection.contains(20., 12.));
    assert!(!selection.contains(480., 12.));
    assert!(selection.select(20., 12., 2, false));
    assert_eq!(selection.text(), "Native");
    assert_eq!(selection.editor(text, 20., 12., 2), [0, 6]);
    assert!(selection.select(28., 110., 1, false));
    assert!(selection.select(0., 8., 1, true));
    assert_eq!(selection.text(), format!("{text}\nEnd"));
    selection.begin_frame(600.);
    assert_eq!(selection.text(), format!("{text}\nEnd"));
    assert!(selection.clear());
    assert!(selection.text().is_empty());
}
