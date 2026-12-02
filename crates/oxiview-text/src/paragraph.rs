//! Shapes source prefixes and their inherited typography into owned Parley layouts.

use super::{InlineBoxSpec, RichText, TextAlign, TextBrush, TextShaping, TextSpan, TextStyle};
use parley::{
    Alignment, AlignmentOptions, BaseDirection, FontContext, FontFamily, FontFeatures, FontStyle,
    FontWeight, Layout, LayoutContext, LineHeight, OverflowWrap, RangedBuilder, StyleProperty,
};

#[derive(Clone, Copy)]
pub(super) enum ParagraphSource<'a> {
    Plain(&'a str),
    Editable(&'a str),
    Rich(&'a RichText),
}

impl<'a> ParagraphSource<'a> {
    pub(super) fn parts(self) -> (&'a str, &'a [TextSpan]) {
        match self {
            Self::Plain(text) | Self::Editable(text) => (text, &[]),
            Self::Rich(text) => (text.as_str(), text.spans()),
        }
    }

    pub(super) fn rich(self) -> Option<&'a RichText> {
        match self {
            Self::Rich(text) => Some(text),
            _ => None,
        }
    }

    pub(super) fn owned(self) -> RichText {
        match self {
            Self::Plain(text) | Self::Editable(text) => RichText::plain(text),
            Self::Rich(text) => text.clone(),
        }
    }
}

pub(super) struct Paragraph<'a> {
    pub(super) text: &'a str,
    pub(super) spans: &'a [TextSpan],
    pub(super) boxes: &'a [InlineBoxSpec],
    pub(super) prefix_len: usize,
    pub(super) style: &'a TextStyle,
    pub(super) shaping: TextShaping,
    pub(super) direction: BaseDirection,
    pub(super) overflow_wrap: parley::OverflowWrap,
}

impl Paragraph<'_> {
    pub(super) fn shape(
        &self,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<TextBrush>,
    ) -> Layout<TextBrush> {
        let style = self.style;
        let shaping = self.shaping;
        let mut builder = layouts.ranged_builder(fonts, self.text, 1.0, false);
        builder.set_base_direction(self.direction);
        if self.overflow_wrap != OverflowWrap::Normal {
            builder.push_default(StyleProperty::OverflowWrap(self.overflow_wrap));
        }
        builder.push_default(StyleProperty::FontSize(style.font_size as f32));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(
            style.weight,
        ))));
        let families = style.font_families();
        builder.push_default(StyleProperty::FontFamily(FontFamily::from(
            families.as_ref(),
        )));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            style.line_height as f32,
        )));
        builder.push_default(StyleProperty::Brush(TextBrush {
            color: style.color,
            ..TextBrush::default()
        }));
        let tracking = if shaping.tracking != 0.0 {
            shaping.tracking
        } else {
            style.tracking
        };
        if tracking != 0.0 {
            builder.push_default(StyleProperty::LetterSpacing(tracking as f32));
        }
        if style.tabular_nums || shaping.tabular_nums {
            builder.push_default(StyleProperty::FontFeatures(FontFeatures::from("\"tnum\"")));
        }
        self.apply_spans(&mut builder);
        for spec in self.boxes.iter().take_while(|b| b.index < self.prefix_len) {
            builder.push_inline_box(parley::InlineBox {
                id: spec.id,
                kind: parley::InlineBoxKind::InFlow,
                index: spec.index,
                width: spec.width as f32,
                height: spec.height as f32,
                baseline: None,
                vertical_align: parley::VerticalAlign::BASELINE,
            });
        }
        let mut layout: Layout<TextBrush> = builder.build(self.text);
        layout.set_alignment(
            match style.align {
                TextAlign::Start => Alignment::Start,
                TextAlign::Center => Alignment::Center,
                TextAlign::End => Alignment::End,
            },
            AlignmentOptions::default(),
        );
        layout
    }
    fn apply_spans(&self, builder: &mut RangedBuilder<'_, TextBrush>) {
        for (index, span) in self.spans.iter().enumerate() {
            let start = span.range.start;
            let end = if span.range.contains(&self.prefix_len.saturating_sub(1)) {
                self.text.len()
            } else {
                span.range.end.min(self.prefix_len)
            };
            if start >= end {
                break;
            }
            let range = start..end;
            let style = &span.style;
            if let Some(family) = &style.family {
                builder.push(
                    StyleProperty::FontFamily(FontFamily::from(family.as_str())),
                    range.clone(),
                );
            }
            if let Some(size) = style.font_size {
                builder.push(StyleProperty::FontSize(size as f32), range.clone());
            }
            if let Some(weight) = style.weight {
                builder.push(
                    StyleProperty::FontWeight(FontWeight::new(f32::from(weight))),
                    range.clone(),
                );
            }
            if style.has_box() || style.color.is_some() {
                let box_id = if style.has_box() {
                    (index + 1) as u16
                } else {
                    0
                };
                builder.push(
                    StyleProperty::Brush(TextBrush {
                        color: style.color.unwrap_or(self.style.color),
                        span: box_id,
                        padding: style.horizontal_padding as f32,
                    }),
                    range.clone(),
                );
            }
            if style.italic {
                builder.push(StyleProperty::FontStyle(FontStyle::Italic), range.clone());
            }
            if style.underline {
                builder.push(StyleProperty::Underline(true), range.clone());
            }
            if style.strikethrough {
                builder.push(StyleProperty::Strikethrough(true), range.clone());
            }
            if let Some(spacing) = style.letter_spacing {
                builder.push(StyleProperty::LetterSpacing(spacing as f32), range.clone());
            }
            if let Some(spacing) = style.word_spacing {
                builder.push(StyleProperty::WordSpacing(spacing as f32), range.clone());
            }
            if let Some(height) = style.line_height {
                builder.push(
                    StyleProperty::LineHeight(LineHeight::FontSizeRelative(height as f32)),
                    range.clone(),
                );
            }
        }
    }
}
