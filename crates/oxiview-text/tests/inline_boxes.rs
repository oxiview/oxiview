//! Checks span decoration fragments and in-flow reservations with a registered fixture font.

use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_text::{
    Caret, Error, InlineBoxSpec, RichText, TextAlign, TextOverflow, TextSpan, TextSpanStyle,
    TextStyle, TextSystem,
};

fn fixture() -> Result<(TextSystem, TextStyle), Error> {
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(include_bytes!("fonts/NotoSans.ttf").to_vec())?;
    Ok((
        fonts,
        TextStyle {
            family: Some("Noto Sans".into()),
            ..Default::default()
        },
    ))
}

fn capsule() -> TextSpanStyle {
    TextSpanStyle {
        background: Some(Color::from_rgba8(80, 10, 10, 255)),
        border_color: Some(Color::from_rgba8(50, 30, 60, 255)),
        border_width: 1.25,
        corner_radii: CornerRadii::new(1.0, 2.0, 3.0, 4.0),
        ..Default::default()
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
}

fn reservation(id: u64, index: usize, width: f64, height: f64) -> InlineBoxSpec {
    InlineBoxSpec {
        id,
        index,
        width,
        height,
        baseline: None,
    }
}

#[test]
fn span_box_fragment_bounds_follow_glyph_advances_and_line_breaks() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let source = "xoo oo";
    let word = fonts.layout("oo", &style, None)?.size().width();
    let prefix = fonts
        .layout_editable(source, &style, None)?
        .caret_rect(Caret::new(1))
        .unwrap()
        .origin()
        .x();
    let span = TextSpan {
        range: 1..source.len(),
        style: capsule(),
    };
    let content = RichText::new(source, vec![span.clone()])?;
    let natural = fonts.layout_rich(&content, &style, None)?;
    assert!(fonts.layout(source, &style, None)?.span_boxes().is_empty());
    assert_eq!(natural.span_boxes().len(), 1);
    let rect = natural.span_boxes()[0].rect;
    close(rect.edges()[0], prefix);
    close(rect.edges()[2], natural.size().width());
    let wrapped = natural.rewrap(Some(prefix + word + 1.0))?;
    assert_eq!(wrapped.span_boxes().len(), 2);
    let first = wrapped.span_boxes()[0].rect;
    let last = wrapped.span_boxes()[1].rect;
    close(first.edges()[0], prefix);
    assert!(first.size().width() >= word - 1e-4);
    close(last.edges()[0], 0.0);
    close(last.size().width(), word);
    assert!(first.edges()[1] >= 0.0 && first.edges()[3] <= last.edges()[1] + 1e-4);
    assert!(last.edges()[3] <= wrapped.size().height() + 1e-4);
    for b in wrapped.span_boxes() {
        assert_eq!(b.background, span.style.background);
        assert_eq!(b.border_color, span.style.border_color);
        assert_eq!(b.border_width, span.style.border_width);
        assert_eq!(b.corner_radii, span.style.corner_radii);
        assert!(b.rect.size().height() > 0.0);
    }
    Ok(())
}

#[test]
fn span_padding_reserves_both_edges_and_wraps_when_the_capsule_cannot_fit() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let span = |range| TextSpan {
        range,
        style: TextSpanStyle {
            horizontal_padding: 4.0,
            ..capsule()
        },
    };
    let source = "11 88 33";
    let plain = fonts.layout(source, &style, None)?;
    let padded = fonts.layout_rich(&RichText::new(source, vec![span(3..5)])?, &style, None)?;
    assert_eq!(padded.span_boxes().len(), 1);
    let word = fonts.layout("88", &style, None)?.size().width();
    close(padded.span_boxes()[0].rect.size().width(), word + 8.0);
    close(padded.size().width(), plain.size().width() + 8.0);
    // Whole-pixel padding leaves the glyph's subpixel phase unchanged.
    let original = fonts.glyph_images(&plain, Point::default(), 1.0)?;
    let shifted = fonts.glyph_images(&padded, Point::default(), 1.0)?;
    assert_eq!((original.len(), shifted.len()), (6, 6));
    for ((before, after), dx) in original
        .iter()
        .zip(shifted)
        .zip([0.0, 0.0, 4.0, 4.0, 8.0, 8.0])
    {
        close(after.rect.origin().x(), before.rect.origin().x() + dx);
    }
    let source = "11 88";
    let width = Some(fonts.layout(source, &style, None)?.size().width() + 1.0);
    let wrapped = fonts.layout_rich(&RichText::new(source, vec![span(3..5)])?, &style, width)?;
    assert_eq!(wrapped.line_count(), 2);
    let box_rect = wrapped.span_boxes()[0].rect;
    close(box_rect.origin().x(), 0.0);
    close(box_rect.size().width(), word + 8.0);
    assert!(box_rect.origin().y() > 0.0);
    Ok(())
}

#[test]
fn inline_boxes_at_start_and_middle_share_baseline_and_advance_following_text() -> Result<(), Error>
{
    let (mut fonts, style) = fixture()?;
    let content = RichText::plain("xx")
        .with_inline_boxes([reservation(40, 0, 13.0, 8.0), reservation(81, 1, 21.0, 9.0)])?;
    let layout = fonts.layout_rich(&content, &style, None)?;
    let letter = fonts.layout("x", &style, None)?.size().width();
    close(layout.size().width(), 13.0 + 21.0 + 2.0 * letter);
    let baseline = layout.first_baseline().unwrap();
    let boxes = layout.inline_boxes();
    assert_eq!(boxes.len(), 2);
    assert_eq!(boxes[0].id, 40);
    assert_eq!(
        boxes[0].rect,
        Rect::new(0.0, baseline - 8.0, 13.0, baseline)
    );
    assert_eq!(boxes[1].id, 81);
    let edge = 13.0 + letter;
    for (actual, expected) in
        boxes[1]
            .rect
            .edges()
            .into_iter()
            .zip([edge, baseline - 9.0, edge + 21.0, baseline])
    {
        close(actual, expected);
    }
    Ok(())
}

#[test]
fn inline_box_wraps_to_next_line_and_reappears_after_truncation() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let source = "Press  to run";
    let content = RichText::plain(source).with_inline_boxes([
        reservation(10, 0, 4.0, 5.0),
        reservation(99, "Press ".len(), 45.0, 12.0),
    ])?;
    let width = Some(52.0);
    let all = fonts.layout_rich(&content, &style, width)?;
    assert!(all.line_count() >= 2);
    let wrapped = &all.inline_boxes()[1];
    assert_eq!(wrapped.id, 99);
    close(wrapped.rect.origin().x(), 0.0);
    assert!(wrapped.rect.origin().y() >= all.first_baseline().unwrap());
    close(wrapped.rect.size().width(), 45.0);
    close(wrapped.rect.size().height(), 12.0);
    for overflow in [TextOverflow::Clip, TextOverflow::Ellipsis] {
        let clamped = fonts.layout_rich(
            &content,
            &TextStyle {
                max_lines: Some(1),
                overflow,
                ..style.clone()
            },
            width,
        )?;
        assert_eq!(clamped.line_count(), 1);
        assert_eq!(clamped.inline_boxes(), &all.inline_boxes()[..1]);
        let restored = clamped.rewrap(Some(320.0))?;
        assert_eq!(restored.inline_boxes().len(), 2);
        assert_eq!(restored.inline_boxes()[1].id, 99);
        close(
            restored.inline_boxes()[1].rect.edges()[3],
            restored.first_baseline().unwrap(),
        );
    }
    Ok(())
}

#[test]
fn rich_box_geometry_rejects_invalid_dimensions_and_utf8_offsets() {
    for value in [f64::NAN, f64::INFINITY, -0.25] {
        for style in [
            TextSpanStyle {
                border_width: value,
                ..Default::default()
            },
            TextSpanStyle {
                horizontal_padding: value,
                ..Default::default()
            },
        ] {
            assert!(RichText::new("a", vec![TextSpan { range: 0..1, style }]).is_err());
        }
        for b in [reservation(0, 0, value, 5.0), reservation(0, 0, 5.0, value)] {
            assert!(RichText::plain("é").with_inline_boxes([b]).is_err());
        }
    }
    for index in [1, 3] {
        assert!(
            RichText::plain("é")
                .with_inline_boxes([reservation(0, index, 0.0, 0.0)])
                .is_err()
        );
    }
    assert!(
        RichText::plain("é")
            .with_inline_boxes([reservation(0, 2, 0.0, 0.0)])
            .is_ok()
    );
}

#[test]
fn fontless_paragraph_reports_unshaped_inline_objects() -> Result<(), Error> {
    let mut fonts = TextSystem::without_system_fonts();
    let content = RichText::plain("").with_inline_boxes([reservation(8, 0, 14.0, 12.0)])?;
    let style = TextStyle {
        max_lines: Some(1),
        ..Default::default()
    };
    for width in [None, Some(20.0)] {
        assert_eq!(
            fonts
                .layout_rich(&content, &style, width)
                .map(|layout| layout.inline_boxes().to_vec()),
            Err(Error::MissingFont)
        );
    }
    Ok(())
}

#[test]
fn adjacent_boxes_at_source_end_keep_input_order_even_in_an_empty_paragraph() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    for source in ["", "é"] {
        let end = source.len();
        let source_width = fonts.layout(source, &style, None)?.size().width();
        let content = RichText::plain(source).with_inline_boxes([
            reservation(u64::MAX, end, 13.0, 10.0),
            reservation(27, end, 5.0, 18.0),
        ])?;
        let layout = fonts.layout_rich(&content, &style, None)?;
        assert_eq!(layout.inline_boxes().len(), 2);
        let first = layout.inline_boxes()[0];
        let second = layout.inline_boxes()[1];
        assert_eq!((first.id, second.id), (u64::MAX, 27));
        close(first.rect.origin().x(), source_width);
        close(second.rect.origin().x(), source_width + 13.0);
        close(first.rect.edges()[3], second.rect.edges()[3]);
        close(second.rect.edges()[2], layout.size().width());
        assert!(layout.size().height() >= 18.0);
    }
    Ok(())
}

#[test]
fn end_aligned_wrapped_span_reserves_both_edges_inside_each_line() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let font = TextStyle {
        align: TextAlign::End,
        ..style
    };
    let content = RichText::new(
        "oo oo",
        vec![TextSpan {
            range: 0..5,
            style: TextSpanStyle {
                horizontal_padding: 4.0,
                ..capsule()
            },
        }],
    )?;
    let word = fonts.layout("oo", &font, None)?.size().width();
    let width = (word + 13.0).ceil();
    let wrapped = fonts.layout_rich(&content, &font, Some(width))?;
    assert_eq!(wrapped.span_boxes().len(), 2);
    for fragment in wrapped.span_boxes() {
        close(fragment.rect.edges()[0], width - word - 8.0);
        close(fragment.rect.edges()[2], width);
    }
    let glyphs = fonts.glyph_images(&wrapped, Point::default(), 1.0)?;
    assert_eq!(glyphs.len(), 4);
    for (fragment, line) in wrapped.span_boxes().iter().zip(glyphs.as_chunks::<2>().0) {
        let [left, top, right, bottom] = fragment.rect.edges();
        for glyph in line {
            let [x0, y0, x1, y1] = glyph.rect.edges();
            assert!(left + 2.0 <= x0 && x1 <= right - 2.0);
            assert!(top <= y0 && y1 <= bottom);
        }
    }
    Ok(())
}

#[test]
fn ellipsis_reserves_inherited_span_padding_and_rewrap_restores_the_full_capsule()
-> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let decorated = |source: &str| {
        RichText::new(
            source,
            vec![TextSpan {
                range: 0..source.len(),
                style: TextSpanStyle {
                    horizontal_padding: 3.0,
                    ..capsule()
                },
            }],
        )
    };
    let expected = fonts.layout_rich(&decorated("ABC…")?, &style, None)?;
    let content = decorated("ABCDEFGHIJK")?;
    let full = fonts.layout_rich(&content, &style, None)?;
    let truncated = fonts.layout_rich(
        &content,
        &TextStyle {
            overflow: TextOverflow::Ellipsis,
            ..style
        },
        Some(expected.size().width()),
    )?;
    assert_eq!(truncated.span_boxes(), expected.span_boxes());
    assert_eq!(
        fonts.glyph_images(&truncated, Point::default(), 1.0)?,
        fonts.glyph_images(&expected, Point::default(), 1.0)?
    );
    let restored = truncated.rewrap(Some(full.size().width() + 1.0))?;
    assert_eq!(restored.span_boxes(), full.span_boxes());
    Ok(())
}

#[test]
fn mixed_direction_padding_preserves_wrapped_visual_edges_and_terminal_blank_line()
-> Result<(), Error> {
    let (mut fonts, _) = fixture()?;
    fonts.register_font(include_bytes!("fonts/NotoSansArabic.ttf").to_vec())?;
    let style = TextStyle {
        family: Some("Noto Sans Arabic, Noto Sans".into()),
        ..Default::default()
    };
    let phrase = "مرحبا Go";
    let source = format!("{phrase} {phrase}\n");
    let natural = fonts.layout(phrase, &style, None)?.size().width();
    let width = (natural + 11.0).ceil();
    let content = RichText::new(
        source.as_str(),
        vec![TextSpan {
            range: 0..source.len() - 1,
            style: TextSpanStyle {
                horizontal_padding: 4.0,
                ..capsule()
            },
        }],
    )?;
    let wrapped = fonts.layout_rich(&content, &style, Some(width))?;
    assert_eq!(wrapped.line_count(), 3);
    let unpadded = fonts.layout(&source, &style, Some(width))?;
    assert_eq!(wrapped.size().height(), unpadded.size().height());
    assert_eq!(wrapped.span_boxes().len(), 2);
    for fragment in wrapped.span_boxes() {
        close(fragment.rect.edges()[0], width - natural - 8.0);
        close(fragment.rect.edges()[2], width);
    }
    let plain = fonts.layout(phrase, &style, Some(width))?;
    let original = fonts.glyph_images(&plain, Point::default(), 1.0)?;
    let shifted = fonts.glyph_images(&wrapped, Point::default(), 1.0)?;
    assert_eq!(shifted.len(), original.len() * 2);
    for line in shifted.chunks_exact(original.len()) {
        for (before, after) in original.iter().zip(line) {
            close(after.rect.origin().x(), before.rect.origin().x() - 4.0);
        }
    }
    Ok(())
}

#[test]
fn partially_styled_bidi_word_wraps_every_fragment_within_the_available_width() -> Result<(), Error>
{
    let (mut fonts, _) = fixture()?;
    fonts.register_font(include_bytes!("fonts/NotoSansArabic.ttf").to_vec())?;
    let style = TextStyle {
        family: Some("Noto Sans Arabic, Noto Sans".into()),
        ..Default::default()
    };
    let wrap = |system: &mut TextSystem, source: &str| {
        let content = RichText::new(
            source,
            vec![TextSpan {
                range: 0.."ab ع".len(),
                style: TextSpanStyle {
                    horizontal_padding: 8.0,
                    ..capsule()
                },
            }],
        )?;
        system.layout_rich(&content, &style, Some(65.0))
    };
    let source = "ab عع بب Z DD";
    let wrapped = wrap(&mut fonts, source)?;
    assert!(
        wrapped.size().width() <= 65.001,
        "wrapped width {:?}",
        wrapped.size()
    );
    let with_newline = wrap(&mut fonts, &format!("{source}\n"))?;
    assert_eq!(with_newline.line_count(), wrapped.line_count() + 1);
    assert_eq!(with_newline.span_boxes(), wrapped.span_boxes());
    assert_eq!(
        fonts.glyph_images(&with_newline, Point::default(), 1.0)?,
        fonts.glyph_images(&wrapped, Point::default(), 1.0)?
    );
    Ok(())
}

#[test]
fn selection_inline_boxes_and_padding_keep_original_source_offsets() -> Result<(), Error> {
    let (mut fonts, style) = fixture()?;
    let content = RichText::new(
        "AX",
        vec![TextSpan {
            range: 1..2,
            style: TextSpanStyle {
                horizontal_padding: 5.0,
                ..capsule()
            },
        }],
    )?
    .with_inline_boxes(vec![InlineBoxSpec {
        id: 1,
        index: 1,
        width: 24.0,
        height: 14.0,
        baseline: None,
    }])?;
    let layout = fonts.layout_rich(&content, &style, None)?;
    let [left, top, right, bottom] = layout.inline_boxes()[0].rect.edges();
    assert_eq!(
        layout.hit_test_point(Point::new(left.midpoint(right), top.midpoint(bottom))),
        1
    );
    let [start, _, end, _] = layout.selection_rects(1..2)[0].edges();
    close(start, right + 5.0);
    close(end, layout.size().width() - 5.0);
    assert_eq!(layout.word_range_at_point(Point::new(end - 0.1, 8.0)), 0..2);
    assert_eq!(layout.hit_test_point(Point::new(end - 0.1, 8.0)), 2);
    Ok(())
}
