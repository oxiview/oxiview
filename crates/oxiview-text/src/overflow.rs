//! Limits visible lines and reshapes grapheme-safe prefixes when a marker is needed.

use super::{
    Error, Paragraph, ParagraphSource, RichText, TextBrush, TextLayout, TextOverflow, TextShaping,
    TextSpan, TextStyle, TextSystem, edit, valid_width,
};
use parley::{BaseDirection, Cluster, FontContext, Layout, LayoutContext};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(super) enum Reflow {
    Clip(Option<usize>, Option<RichText>),
    Ellipsis(Arc<EllipsisSource>),
}

/// Cached shaper used by standalone layouts after their creating text system is dropped.
pub(super) struct ReflowContext {
    fonts: FontContext,
    layouts: LayoutContext<TextBrush>,
}

/// Rewrapping can expose previously hidden glyphs. Keep the complete shape and
/// original spans, sharing one shaping context per registration epoch.
pub(super) struct EllipsisSource {
    original: Arc<Layout<TextBrush>>,
    context: Arc<Mutex<ReflowContext>>,
    source: RichText,
    style: TextStyle,
    shaping: TextShaping,
}

impl TextSystem {
    pub(super) fn layout_paragraph(
        &mut self,
        source: ParagraphSource<'_>,
        style: &TextStyle,
        shaping: TextShaping,
        max_width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        if style.max_lines == Some(0) {
            return Err(Error::InvalidLineLimit);
        }
        if !style.valid() || !(shaping.tracking as f32).is_finite() || !valid_width(max_width) {
            return Err(Error::InvalidInput);
        }
        let expanded = source.rich().and_then(RichText::with_object_characters);
        let source = expanded.as_ref().map_or(source, ParagraphSource::Rich);
        let (text, spans) = source.parts();
        let boxes = source.rich().map_or(&[][..], RichText::inline_boxes);
        let _span = tracing::debug_span!("text.shape", bytes = text.len()).entered();
        let ellipsis = !matches!(source, ParagraphSource::Editable(_))
            && style.overflow == TextOverflow::Ellipsis;
        let mut layout = Paragraph {
            text,
            spans,
            boxes,
            prefix_len: text.len(),
            style,
            shaping,
            direction: BaseDirection::Auto,
            overflow_wrap: wrap_mode(ellipsis, style.max_lines),
        }
        .shape(&mut self.fonts, &mut self.layouts);
        let limit = match source {
            ParagraphSource::Editable(_) => None,
            _ => style.max_lines,
        };
        // One lookahead line detects hidden content and bounds the candidate
        // range without measuring or positioning the entire tail.
        let break_limit = if ellipsis {
            Some(limit.unwrap_or(1).saturating_add(1))
        } else {
            limit
        };
        break_lines(&mut layout, text, max_width, break_limit);
        let layout = Arc::new(layout);
        let box_spans = source
            .rich()
            .filter(|rich| rich.spans().iter().any(|s| s.style.has_box()))
            .cloned();
        let mut result =
            TextLayout::from_layout(Arc::clone(&layout), Reflow::Clip(limit, box_spans))?;
        if result.glyph_count() == 0 {
            let end = if break_limit.is_some() && max_width.is_some() {
                layout
                    .lines()
                    .next_back()
                    .map_or(text.len(), |line| line.text_range().end)
            } else {
                text.len()
            };
            // Fontless shaping can also discard object clusters. Only reservations
            // in the displayed prefix need a corresponding positioned box.
            if boxes.partition_point(|spec| spec.index < end) != result.inline_boxes().len()
                || text
                    .get(..end)
                    .unwrap_or(text)
                    .char_indices()
                    .any(|(index, ch)| {
                        !ch.is_whitespace()
                            && boxes.binary_search_by_key(&index, |b| b.index).is_err()
                    })
            {
                return Err(Error::MissingFont);
            }
        }
        if ellipsis {
            let context = self.reflow_context.get_or_insert_with(|| {
                Arc::new(Mutex::new(ReflowContext {
                    fonts: self.fonts.clone(),
                    layouts: LayoutContext::new(),
                }))
            });
            let paragraph = Arc::new(EllipsisSource {
                original: Arc::clone(&layout),
                context: Arc::clone(context),
                source: source.owned(),
                style: style.clone(),
                shaping,
            });
            if let Some(width) = max_width
                && let Some(line) = paragraph.overflow_line(&layout, width)
            {
                let visible =
                    paragraph.truncate(&layout, line, width, &mut self.fonts, &mut self.layouts)?;
                return TextLayout::from_layout(visible, Reflow::Ellipsis(paragraph));
            }
            result.reflow = Reflow::Ellipsis(paragraph);
        }
        Ok(result)
    }
}

impl Reflow {
    pub(super) fn box_spans(&self) -> &[TextSpan] {
        match self {
            Self::Clip(_, rich) => rich.as_ref().map_or(&[], RichText::spans),
            Self::Ellipsis(source) => source.source.spans(),
        }
    }

    pub(super) fn rewrap(
        &self,
        displayed: &Layout<TextBrush>,
        width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        let layout = match self {
            Self::Clip(limit, rich) => {
                let mut layout = displayed.clone();
                break_lines(
                    &mut layout,
                    rich.as_ref().map_or("", RichText::as_str),
                    width,
                    *limit,
                );
                Arc::new(layout)
            }
            Self::Ellipsis(source) => {
                let mut layout = (*source.original).clone();
                break_lines(
                    &mut layout,
                    source.source.as_str(),
                    width,
                    Some(source.style.max_lines.unwrap_or(1).saturating_add(1)),
                );
                let layout = Arc::new(layout);
                if let Some(width) = width
                    && let Some(line) = source.overflow_line(&layout, width)
                {
                    let mut context = source
                        .context
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    let ReflowContext { fonts, layouts } = &mut *context;
                    source.truncate(&layout, line, width, fonts, layouts)?
                } else {
                    layout
                }
            }
        };
        TextLayout::from_layout(layout, self.clone())
    }
}

fn break_lines(
    layout: &mut Layout<TextBrush>,
    text: &str,
    width: Option<f64>,
    limit: Option<usize>,
) {
    if layout
        .styles()
        .iter()
        .any(|style| style.brush.padding > 0.0)
    {
        super::padding::break_lines(layout, text, width, limit);
        return;
    }
    if let (Some(limit), Some(width)) = (limit, width) {
        let mut breaker = layout.break_lines();
        breaker.state_mut().set_layout_max_advance(width as f32);
        breaker.state_mut().set_line_max_advance(width as f32);
        // Text paragraphs contain no out-of-flow boxes, so each yield commits a line.
        for _ in 0..limit {
            if breaker.break_next().is_none() {
                break;
            }
        }
        breaker.finish();
    } else {
        layout.break_all_lines(width.map(|w| w as f32));
    }
}

impl EllipsisSource {
    fn overflow_line(&self, layout: &Layout<TextBrush>, width: f64) -> Option<usize> {
        let limit = self.style.max_lines.unwrap_or(1);
        if layout.len() <= limit && f64::from(layout.width()) <= width {
            return None;
        }
        layout
            .lines()
            .take(limit)
            .position(|line| {
                let metrics = line.metrics();
                f64::from(metrics.inline_min_coord + metrics.advance - metrics.hanging_advance)
                    > width
            })
            .or_else(|| limit.checked_sub(1))
    }

    fn truncate(
        &self,
        layout: &Layout<TextBrush>,
        line_index: usize,
        width: f64,
        fonts: &mut FontContext,
        layouts: &mut LayoutContext<TextBrush>,
    ) -> Result<Arc<Layout<TextBrush>>, Error> {
        let boundaries = self.boundaries(layout, line_index)?;
        let mut search = PrefixSearch {
            source: self,
            fonts,
            layouts,
            width,
            limit: line_index + 1,
            buffer: String::new(),
        };
        // Marker size can drop abruptly across a rich span boundary. Search
        // style runs from the longest prefix back so such a fit is retained.
        for run in boundaries
            .chunk_by(|a, b| self.marker_span(*a) == self.marker_span(*b))
            .rev()
        {
            if let Some(result) = search.longest_fit(run) {
                return Ok(Arc::new(result));
            }
        }
        // Even the marker is too wide. Earlier lines already fit unmodified.
        let mut clipped = layout.clone();
        break_lines(
            &mut clipped,
            self.source.as_str(),
            Some(width),
            Some(line_index),
        );
        Ok(Arc::new(clipped))
    }

    fn boundaries(&self, layout: &Layout<TextBrush>, index: usize) -> Result<Vec<usize>, Error> {
        let line = layout.get(index).ok_or(Error::InvalidInput)?;
        let range = line.text_range();
        // A partially retained word from the following soft-wrapped line may
        // still fit before the marker. A hard break always ends the search.
        let end = layout
            .get(index + 1)
            .map_or(range.end, |next| next.text_range().end);
        let text = self.source.as_str();
        let tail = text.get(range.start..end).ok_or(Error::InvalidInput)?;
        let length = edit::paragraph_ranges(tail)
            .next()
            .map_or(0, |(r, _)| r.end);
        let end = range.start + length;
        Ok(edit::grapheme_boundaries(text)
            .take_while(|&b| b <= end && b < text.len())
            .filter(|&b| b >= range.start)
            .collect())
    }

    fn marker_span(&self, end: usize) -> Option<usize> {
        let offset = end.saturating_sub(1);
        let spans = self.source.spans();
        let idx = spans.partition_point(|s| s.range.end <= offset);
        spans
            .get(idx)
            .filter(|s| s.range.contains(&offset))
            .map(|_| idx)
    }
}

struct PrefixSearch<'a> {
    source: &'a EllipsisSource,
    fonts: &'a mut FontContext,
    layouts: &'a mut LayoutContext<TextBrush>,
    width: f64,
    limit: usize,
    buffer: String,
}

impl PrefixSearch<'_> {
    fn longest_fit(&mut self, boundaries: &[usize]) -> Option<Layout<TextBrush>> {
        let mut range = 0..boundaries.len();
        let mut best = None;
        while !range.is_empty() {
            let mid = range.start.midpoint(range.end);
            let end = *boundaries.get(mid)?;
            let mut candidate = self.candidate(end, "…")?;
            // Missing glyphs elsewhere in the source (e.g. an unavailable
            // emoji) do not affect which marker the resolved font can draw.
            if Cluster::from_byte_index(&candidate, end)
                .is_none_or(|c| c.glyphs().all(|g| g.id == 0))
            {
                candidate = self.candidate(end, "...")?;
            }
            let marker_on_last_line = candidate
                .lines()
                .next_back()
                .is_some_and(|line| line.text_range().contains(&end));
            if candidate.len() <= self.limit
                && f64::from(candidate.width()) <= self.width
                && marker_on_last_line
            {
                best = Some(candidate);
                range.start = mid + 1;
            } else {
                range.end = mid;
            }
        }
        best
    }

    fn candidate(&mut self, end: usize, marker: &str) -> Option<Layout<TextBrush>> {
        let prefix = self.source.source.as_str().get(..end)?;
        self.buffer.clear();
        self.buffer.push_str(prefix);
        self.buffer.push_str(marker);
        let mut layout = Paragraph {
            text: &self.buffer,
            spans: self.source.source.spans(),
            boxes: self.source.source.inline_boxes(),
            prefix_len: end,
            style: &self.source.style,
            shaping: self.source.shaping,
            overflow_wrap: wrap_mode(true, self.source.style.max_lines),
            direction: if self.source.original.is_rtl() {
                BaseDirection::Rtl
            } else {
                BaseDirection::Ltr
            },
        }
        .shape(self.fonts, self.layouts);
        break_lines(&mut layout, &self.buffer, Some(self.width), None);
        Some(layout)
    }
}

fn wrap_mode(ellipsis: bool, limit: Option<usize>) -> parley::OverflowWrap {
    if ellipsis && limit.is_some_and(|lines| lines > 1) {
        parley::OverflowWrap::BreakWord
    } else {
        parley::OverflowWrap::Normal
    }
}
