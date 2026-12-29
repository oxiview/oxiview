//! Owned Unicode text layout and DPI-aware glyph drawing.
//!
//! Parley/fontique/Harfrust perform shaping and fallback. Swash produces cached
//! glyph images for hinted small text and embedded bitmap strikes.
//! Large or transformed glyphs carry owned font data or synthesized outlines.

mod coverage;
mod drawing;
mod edit;
mod edit_layout;
mod inline;
mod overflow;
mod padding;
mod paragraph;
mod selection;

pub use drawing::{GlyphDraw, TextDecoration, TextDecorationKind};
pub use edit::{
    Affinity, Caret, EditCommand, EditError, EditMode, Editor, EditorPresentation, MASK_CHAR,
    MaskedText, NativeEdit, Selection, TYPING_GROUP_INTERVAL,
};
pub use edit_layout::EditLayout;
pub use inline::{InlineBoxSpec, PositionedInlineBox, TextSpanBox};

use overflow::{Reflow, ReflowContext};
use oxiview_base::{Color, PixelSize, Rect, RgbaImage, Size};
use paragraph::{Paragraph, ParagraphSource};
use parley::{FontContext, Layout, LayoutContext, PositionedLayoutItem};
use std::{borrow::Cow, collections::HashMap, sync::Arc};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    zeno::{Angle, Format, Transform, Vector},
};

mod rich;
pub use rich::{RichText, TextSpan, TextSpanStyle};
use rich::{valid_color, valid_font_size, valid_line_height, valid_weight};

const EMBOLDEN_EM: f32 = 0.03;

fn oblique_transform(degrees: f32) -> Transform {
    Transform::skew(Angle::from_degrees(degrees), Angle::from_degrees(0.0))
}

/// Direction-aware paragraph alignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    /// Paragraph starting edge.
    #[default]
    Start,
    /// Center each line.
    Center,
    /// Paragraph ending edge.
    End,
}

/// Inline overflow handling when text exceeds its available width or line limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextOverflow {
    /// Keep laid-out glyphs without inserting an ellipsis.
    #[default]
    Clip,
    /// Truncate overflowing content on the final visible line and append `…`.
    Ellipsis,
}

/// Owned paragraph style with geometric dimensions in logical points.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct TextStyle {
    /// Logical font size.
    pub font_size: f64,
    /// Straight sRGB foreground for monochrome glyphs. Color glyphs retain their RGB.
    pub color: Color,
    /// Preferred family or ordered family list. None selects the system UI family.
    pub family: Option<String>,
    /// OpenType weight from 1 through 1000.
    pub weight: u16,
    /// Line-height multiplier relative to font size.
    pub line_height: f64,
    /// Extra letter spacing in logical pixels before display scaling. May be negative.
    pub tracking: f64,
    /// Requests equal-width digits through the OpenType `tnum` feature when available.
    pub tabular_nums: bool,
    /// Direction-aware alignment.
    pub align: TextAlign,
    /// Overflow handling for static paragraphs with a finite logical width.
    /// Ellipsis defaults to one visible line when `max_lines` is absent.
    pub overflow: TextOverflow,
    /// Maximum visible lines at a finite logical width. Zero is invalid.
    /// Editable layouts always retain all source lines for caret navigation.
    pub max_lines: Option<usize>,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_size: 16.0,
            color: Color::from_rgba8(0, 0, 0, 255),
            family: None,
            weight: 400,
            line_height: 1.25,
            tracking: 0.0,
            tabular_nums: false,
            align: TextAlign::Start,
            overflow: TextOverflow::Clip,
            max_lines: None,
        }
    }
}

impl TextStyle {
    fn valid(&self) -> bool {
        valid_font_size(self.font_size)
            && valid_line_height(self.line_height)
            && valid_weight(self.weight)
            && valid_color(self.color)
            && (self.tracking as f32).is_finite()
    }

    fn font_families(&self) -> Cow<'_, str> {
        let families = self.family.as_deref().unwrap_or("system-ui");
        // Pin Simplified Chinese after the Western face, before locale-based
        // DirectWrite fallback. Explicit application stacks keep their order.
        #[cfg(target_os = "windows")]
        match families {
            "system-ui" => {
                return Cow::Borrowed(
                    r#"system-ui, "Microsoft YaHei UI", "Microsoft YaHei", sans-serif"#,
                );
            }
            "monospace" => {
                return Cow::Borrowed(
                    r#""Cascadia Mono", "Consolas", "Microsoft YaHei UI", "Microsoft YaHei", monospace"#,
                );
            }
            _ => {}
        }
        // Fontique exposes AppKit's UI family as system-ui.
        #[cfg(target_os = "macos")]
        if families.contains("-apple-system, BlinkMacSystemFont,") {
            return Cow::Owned(
                families.replace("-apple-system, BlinkMacSystemFont,", "system-ui,"),
            );
        }
        Cow::Borrowed(families)
    }
}

/// Paragraph shaping overrides. Nonzero tracking replaces the style's letter spacing.
/// Tabular figures apply if either the style or its override requests them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextShaping {
    /// Match the OpenType optical-size axis to the logical font size.
    /// Disabled by default. Fonts without an `opsz` axis keep their metrics.
    pub optical_sizing: bool,
    /// Extra spacing between letters in logical points. May be negative.
    pub tracking: f64,
    /// Requests the OpenType `tnum` feature from fonts that provide it.
    pub tabular_nums: bool,
}

/// Text validation, font, or rasterization failure.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Non-finite or out-of-range style, width, origin, or scale.
    #[error("invalid text style, width, position, or scale")]
    InvalidInput,
    /// A paragraph requested a zero-line limit.
    #[error("maximum line count must be positive")]
    InvalidLineLimit,
    /// A range splits a UTF-8 code point, overlaps another span, or is empty or out of bounds.
    #[error("invalid text span {start}..{end}")]
    InvalidSpan {
        /// Inclusive byte offset.
        start: usize,
        /// Exclusive byte offset.
        end: usize,
    },
    /// The number of spans exceeds the supported per-paragraph limit.
    #[error("too many text spans")]
    TooManySpans,
    /// Font data contains no usable face.
    #[error("invalid font data")]
    InvalidFont,
    /// Font discovery supplied no glyph run for nonempty text.
    #[error("no usable font found for text")]
    MissingFont,
    /// A glyph exceeded the supported raster dimensions.
    #[error("glyph raster size exceeds the supported limit")]
    RasterLimit,
    /// Raster data and placement disagree.
    #[error("invalid glyph image data")]
    InvalidGlyphImage,
    /// The font could not supply a valid outline for a synthesized glyph.
    #[error("invalid glyph outline")]
    InvalidGlyphOutline,
    /// Owned foundation image conversion failed.
    #[error("text image conversion failed: {0}")]
    Image(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TextBrush {
    color: Color,
    // Index plus one in the validated span list; zero is undecorated.
    span: u16,
    padding: f32,
}
impl Default for TextBrush {
    fn default() -> Self {
        Self {
            color: Color::from_rgba8(0, 0, 0, 255),
            span: 0,
            padding: 0.0,
        }
    }
}

/// Shaped paragraph with private font/run storage and logical dimensions.
#[derive(Clone)]
pub struct TextLayout {
    layout: Arc<Layout<TextBrush>>,
    size: Size,
    glyphs: usize,
    missing: usize,
    reflow: Reflow,
    visible_end: usize,
    inline: Option<Arc<inline::InlineGeometry>>,
}

/// One rasterized glyph positioned in logical local coordinates.
/// Core/rendering consumers may turn this owned record into their draw language.
#[derive(Clone, Debug, PartialEq)]
pub struct GlyphImage {
    /// Destination rectangle, including the glyph's bearings and raster phase.
    pub rect: Rect,
    /// Immutable shared straight-sRGB RGBA8 pixels at the requested display scale.
    pub image: RgbaImage,
}
impl TextLayout {
    /// Rewraps the complete source at a new width in logical points. Shaped
    /// glyphs are reused unless a new ellipsized prefix needs shaping.
    ///
    /// # Errors
    /// Returns an error for an invalid width in logical points or unrepresentable layout
    /// dimensions.
    pub fn rewrap(&self, max_width: Option<f64>) -> Result<Self, Error> {
        if !valid_width(max_width) {
            return Err(Error::InvalidInput);
        }
        self.reflow.rewrap(&self.layout, max_width)
    }

    fn from_layout(
        layout: Arc<Layout<TextBrush>>,
        reflow: Reflow,
        prefix_len: usize,
    ) -> Result<Self, Error> {
        let mut glyphs = 0;
        let mut missing = 0;
        for line in layout.lines() {
            for item in line.items() {
                if let PositionedLayoutItem::GlyphRun(run) = item {
                    for glyph in run.glyphs() {
                        glyphs += 1;
                        missing += usize::from(glyph.id == 0);
                    }
                }
            }
        }
        let size = Size::new(f64::from(layout.width()), f64::from(layout.height()));
        if !size.width().is_finite() || !size.height().is_finite() {
            return Err(Error::InvalidInput);
        }
        let source = reflow.source();
        let visible_end = layout.lines().next_back().map_or(0, |line| {
            source.offset(line.text_range().end.min(prefix_len))
        });
        let inline = inline::InlineGeometry::collect(&layout, source.shaped().spans());
        Ok(Self {
            inline,
            visible_end,
            layout,
            reflow,
            size,
            glyphs,
            missing,
        })
    }

    /// Logical dimensions including line height.
    pub fn size(&self) -> Size {
        self.size
    }
    /// First-line baseline measured down from the top of the paragraph.
    /// An empty source has no text baseline.
    pub fn first_baseline(&self) -> Option<f64> {
        if self.layout.text_len() == 0 {
            return None;
        }
        self.layout.first_baseline().map(f64::from)
    }
    /// Number of laid-out lines.
    pub fn line_count(&self) -> usize {
        self.layout.len()
    }
    /// Shaped glyph count, which may differ from Unicode scalar count.
    pub fn glyph_count(&self) -> usize {
        self.glyphs
    }
    /// Remaining .notdef glyph count after fallback.
    pub fn missing_glyph_count(&self) -> usize {
        self.missing
    }
}

fn valid_width(width: Option<f64>) -> bool {
    width.is_none_or(|width| (0.0..=f64::from(f32::MAX)).contains(&width))
}

/// Bounded glyph-cache counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextCacheStats {
    /// Reused glyph entries.
    pub hits: u64,
    /// Requested rasterizations.
    pub misses: u64,
    /// Retained pixel bytes.
    pub bytes: usize,
    /// Retained entries, including whitespace without images.
    pub entries: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: u64,
    index: u32,
    glyph: u16,
    size: u32,
    coords: Arc<[i16]>,
    skew: Option<u32>,
    embolden: bool,
    x: u8,
    y: u8,
    color: [u8; 4],
    source: RasterSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum RasterSource {
    Auto,
    ColorBitmap(u32),
    AlphaBitmap(u32),
}

#[derive(Clone)]
struct CachedGlyph {
    image: Option<RgbaImage>,
    left: i32,
    top: i32,
    last_used: u64,
}

/// Reusable window-thread font, shaping, rasterization, and bounded LRU resources.
pub struct TextSystem {
    fonts: FontContext,
    reflow_context: Option<Arc<std::sync::Mutex<ReflowContext>>>,
    layouts: LayoutContext<TextBrush>,
    scales: ScaleContext,
    glyphs: HashMap<GlyphKey, CachedGlyph>,
    vector_threshold: f64,
    budget: usize,
    tick: u64,
    stats: TextCacheStats,
}
impl Default for TextSystem {
    fn default() -> Self {
        Self::new()
    }
}
impl TextSystem {
    /// Discovers system fonts and creates an 8 MiB glyph cache.
    pub fn new() -> Self {
        Self::with_fonts(FontContext::new())
    }
    /// Creates deterministic font resources containing only explicitly registered fonts.
    pub fn without_system_fonts() -> Self {
        Self::with_fonts(FontContext {
            collection: parley::fontique::Collection::new(parley::fontique::CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
            source_cache: parley::fontique::SourceCache::default(),
        })
    }
    fn with_fonts(fonts: FontContext) -> Self {
        Self {
            fonts,
            reflow_context: None,
            layouts: LayoutContext::new(),
            scales: ScaleContext::new(),
            glyphs: HashMap::new(),
            vector_threshold: 64.0,
            budget: 8 * 1024 * 1024,
            tick: 0,
            stats: TextCacheStats::default(),
        }
    }
    /// Registers owned font bytes and returns the number of registered faces.
    ///
    /// # Errors
    /// Returns an error if the supplied bytes contain no usable faces.
    pub fn register_font(&mut self, bytes: Vec<u8>) -> Result<usize, Error> {
        let count = self
            .fonts
            .collection
            .register_fonts(parley::fontique::Blob::new(Arc::new(bytes)), None)
            .iter()
            .map(|(_, fonts)| fonts.len())
            .sum();
        if count == 0 {
            Err(Error::InvalidFont)
        } else {
            self.reflow_context = None;
            Ok(count)
        }
    }
    /// Limits retained glyph pixels; existing Scene images retain their shared storage.
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        self.evict();
    }
    /// Reads cache counters without exposing upstream types.
    pub fn cache_stats(&self) -> TextCacheStats {
        self.stats
    }

    /// Shapes Unicode, performs font fallback, and wraps in logical units.
    ///
    /// # Errors
    /// Returns an error for invalid style or width, unusable shaped geometry, or missing fonts.
    pub fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        self.layout_with_shaping(text, style, TextShaping::default(), max_width)
    }

    /// Shapes plain text with explicit paragraph shaping preferences.
    ///
    /// # Errors
    /// Returns an error for invalid style, width or tracking, unusable geometry or missing fonts.
    pub fn layout_with_shaping(
        &mut self,
        text: &str,
        style: &TextStyle,
        shaping: TextShaping,
        max_width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        self.layout_paragraph(ParagraphSource::Plain(text), style, shaping, max_width)
    }

    /// Shapes and wraps a paragraph with validated per-span overrides.
    ///
    /// # Errors
    /// Returns an error for invalid style or width, unusable shaped geometry, or missing fonts.
    pub fn layout_rich(
        &mut self,
        text: &RichText,
        style: &TextStyle,
        max_width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        self.layout_rich_with_shaping(text, style, TextShaping::default(), max_width)
    }

    /// Shapes a rich paragraph with explicit tracking and numeric features.
    ///
    /// # Errors
    /// Returns an error for invalid style, width, or tracking, unusable shaped geometry, or
    /// missing fonts.
    pub fn layout_rich_with_shaping(
        &mut self,
        text: &RichText,
        style: &TextStyle,
        shaping: TextShaping,
        max_width: Option<f64>,
    ) -> Result<TextLayout, Error> {
        self.layout_paragraph(ParagraphSource::Rich(text), style, shaping, max_width)
    }

    fn raster_glyph(
        &mut self,
        key: GlyphKey,
        font: &parley::FontData,
    ) -> Result<CachedGlyph, Error> {
        self.tick = self.tick.saturating_add(1);
        if let Some(value) = self.glyphs.get_mut(&key) {
            value.last_used = self.tick;
            self.stats.hits = self.stats.hits.saturating_add(1);
            return Ok(value.clone());
        }
        self.stats.misses = self.stats.misses.saturating_add(1);
        let font_ref = FontRef::from_index(font.data.as_ref(), font.index as usize)
            .ok_or(Error::InvalidFont)?;
        let mut scaler = self
            .scales
            // Fontique already gives each blob a unique ID. Swash's bounded
            // scaler and hinting caches can use that ID and the collection index.
            .builder_with_id(font_ref, [key.font, u64::from(key.index)])
            .size(f32::from_bits(key.size))
            .hint(key.source == RasterSource::Auto)
            .normalized_coords(key.coords.iter().copied())
            .build();
        let image = match key.source {
            RasterSource::Auto => Render::new(&[
                Source::ColorOutline(0),
                Source::ColorBitmap(StrikeWith::BestFit),
                Source::Outline,
            ])
            .format(Format::Alpha)
            .transform(key.skew.map(f32::from_bits).map(oblique_transform))
            .embolden(if key.embolden {
                f32::from_bits(key.size) * EMBOLDEN_EM
            } else {
                0.0
            })
            .offset(Vector::new(
                f32::from(key.x) * 0.25,
                f32::from(key.y) * 0.25,
            ))
            .render(&mut scaler, key.glyph),
            RasterSource::ColorBitmap(index) => Some(
                scaler
                    .scale_color_bitmap(key.glyph, StrikeWith::Index(index))
                    .ok_or(Error::InvalidGlyphImage)?,
            ),
            RasterSource::AlphaBitmap(index) => Some(
                scaler
                    .scale_bitmap(key.glyph, StrikeWith::Index(index))
                    .ok_or(Error::InvalidGlyphImage)?,
            ),
        };
        let value = rgba_glyph(image, &key, self.tick)?;
        self.stats.bytes = self
            .stats
            .bytes
            .saturating_add(value.image.as_ref().map_or(0, |image| image.pixels().len()));
        self.glyphs.insert(key, value.clone());
        self.evict();
        Ok(value)
    }
    fn evict(&mut self) {
        while self.stats.bytes > self.budget || self.glyphs.len() > 4096 {
            let Some(key) = self
                .glyphs
                .iter()
                .min_by_key(|(_, value)| value.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(value) = self.glyphs.remove(&key) {
                self.stats.bytes = self
                    .stats
                    .bytes
                    .saturating_sub(value.image.as_ref().map_or(0, |image| image.pixels().len()));
            }
        }
        self.stats.entries = self.glyphs.len();
    }
}
fn rgba_glyph(
    image: Option<swash::scale::image::Image>,
    key: &GlyphKey,
    last_used: u64,
) -> Result<CachedGlyph, Error> {
    let Some(mut image) = image else {
        return Ok(CachedGlyph {
            image: None,
            left: 0,
            top: 0,
            last_used,
        });
    };
    let pixels = u64::from(image.placement.width) * u64::from(image.placement.height);
    if pixels > 4 * 1024 * 1024 {
        return Err(Error::RasterLimit);
    }
    let mut rgba = Vec::new();
    let color = key.color;
    match image.content {
        Content::Mask => {
            if image.data.len() as u64 != pixels {
                return Err(Error::InvalidGlyphImage);
            }
            coverage::darken_outline_mask(&mut image.data, key);
            for alpha in image.data {
                rgba.extend([color[0], color[1], color[2], alpha_product(alpha, color[3])]);
            }
        }
        Content::Color | Content::SubpixelMask => {
            if image.data.len() as u64 != pixels * 4 {
                return Err(Error::InvalidGlyphImage);
            }
            for &[r, g, b, a] in image.data.as_chunks::<4>().0 {
                if image.content == Content::Color {
                    // Swash composites COLR outline layers into premultiplied
                    // RGBA; bitmap PNG strikes are straight RGBA. The Scene
                    // boundary always owns straight-sRGB pixels.
                    let [r, g, b] = if matches!(image.source, Source::ColorOutline(_)) {
                        [
                            unpremultiply(r, a),
                            unpremultiply(g, a),
                            unpremultiply(b, a),
                        ]
                    } else {
                        [r, g, b]
                    };
                    rgba.extend([r, g, b, alpha_product(a, color[3])]);
                } else {
                    rgba.extend([
                        color[0],
                        color[1],
                        color[2],
                        alpha_product(r.max(g).max(b), color[3]),
                    ]);
                }
            }
        }
    }
    // Empty outlines such as spaces can acquire a nonzero bounding box
    // from a fractional raster phase. Keep their logical advance, but
    // do not emit a transparent draw or vary draw count with DPI.
    let has_ink = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|[_, _, _, alpha]| *alpha != 0);
    let glyph = if pixels == 0 || !has_ink {
        None
    } else {
        Some(
            RgbaImage::new(
                PixelSize {
                    width: image.placement.width,
                    height: image.placement.height,
                },
                rgba,
            )
            .map_err(|error| Error::Image(error.to_string()))?,
        )
    };
    Ok(CachedGlyph {
        image: glyph,
        left: image.placement.left,
        top: image.placement.top,
        last_used,
    })
}

fn alpha_product(a: u8, b: u8) -> u8 {
    ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}
fn unpremultiply(channel: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        0
    } else {
        ((u32::from(channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8
    }
}
