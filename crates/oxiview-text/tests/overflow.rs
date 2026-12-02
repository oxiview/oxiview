//! Visible line geometry and glyphs under inline overflow, using registered fonts only.

use oxiview_base::{Affine, Color, Point};
use oxiview_text::{
    Caret, Error, RichText, TextAlign, TextLayout, TextOverflow, TextSpan, TextSpanStyle,
    TextStyle, TextSystem,
};

const CJK: &[u8] =
    include_bytes!("../../../examples/markdown-editor-oxi/tests/fonts/EditingFixture.otf");
const CODE: &[u8] =
    include_bytes!("../../../examples/markdown-editor-oxi/tests/fonts/CodeFixture.ttf");

fn fonts() -> Result<TextSystem, Error> {
    let mut system = TextSystem::without_system_fonts();
    for bytes in [
        include_bytes!("fonts/NotoSans.ttf").as_slice(),
        include_bytes!("fonts/NotoSansArabic.ttf").as_slice(),
        include_bytes!("fonts/OxiviewBitmapFixture.ttf").as_slice(),
        CJK,
    ] {
        system.register_font(bytes.to_vec())?;
    }
    system.with_vector_threshold(0.0)
}

fn style() -> TextStyle {
    TextStyle {
        family: Some(
            "Noto Sans, Noto Sans Arabic, Oxiview Editing Fixture, Oxiview Bitmap Fixture".into(),
        ),
        ..Default::default()
    }
}

fn ellipsis() -> TextStyle {
    TextStyle {
        overflow: TextOverflow::Ellipsis,
        ..style()
    }
}

fn assert_same_layout(
    system: &mut TextSystem,
    actual: &TextLayout,
    expected: &TextLayout,
) -> Result<(), Error> {
    assert_eq!(actual.line_count(), expected.line_count());
    assert_eq!(actual.size(), expected.size());
    assert_eq!(actual.first_baseline(), expected.first_baseline());
    assert_eq!(actual.missing_glyph_count(), 0);
    assert_eq!(
        system.glyph_draws(actual, Point::default(), Affine::IDENTITY)?,
        system.glyph_draws(expected, Point::default(), Affine::IDENTITY)?
    );
    Ok(())
}

#[test]
fn ellipsis_narrow_and_exact_fit_preserve_logical_prefix_and_visual_order() -> Result<(), Error> {
    let mut system = fonts()?;
    for (source, visible) in [
        ("ABCDEFGHIJ", "ABC…"),
        ("山间书屋山间书屋", "山间…"),
        ("مرحبابالعالم", "مرح…"),
        ("A🐍\u{200d}🐍BCD", "A🐍\u{200d}🐍…"),
    ] {
        let width = system.layout(visible, &style(), None)?.size().width();
        let expected = system.layout(visible, &style(), Some(width))?;
        assert_eq!(expected.line_count(), 1);
        let actual = system.layout(source, &ellipsis(), Some(width))?;
        assert_same_layout(&mut system, &actual, &expected)?;
        assert!(actual.size().width() <= width);

        let natural_width = system.layout(source, &style(), None)?.size().width();
        let width = Some(natural_width);
        let actual = system.layout(source, &ellipsis(), width)?;
        let expected = system.layout(source, &style(), width)?;
        assert_same_layout(&mut system, &actual, &expected)?;
    }
    Ok(())
}

#[test]
fn ellipsis_partial_emoji_cluster_fits_only_the_preceding_text() -> Result<(), Error> {
    let mut system = fonts()?;
    // One of the two pictographs in the ZWJ sequence would fit beside the marker.
    let width = system.layout("A🐍…", &style(), None)?.size().width();
    let expected = system.layout("A…", &style(), Some(width))?;
    let actual = system.layout("A🐍\u{200d}🐍BCD", &ellipsis(), Some(width))?;
    assert_same_layout(&mut system, &actual, &expected)
}

#[test]
fn ellipsis_missing_marker_uses_three_periods() -> Result<(), Error> {
    let mut system = TextSystem::without_system_fonts().with_vector_threshold(0.0)?;
    system.register_font(CODE.to_vec())?;
    let style = TextStyle {
        family: Some("Oxiview Code Fixture".into()),
        ..TextStyle::default()
    };
    assert!(system.layout("…", &style, None)?.missing_glyph_count() > 0);
    let width = system.layout("ABC...", &style, None)?.size().width();
    let expected = system.layout("ABC...", &style, Some(width))?;
    let actual = system.layout(
        "ABCDEFGHIJ",
        &TextStyle {
            overflow: TextOverflow::Ellipsis,
            ..style
        },
        Some(width),
    )?;
    assert_same_layout(&mut system, &actual, &expected)
}

#[test]
fn ellipsis_submarker_width_draws_nothing_and_zero_lines_is_invalid() -> Result<(), Error> {
    let mut system = fonts()?;
    let marker = system.layout("…", &style(), None)?.size().width();
    for width in [0.0, marker / 2.0] {
        let layout = system.layout("山间书屋", &ellipsis(), Some(width))?;
        assert!(layout.size().width() <= width);
        assert!(
            system
                .glyph_draws(&layout, Point::default(), Affine::IDENTITY)?
                .is_empty()
        );
    }
    for width in [None, Some(32.0)] {
        let invalid = TextStyle {
            max_lines: Some(0),
            ..style()
        };
        assert!(matches!(
            system.layout("A", &invalid, width),
            Err(Error::InvalidLineLimit)
        ));
    }
    Ok(())
}

#[test]
fn line_limit_three_hard_lines_measures_and_paints_only_two() -> Result<(), Error> {
    let mut system = fonts()?;
    let source = "one\ntwo\nthree";
    let width = Some(120.0);
    assert_eq!(system.layout(source, &style(), width)?.line_count(), 3);
    for (overflow, visible) in [
        (TextOverflow::Clip, "one\ntwo"),
        (TextOverflow::Ellipsis, "one\ntwo…"),
    ] {
        let expected = system.layout(visible, &style(), width)?;
        assert_eq!(expected.line_count(), 2);
        let actual = system.layout(
            source,
            &TextStyle {
                overflow,
                max_lines: Some(2),
                ..style()
            },
            width,
        )?;
        assert_same_layout(&mut system, &actual, &expected)?;
    }
    Ok(())
}

#[test]
fn line_limit_overwide_word_uses_available_lines_before_marker() -> Result<(), Error> {
    let mut system = fonts()?;
    let width = system.layout("WWW…", &style(), None)?.size().width();
    let source = "WWWWWWWWWW\nok\ntail";
    let available = system.layout(source, &style(), Some(width))?;
    assert!(available.size().width() > width);
    let expected = system.layout("WWW\nWWW…", &style(), Some(width))?;
    let actual = system.layout(
        source,
        &TextStyle {
            max_lines: Some(2),
            ..ellipsis()
        },
        Some(width),
    )?;
    assert_eq!(actual.line_count(), 2);
    assert!(actual.size().width() <= width);
    assert_eq!(actual.size(), expected.size());
    assert_eq!(
        system.glyph_images(&actual, Point::default(), 1.0)?,
        system.glyph_images(&expected, Point::default(), 1.0)?
    );
    Ok(())
}

#[test]
fn line_limit_three_wrapped_lines_appends_marker_on_second_line() -> Result<(), Error> {
    let mut system = fonts()?;
    let width = system.layout("BB…", &style(), None)?.size().width();
    let source = "AA BB CC";
    assert_eq!(
        system.layout(source, &style(), Some(width))?.line_count(),
        3
    );
    let expected = system.layout("AA\nBB…", &style(), Some(width))?;
    let actual = system.layout(
        source,
        &TextStyle {
            max_lines: Some(2),
            ..ellipsis()
        },
        Some(width),
    )?;
    assert_eq!(actual.line_count(), 2);
    assert_eq!(actual.size(), expected.size());
    // A soft break can retain a space with advance but no visible ink.
    assert_eq!(
        system.glyph_images(&actual, Point::default(), 1.0)?,
        system.glyph_images(&expected, Point::default(), 1.0)?
    );
    Ok(())
}

#[test]
fn rich_ellipsis_keeps_prefix_styles_and_rewrap_restores_hidden_content() -> Result<(), Error> {
    let mut system = fonts()?;
    let red = TextSpanStyle {
        color: Some(Color::from_rgba8(190, 32, 68, 255)),
        ..Default::default()
    };
    let bold = TextSpanStyle {
        weight: Some(800),
        font_size: Some(22.0),
        color: Some(Color::from_rgba8(20, 74, 180, 255)),
        ..Default::default()
    };
    let rich = |text: &str| {
        RichText::new(
            text,
            vec![
                TextSpan {
                    range: 0..1,
                    style: red.clone(),
                },
                TextSpan {
                    range: 1..text.len(),
                    style: bold.clone(),
                },
            ],
        )
    };
    let source = rich("ABCDEFGHIJK")?;
    let visible = rich("ABC…")?;
    let narrow = Some(system.layout_rich(&visible, &style(), None)?.size().width());
    let expected = system.layout_rich(&visible, &style(), narrow)?;
    let truncated = system.layout_rich(&source, &ellipsis(), narrow)?;
    assert_same_layout(&mut system, &truncated, &expected)?;

    let wide = Some(400.0);
    let restored = truncated.rewrap(wide)?;
    let full = system.layout_rich(&source, &style(), wide)?;
    assert_same_layout(&mut system, &restored, &full)?;
    assert_same_layout(&mut system, &restored.rewrap(narrow)?, &expected)
}

#[test]
fn rich_ellipsis_smaller_marker_after_large_span_keeps_longest_prefix() -> Result<(), Error> {
    let mut system = fonts()?;
    let giant = TextSpan {
        range: 0..6,
        style: TextSpanStyle {
            font_size: Some(100.0),
            ..Default::default()
        },
    };
    let style = TextStyle {
        font_size: 8.0,
        ..style()
    };
    let visible = RichText::new("iiiiiia…", vec![giant.clone()])?;
    let width = Some(system.layout_rich(&visible, &style, None)?.size().width());
    let expected = system.layout_rich(&visible, &style, width)?;
    // Taking fewer letters can make the result wider when the marker inherits the large font.
    let shorter = RichText::new(
        "iiiii…",
        vec![TextSpan {
            range: 0.."iiiii…".len(),
            ..giant.clone()
        }],
    )?;
    assert!(system.layout_rich(&shorter, &style, None)?.size().width() > expected.size().width());
    let source = RichText::new("iiiiiiaWWWWW", vec![giant])?;
    let actual = system.layout_rich(
        &source,
        &TextStyle {
            overflow: TextOverflow::Ellipsis,
            ..style
        },
        width,
    )?;
    assert_same_layout(&mut system, &actual, &expected)
}

#[test]
fn ellipsis_marker_only_keeps_original_rtl_start_alignment() -> Result<(), Error> {
    let mut system = fonts()?;
    let arabic = TextStyle {
        family: Some("Noto Sans Arabic".into()),
        ..style()
    };
    let marker_width = system.layout("…", &arabic, None)?.size().width();
    let width = Some(marker_width + 3.0);
    let expected = system.layout(
        "…",
        &TextStyle {
            align: TextAlign::End,
            ..arabic.clone()
        },
        width,
    )?;
    let actual = system.layout(
        "مرحبابالعالم",
        &TextStyle {
            overflow: TextOverflow::Ellipsis,
            ..arabic
        },
        width,
    )?;
    assert_same_layout(&mut system, &actual, &expected)
}

#[test]
fn editable_labels_with_overflow_style_keep_all_caret_positions() -> Result<(), Error> {
    let mut system = fonts()?;
    let source = "AA BB CC DD";
    let width = Some(24.0);
    let plain = system.layout_editable(source, &style(), width)?;
    assert!(plain.line_count() > 1);
    let styled = system.layout_editable(
        source,
        &TextStyle {
            max_lines: Some(1),
            ..ellipsis()
        },
        width,
    )?;
    assert_eq!(styled.line_count(), plain.line_count());
    assert_eq!(styled.size(), plain.size());
    for offset in 0..=source.len() {
        let caret = Caret::new(offset);
        assert_eq!(styled.caret_rect(caret), plain.caret_rect(caret));
    }
    Ok(())
}

#[test]
fn ellipsis_fontless_nonempty_source_reports_missing_font() {
    let mut system = TextSystem::without_system_fonts();
    for width in [0.0, 32.0] {
        assert!(matches!(
            system.layout("ABCDEFGHIJ", &ellipsis(), Some(width)),
            Err(Error::MissingFont)
        ));
    }
}

#[test]
fn line_limit_fallback_periods_too_wide_stay_off_both_lines() -> Result<(), Error> {
    let mut system = TextSystem::without_system_fonts().with_vector_threshold(0.0)?;
    system.register_font(CODE.to_vec())?;
    let style = TextStyle {
        family: Some("Oxiview Code Fixture".into()),
        ..TextStyle::default()
    };
    let width = Some(system.layout("..", &style, None)?.size().width());
    // The larger second glyph forces a break after A. A partial marker would
    // appear to fit as "A." on the first line and ".." on the second.
    let source = RichText::new(
        "ABCD",
        vec![TextSpan {
            range: 1..2,
            style: TextSpanStyle {
                font_size: Some(25.0),
                ..Default::default()
            },
        }],
    )?;
    let expected = system.layout("A", &style, width)?;
    let actual = system.layout_rich(
        &source,
        &TextStyle {
            max_lines: Some(2),
            overflow: TextOverflow::Ellipsis,
            ..style
        },
        width,
    )?;
    assert_eq!(
        system.glyph_draws(&actual, Point::default(), Affine::IDENTITY)?,
        system.glyph_draws(&expected, Point::default(), Affine::IDENTITY)?
    );
    Ok(())
}

#[test]
fn ellipsis_selection_maps_marker_to_source_prefix_and_restores_after_rewrap() -> Result<(), Error>
{
    let mut system = fonts()?;
    let source = "A🐍\u{200d}🐍BCD";
    let width = system.layout("A🐍…", &style(), None)?.size().width();
    let short = system.layout(source, &ellipsis(), Some(width))?;
    assert_eq!(short.hit_test_point(Point::new(width, 1.0)), 1);
    assert_eq!(short.word_range_at(usize::MAX), 0..1);
    assert!(short.selection_rects(1..usize::MAX).is_empty());
    let restored = short.rewrap(None)?;
    assert_eq!(
        restored.hit_test_point(Point::new(restored.size().width() + 1.0, 1.0)),
        source.len()
    );
    assert_eq!(restored.word_range_at(2), 1.."A🐍\u{200d}🐍".len());

    let none = short.rewrap(Some(0.0))?;
    assert_eq!(none.hit_test_point(Point::default()), 0);
    assert!(none.word_range_at(usize::MAX).is_empty());
    assert!(none.selection_rects(0..usize::MAX).is_empty());
    Ok(())
}

#[test]
fn selection_mixed_direction_range_has_two_separate_visual_fragments() -> Result<(), Error> {
    let mut system = fonts()?;
    let source = "abc مرحبا xyz";
    let layout = system.layout(source, &style(), None)?;
    let range = 2.."abc مر".len();
    let rects = layout.selection_rects(range);
    assert_eq!(rects.len(), 2);
    assert!(rects[0].edges()[2] < rects[1].edges()[0]);
    let [x0, y0, x1, y1] = rects[1].edges();
    assert_eq!(
        layout.hit_test_point(Point::new(x0 + 0.1, y0.midpoint(y1))),
        "abc مر".len()
    );
    assert_eq!(
        layout.hit_test_point(Point::new(x1 - 0.1, y0.midpoint(y1))),
        "abc ".len()
    );
    Ok(())
}

#[test]
fn selection_split_font_grapheme_has_only_its_two_outer_hit_targets() -> Result<(), Error> {
    let mut system = fonts()?;
    let source = "🐍\u{200d}🐍";
    let rich = RichText::new(
        source,
        vec![TextSpan {
            range: "🐍\u{200d}".len()..source.len(),
            style: TextSpanStyle {
                font_size: Some(26.0),
                ..TextSpanStyle::default()
            },
        }],
    )?;
    let layout = system.layout_rich(&rich, &style(), None)?;
    let w = layout.size().width();
    for step in 1..100 {
        let x = w * f64::from(step) / 100.0;
        assert_eq!(
            layout.hit_test_point(Point::new(x, 2.0)),
            if step <= 50 { 0 } else { source.len() },
            "step {step}"
        );
    }
    Ok(())
}
