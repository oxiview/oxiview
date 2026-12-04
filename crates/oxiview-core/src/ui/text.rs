//! Retained text nodes, measurement, and drawing for the UI tree.

mod ink;
mod inlines;
mod selection;
use ink::{CenterRequest, InkCenter, align_single_line_ink};
pub(in crate::ui) use ink::{IDENTITY_LINEAR, TextScale, TextTransformKey};
pub use inlines::{InlineView, rich_text_inlines};
use selection::TextSelection;

use super::{NodeId, NodeMeasure, UiError, UiTree, View, node};
use oxiview_base::{Affine, Color, CornerRadii, Point, Rect, Size};
use oxiview_layout::{AvailableSpace, Dimensions, LayoutBox};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_scene::{Brush, FillRule, Primitive};
use oxiview_text::{
    GlyphDraw, RichText, TextDecorationKind, TextLayout, TextOverflow, TextSpan, TextSpanStyle,
    TextStyle, TextSystem,
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

const PARAGRAPH_CACHE_CAPACITY: usize = 4;

struct Cached {
    width: Option<f64>,
    layout: TextLayout,
    appearance: TextAppearance,
}

struct RasterCache {
    width: f64,
    left: f64,
    top: f64,
    ink_target: Option<CenterRequest>,
    scale: f64,
    phase_x: f64,
    phase_y: f64,
    transform: TextTransformKey,
    has_bitmap_glyphs: bool,
    paint_top: f64,
    selection_index: usize,
    primitives: Vec<Primitive>,
    appearance: TextAppearance,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextAppearance {
    pub(super) font_size: f64,
    pub(super) weight: u16,
    pub(super) scale: f64,
    pub(super) color: Color,
}

pub(super) struct TextNode {
    system: Rc<RefCell<TextSystem>>,
    source: RefCell<RichText>,
    inlines: OnceCell<Box<inlines::MountedParagraph>>,
    style: TextStyle,
    overflow: Cell<TextOverflow>,
    max_lines: Cell<Option<usize>>,
    center_ink: Cell<InkCenter>,
    selection: Cell<Option<TextSelection>>,
    appearance: Cell<TextAppearance>,
    cached: RefCell<VecDeque<Cached>>,
    raster: RefCell<Option<RasterCache>>,
}
impl TextNode {
    pub(super) fn appearance(&self) -> TextAppearance {
        self.appearance.get()
    }

    pub(super) fn resolve_appearance(
        &self,
        color: Option<Color>,
        size: Option<f64>,
        weight: Option<u16>,
        scale: f64,
    ) -> TextAppearance {
        TextAppearance {
            font_size: scale_font_size(size.unwrap_or(self.style.font_size), scale),
            weight: weight.unwrap_or(self.style.weight),
            scale,
            color: color.unwrap_or(self.style.color),
        }
    }

    pub(super) fn appearance_changes_metrics(
        &self,
        appearance: TextAppearance,
    ) -> Result<bool, UiError> {
        let old = self.appearance();
        if old.font_size != appearance.font_size
            || old.weight != appearance.weight
            || (old.scale != appearance.scale && self.style.tracking != 0.0)
        {
            return Ok(true);
        }
        Ok(old.scale != appearance.scale
            && self
                .source
                .try_borrow()
                .map_err(|_| UiError::HandlerBusy)?
                .spans()
                .iter()
                .any(|span| {
                    span.style.horizontal_padding != 0.0
                        || span.style.font_size.is_some_and(|size| {
                            scale_font_size(size, old.scale)
                                != scale_font_size(size, appearance.scale)
                        })
                }))
    }

    pub(super) fn set_appearance(&self, appearance: TextAppearance) {
        self.appearance.set(appearance);
    }

    pub(super) fn invalidate(&self) -> Result<(), UiError> {
        let mut cached = self
            .cached
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let mut raster = self
            .raster
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        cached.clear();
        *raster = None;
        Ok(())
    }
    fn paragraph(&self, width: Option<f64>) -> Result<TextLayout, UiError> {
        let appearance = self.appearance();
        let mut cache = self
            .cached
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        if cache
            .back()
            .is_some_and(|cached| cached.appearance != appearance)
        {
            cache.clear();
        }
        if let Some(cached) = cache.iter().find(|cached| cached.width == width) {
            return Ok(cached.layout.clone());
        }
        let layout = if let Some(cached) = cache.back() {
            let rewrap_width = width.map(|w| {
                // Layout engines round box edges in f32, which can trim an intrinsic
                // max-content width by one ULP after adding and subtracting padding.
                if cache
                    .iter()
                    .any(|c| c.width.is_none() && c.layout.size().width() <= w + 1e-3)
                {
                    w + 1e-3
                } else {
                    w
                }
            });
            cached.layout.rewrap(rewrap_width)
        } else {
            let source = self.source.try_borrow().map_err(|_| UiError::HandlerBusy)?;
            let style = TextStyle {
                font_size: appearance.font_size,
                weight: appearance.weight,
                tracking: self.style.tracking * appearance.scale,
                color: appearance.color,
                overflow: self.overflow.get(),
                max_lines: self.max_lines.get(),
                ..self.style.clone()
            };
            let scaled = scaled_spans(&source, appearance.scale)?;
            let source = scaled.as_ref().unwrap_or(&source);
            let measured = self.inline_source(source)?;
            self.system
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?
                .layout_rich(measured.as_ref().unwrap_or(source), &style, width)
        }
        .map_err(|error| UiError::Text(error.to_string()))?;
        if cache.len() == PARAGRAPH_CACHE_CAPACITY {
            cache.pop_front();
        }
        cache.push_back(Cached {
            width,
            layout: layout.clone(),
            appearance,
        });
        Ok(layout)
    }
    pub(super) fn primitives(
        &self,
        geometry: LayoutBox,
        window_origin: Point,
        text_scale: TextScale,
    ) -> Result<(Vec<Primitive>, bool), UiError> {
        let scale = text_scale.scale;
        let (origin, width) = content_geometry(geometry);
        let (left, top) = (origin.x(), origin.y());
        let mode = self.center_ink.get();
        let ink_target = (mode != InkCenter::None).then(|| {
            let bottom = geometry.size.height() - geometry.border.bottom - geometry.padding.bottom;
            CenterRequest {
                mode,
                target: top.midpoint(bottom.max(top)),
            }
        });
        let (transform, display_scale) = text_scale.transform_key();
        let (phase_x, phase_y) = if transform == TextTransformKey::DeviceGrid {
            let device_x = (window_origin.x() + left) * scale;
            let device_y = (window_origin.y() + top) * scale;
            (device_x - device_x.floor(), device_y - device_y.floor())
        } else {
            (0.0, 0.0)
        };
        let appearance = self.appearance();
        if let Some(cached) = self
            .raster
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .as_ref()
            && cached.width == width
            && cached.left == left
            && cached.top == top
            && cached.ink_target == ink_target
            && cached.appearance == appearance
            && cached
                .transform
                .matches(transform, cached.has_bitmap_glyphs)
            && (transform != TextTransformKey::DeviceGrid
                || (cached.scale == scale
                    && cached.phase_x == phase_x
                    && cached.phase_y == phase_y))
        {
            return Ok((cached.with_selection(self)?, cached.has_bitmap_glyphs));
        }
        let layout = self.paragraph(Some(width))?;
        let mut glyphs = self.draw_glyphs(
            &layout,
            Point::new(left, top),
            window_origin,
            text_scale,
            display_scale,
        )?;
        let has_bitmap_glyphs = glyphs
            .iter()
            .any(|draw| matches!(draw, GlyphDraw::Image(_)));
        let device_grid = (transform == TextTransformKey::DeviceGrid)
            .then_some((Point::new(phase_x, phase_y), scale));
        // A reserved view shares the paragraph baseline and keeps its layout position.
        let centerable = layout.line_count() == 1 && layout.inline_boxes().is_empty();
        let offset = align_single_line_ink(
            &layout,
            &mut glyphs,
            top,
            ink_target,
            centerable,
            device_grid.map(|(_, s)| s),
        );
        let paint_top = top + offset;
        let (primitives, selection_index) =
            paint_paragraph(&layout, glyphs, Point::new(left, paint_top), device_grid);
        let raster = RasterCache {
            width,
            left,
            top,
            ink_target,
            scale,
            phase_x,
            phase_y,
            transform,
            has_bitmap_glyphs,
            paint_top,
            primitives,
            selection_index,
            appearance,
        };
        let primitives = raster.with_selection(self)?;
        *self
            .raster
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)? = Some(raster);
        Ok((primitives, has_bitmap_glyphs))
    }

    fn draw_glyphs(
        &self,
        layout: &TextLayout,
        origin: Point,
        window_origin: Point,
        text_scale: TextScale,
        display_scale: f64,
    ) -> Result<Vec<GlyphDraw>, UiError> {
        let mut system = self
            .system
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        if text_scale.linear == IDENTITY_LINEAR {
            let scale = text_scale.scale;
            system.glyph_draws(
                layout,
                origin,
                Affine::new([
                    scale,
                    0.0,
                    0.0,
                    scale,
                    window_origin.x() * scale,
                    window_origin.y() * scale,
                ]),
            )
        } else {
            system.vector_glyph_draws(layout, origin, display_scale)
        }
        .map_err(|error| UiError::Text(error.to_string()))
    }
}

fn paint_paragraph(
    layout: &TextLayout,
    glyphs: Vec<GlyphDraw>,
    origin: Point,
    device_grid: Option<(Point, f64)>,
) -> (Vec<Primitive>, usize) {
    let (left, paint_top) = (origin.x(), origin.y());
    let glyphs = glyphs.into_iter().map(|draw| match draw {
        GlyphDraw::Image(glyph) => Primitive::Image(glyph.rect, glyph.image),
        GlyphDraw::Vector(glyph) => Primitive::Glyph(glyph),
        GlyphDraw::Path(path, color) => {
            Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(color))
        }
    });
    let mut primitives = Vec::new();
    for span in layout.span_boxes() {
        let [x0, y0, x1, y1] = span.rect.edges();
        let rect = if let Some((phase, scale)) = device_grid {
            let (phase_x, phase_y) = (phase.x(), phase.y());
            let snap = |edge: f64, p: f64| ((edge * scale + p).round() - p) / scale;
            Rect::new(
                left + snap(x0, phase_x),
                paint_top + snap(y0, phase_y),
                left + snap(x1, phase_x),
                paint_top + snap(y1, phase_y),
            )
        } else {
            Rect::new(left + x0, paint_top + y0, left + x1, paint_top + y1)
        };
        super::paint::paint_span_box(&mut primitives, rect, span);
    }
    // Selection tints opaque span backgrounds while preserving the glyphs and decorations.
    let selection_index = primitives.len();
    let mut strikethroughs = Vec::new();
    for decoration in layout.decorations() {
        let [x0, y0, x1, y1] = decoration.rect.edges();
        let primitive = Primitive::Fill(
            Rect::new(x0 + left, y0 + paint_top, x1 + left, y1 + paint_top),
            CornerRadii::default(),
            Brush::Solid(decoration.color),
        );
        match decoration.kind {
            TextDecorationKind::Underline => primitives.push(primitive),
            TextDecorationKind::Strikethrough => strikethroughs.push(primitive),
        }
    }
    primitives.extend(glyphs);
    primitives.extend(strikethroughs);
    (primitives, selection_index)
}

fn content_geometry(geometry: LayoutBox) -> (Point, f64) {
    let left = geometry.border.left + geometry.padding.left;
    let top = geometry.border.top + geometry.padding.top;
    let width =
        (geometry.size.width() - left - geometry.border.right - geometry.padding.right).max(0.0);
    (Point::new(left, top), width)
}

impl NodeMeasure for Rc<TextNode> {
    fn measure(
        &self,
        known: Dimensions<Option<f64>>,
        available: Dimensions<AvailableSpace>,
    ) -> Dimensions<f64> {
        let width = match available.width {
            AvailableSpace::Definite(width) => Some(width.max(0.0)),
            AvailableSpace::MinContent => Some(0.0),
            AvailableSpace::MaxContent => known.width,
        };
        match self.paragraph(width) {
            Ok(layout) => {
                let size = layout.size();
                Dimensions {
                    width: known.width.unwrap_or(size.width()),
                    height: known.height.unwrap_or(size.height()),
                }
            }
            Err(error) => {
                tracing::error!(%error, "text measurement failed");
                Dimensions {
                    width: f64::NAN,
                    height: f64::NAN,
                }
            }
        }
    }

    fn first_baseline(&self, content_width: f64) -> Option<f64> {
        match self.paragraph(Some(content_width)) {
            Ok(layout) => layout.first_baseline(),
            Err(error) => {
                tracing::error!(%error, "text baseline measurement failed");
                Some(f64::NAN)
            }
        }
    }
}

/// Creates a real shaped-text node. Measurement uses logical available width;
/// glyph drawing uses the actual scale supplied when the tree is painted.
/// The mounted node uses the active mounting or tree-owned text system.
pub fn text(source: impl Into<String>, style: TextStyle) -> View {
    rich_text(RichText::plain(source.into()), style)
}

/// Creates a shaped-text node from validated rich content and a paragraph style.
/// The text system is resolved when the view is mounted.
///
/// ```
/// use oxiview_core::{RichText, TextSpan, TextSpanStyle, TextStyle, rich_text};
///
/// let content = RichText::new("Hello world", vec![TextSpan {
///     range: 6..11,
///     style: TextSpanStyle { weight: Some(700), italic: true, ..Default::default() },
/// }])?;
/// let view = rich_text(content, TextStyle::default());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn rich_text(source: RichText, style: TextStyle) -> View {
    let mut view = node();
    view.setup.push(Box::new(move |tree, id, _| {
        let system = tree.effective_text_system();
        let appearance = TextAppearance {
            font_size: style.font_size,
            weight: style.weight,
            color: style.color,
            scale: 1.0,
        };
        let text = Rc::new(TextNode {
            system,
            source: RefCell::new(source),
            inlines: OnceCell::new(),
            overflow: Cell::new(style.overflow),
            max_lines: Cell::new(style.max_lines),
            style,
            center_ink: Cell::new(InkCenter::None),
            selection: Cell::new(None),
            appearance: Cell::new(appearance),
            cached: RefCell::new(VecDeque::new()),
            raster: RefCell::new(None),
        });
        tree.set_measure(id, Rc::clone(&text))?;
        tree.arena.texts.insert(id.slot, text);
        tree.install_text_style(id)
    }));
    view
}

fn scale_font_size(size: f64, scale: f64) -> f64 {
    // Keep the result within the shaper's finite domain without concealing an
    // invalid author-provided size that the original text path would reject.
    if scale == 1.0 || size as f32 <= 0.0 || !size.is_finite() || size > 1024.0 {
        return size;
    }
    (size * scale).clamp(f64::from(f32::from_bits(1)), 1024.0)
}

fn scaled_spans(source: &RichText, scale: f64) -> Result<Option<RichText>, UiError> {
    if scale == 1.0
        || source.spans().iter().all(|span| {
            let style = &span.style;
            style.font_size.is_none()
                && style.horizontal_padding == 0.0
                && style.border_width == 0.0
                && style.corner_radii == CornerRadii::default()
        })
    {
        return Ok(None);
    }
    let mut spans = source.spans().to_vec();
    for span in &mut spans {
        span.style.font_size = span
            .style
            .font_size
            .map(|size| scale_font_size(size, scale));
        span.style.horizontal_padding *= scale;
        span.style.border_width *= scale;
        let [tl, tr, br, bl] = span
            .style
            .corner_radii
            .values()
            .map(|radius| radius * scale);
        span.style.corner_radii = CornerRadii::new(tl, tr, br, bl);
    }
    RichText::new(source.as_str(), spans)
        .and_then(|scaled| scaled.with_inline_boxes(source.inline_boxes()))
        .map(Some)
        .map_err(|error| UiError::Text(error.to_string()))
}
impl View {
    /// Selects overflow handling for a plain or rich text node at a finite
    /// content width. Ellipsis uses one visible line unless a limit is set.
    pub fn text_overflow(self, overflow: TextOverflow) -> Self {
        self.on_setup(move |tree, id| tree.set_text_overflow(id, overflow))
    }

    /// Limits a plain or rich text node to this many visible lines at a finite
    /// content width. A zero limit returns an error when the view is mounted.
    pub fn max_lines(self, lines: usize) -> Self {
        self.on_setup(move |tree, id| tree.set_max_lines(id, Some(lines)))
    }

    /// Shows one line of plain or rich text, with an ellipsis on overflow.
    pub fn ellipsis(self) -> Self {
        self.line_clamp(1)
    }

    /// Shows up to `lines` of plain or rich text, with an ellipsis on overflow.
    pub fn line_clamp(self, lines: usize) -> Self {
        self.max_lines(lines).text_overflow(TextOverflow::Ellipsis)
    }

    /// Centers single-line raster ink in the text node's content box (falling back to
    /// cap-height metrics for vector glyphs). Glyphs and decorations move together by
    /// whole device pixels. Intrinsic size and the layout baseline are preserved.
    pub fn center_single_line_ink(mut self) -> Self {
        self.setup.push(Box::new(|tree, id, _| {
            tree.text_node(id)?.center_ink.set(InkCenter::Raster);
            Ok(())
        }));
        self
    }

    /// Optically centers single-line ink in the text node's content box using font
    /// cap-height metrics so words with and without descenders share one baseline.
    pub fn center_single_line_cap(mut self) -> Self {
        self.setup.push(Box::new(|tree, id, _| {
            tree.text_node(id)?.center_ink.set(InkCenter::Cap);
            Ok(())
        }));
        self
    }

    /// Binds the source string of a `text` node without remounting it.
    pub fn bind_text(
        self,
        mut compute: impl FnMut() -> Result<String, ReactiveError> + 'static,
    ) -> Self {
        self.bind_rich_text(move || compute().map(RichText::plain))
    }

    /// Binds paragraph content and span styles without remounting the text node.
    pub fn bind_rich_text(
        mut self,
        mut compute: impl FnMut() -> Result<RichText, ReactiveError> + 'static,
    ) -> Self {
        self.bindings.push(Box::new(move |id, sender| {
            effect(move || {
                sender
                    .set_rich_text(id, compute()?)
                    .map_err(|error| ReactiveError::User(error.to_string()))
            })
            .map_err(|error| UiError::Reactive(error.to_string()))?;
            Ok(())
        }));
        self
    }
}
impl UiTree {
    /// Creates a tree that owns `system` before any text node is mounted.
    pub fn with_text_system(system: Rc<RefCell<TextSystem>>) -> Result<Self, UiError> {
        let mut tree = Self::new()?;
        tree.set_text_system(system);
        Ok(tree)
    }

    /// Creates a tree with explicit window options and an owned text system.
    pub fn with_options_and_text_system(
        options: oxiview_window::WindowRunOptions,
        system: Rc<RefCell<TextSystem>>,
    ) -> Result<Self, UiError> {
        let mut tree = Self::with_options(options)?;
        tree.set_text_system(system);
        Ok(tree)
    }

    /// Returns the tree-owned text system, creating it on first use.
    pub fn text_system(&self) -> Rc<RefCell<TextSystem>> {
        Rc::clone(
            self.visual
                .text_system
                .get_or_init(|| Rc::new(RefCell::new(TextSystem::new()))),
        )
    }

    /// Replaces the tree-owned text system.
    pub fn set_text_system(&mut self, system: Rc<RefCell<TextSystem>>) {
        self.visual.text_system = OnceCell::from(system);
    }

    /// Returns the text system active for the view currently being mounted.
    pub(super) fn effective_text_system(&self) -> Rc<RefCell<TextSystem>> {
        self.visual
            .mounting_text_system
            .as_ref()
            .cloned()
            .unwrap_or_else(|| self.text_system())
    }

    fn text_node(&self, id: NodeId) -> Result<&Rc<TextNode>, UiError> {
        self.node(id)?;
        self.arena
            .texts
            .get(id.slot)
            .ok_or_else(|| UiError::Text("node has no text content".into()))
    }

    /// Changes how the retained text node handles overflow at a finite content width.
    ///
    /// # Errors
    /// Returns an error if the ID does not identify a live text node or its
    /// measurement and painting caches cannot be invalidated.
    pub fn set_text_overflow(&mut self, id: NodeId, overflow: TextOverflow) -> Result<(), UiError> {
        let text = Rc::clone(self.text_node(id)?);
        if text.overflow.get() != overflow {
            self.invalidate_measure(id)?;
            text.overflow.set(overflow);
        }
        Ok(())
    }

    /// Changes the visible line limit at a finite content width. Passing `None`
    /// restores the overflow policy's default.
    ///
    /// # Errors
    /// Returns an error for a zero limit, an ID that does not identify a live
    /// text node, or a failure to invalidate measurement and painting caches.
    pub fn set_max_lines(&mut self, id: NodeId, lines: Option<usize>) -> Result<(), UiError> {
        let text = Rc::clone(self.text_node(id)?);
        if lines == Some(0) {
            return Err(UiError::Text(
                "the maximum line count must be positive".into(),
            ));
        }
        if text.max_lines.get() != lines {
            self.invalidate_measure(id)?;
            text.max_lines.set(lines);
        }
        Ok(())
    }

    /// Replaces the text source with plain content and clears any span overrides.
    pub fn set_text(&mut self, id: NodeId, source: impl Into<String>) -> Result<(), UiError> {
        self.set_rich_text(id, RichText::plain(source.into()))
    }

    /// Replaces the paragraph's content and invalidates affected layout and painting caches.
    /// Foreground and decoration edits reuse the committed geometry.
    pub fn set_rich_text(&mut self, id: NodeId, source: RichText) -> Result<(), UiError> {
        let text = Rc::clone(self.text_node(id)?);
        let mut old = text
            .source
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        if *old != source {
            let source_changed = old.as_str() != source.as_str();
            let layout_changed = source_changed
                || old.inline_boxes() != source.inline_boxes()
                || !metric_overrides(&old).eq(metric_overrides(&source));
            text.invalidate()?;
            if layout_changed {
                self.bump_measure_revision(id)?;
            } else {
                self.dirty_paint();
            }
            *old = source;
            drop(old);
            self.node_mut(id)?.painting = None;
            if source_changed && text.selection.get().is_some() {
                text.selection.set(Some(TextSelection::default()));
                self.cancel_text_gesture(id)?;
            }
        }
        Ok(())
    }
    /// Reads a text node's current source string.
    pub fn text_source(&self, id: NodeId) -> Result<String, UiError> {
        self.rich_text_source(id)
            .map(|source| source.as_str().into())
    }

    /// Reads a text node's current source and validated spans.
    pub fn rich_text_source(&self, id: NodeId) -> Result<RichText, UiError> {
        let text = self.text_node(id)?;
        Ok(text
            .source
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .clone())
    }
    /// Returns the last committed text node border-box size.
    pub fn text_size(&self, id: NodeId) -> Result<Size, UiError> {
        self.node(id)?;
        if self.arena.texts.get(id.slot).is_none() {
            return Err(UiError::Text("node has no text content".into()));
        }
        Ok(self.node(id)?.layout.size)
    }
}

fn metric_overrides(
    source: &RichText,
) -> impl Iterator<Item = (&std::ops::Range<usize>, SpanMetrics<'_>)> {
    source
        .spans()
        .iter()
        .filter_map(|TextSpan { range, style }| {
            let TextSpanStyle {
                family,
                font_size,
                weight,
                italic,
                color: _,
                underline: _,
                strikethrough: _,
                background: _,
                border_color: _,
                border_width: _,
                corner_radii: _,
                horizontal_padding,
                letter_spacing,
                word_spacing,
                line_height,
            } = style;
            let metrics = SpanMetrics {
                family: family.as_deref(),
                font_size: *font_size,
                weight: *weight,
                italic: *italic,
                letter_spacing: *letter_spacing,
                word_spacing: *word_spacing,
                line_height: *line_height,
                horizontal_padding: *horizontal_padding,
            };
            (metrics != SpanMetrics::default()).then_some((range, metrics))
        })
}

#[derive(Default, PartialEq)]
struct SpanMetrics<'a> {
    family: Option<&'a str>,
    font_size: Option<f64>,
    weight: Option<u16>,
    italic: bool,
    letter_spacing: Option<f64>,
    word_spacing: Option<f64>,
    line_height: Option<f64>,
    horizontal_padding: f64,
}

#[cfg(test)]
mod tests;
