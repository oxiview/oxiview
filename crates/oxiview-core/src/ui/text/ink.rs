//! Optical cap-height, raster-coverage centering, and transform keys for text nodes.

use oxiview_base::{BezierPath, PathCommand, Point, Rect};
use oxiview_text::{GlyphDraw, TextLayout};

pub(in crate::ui) const IDENTITY_LINEAR: [f64; 4] = [1.0, 0.0, 0.0, 1.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) struct TextScale {
    pub(in crate::ui) scale: f64,
    pub(in crate::ui) linear: [f64; 4],
}

impl TextScale {
    pub(in crate::ui) fn new(scale: f64, linear: [f64; 4]) -> Self {
        Self { scale, linear }
    }

    pub(in crate::ui) fn transform_key(self) -> (TextTransformKey, f64) {
        TextTransformKey::from_linear(self.linear, self.scale)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum TextTransformKey {
    #[default]
    DeviceGrid,
    Vector {
        strike_ppem: u16,
    },
}

impl TextTransformKey {
    pub(in crate::ui) fn from_linear(linear: [f64; 4], scale: f64) -> (Self, f64) {
        if linear == IDENTITY_LINEAR {
            return (Self::DeviceGrid, scale);
        }
        let [a, b, c, d] = linear;
        let stretch = ((a + d).hypot(b - c) + (a - d).hypot(b + c)) * 0.5 * scale;
        let display_scale = if stretch.is_finite() && stretch > 0.0 {
            stretch.clamp(1e-6, f64::from(u16::MAX))
        } else {
            scale.clamp(1e-6, f64::from(u16::MAX))
        };
        (
            Self::Vector {
                strike_ppem: display_scale.ceil() as u16,
            },
            display_scale,
        )
    }

    pub(in crate::ui) fn matches(self, other: Self, has_bitmap_glyphs: bool) -> bool {
        match (self, other) {
            (Self::DeviceGrid, Self::DeviceGrid) => true,
            (Self::Vector { .. }, Self::Vector { .. }) if !has_bitmap_glyphs => true,
            (Self::Vector { strike_ppem: a }, Self::Vector { strike_ppem: b }) => a == b,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InkCenter {
    None,
    Raster,
    Cap,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CenterRequest {
    pub(super) mode: InkCenter,
    pub(super) target: f64,
}

fn raster_ink_center(glyphs: &[GlyphDraw]) -> Option<f64> {
    let mut ink = 0.0;
    let mut moment = 0.0;
    for draw in glyphs {
        let GlyphDraw::Image(glyph) = draw else {
            return None;
        };
        let pixels = glyph.image.pixels();
        if pixels.is_empty() {
            continue;
        }
        let width = glyph.image.width();
        let size = glyph.rect.size();
        let row_height = size.height() / f64::from(glyph.image.height());
        let pixel_area = row_height * size.width() / f64::from(width);
        let top = glyph.rect.origin().y();
        for (y, row) in pixels.chunks_exact(width as usize * 4).enumerate() {
            let alpha: u64 = row
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| u64::from(pixel[3]))
                .sum();
            let weight = alpha as f64 * pixel_area;
            ink += weight;
            moment += weight * (top + (y as f64 + 0.5) * row_height);
        }
    }
    (ink > 0.0).then(|| moment / ink)
}

pub(super) fn align_single_line_ink(
    layout: &TextLayout,
    glyphs: &mut [GlyphDraw],
    top: f64,
    ink_target: Option<CenterRequest>,
    single_line: bool,
    device_scale: Option<f64>,
) -> f64 {
    let offset = ink_target
        .filter(|_| single_line && !glyphs.is_empty())
        .and_then(|request| {
            let center = match request.mode {
                InkCenter::None => None,
                InkCenter::Raster => raster_ink_center(glyphs)
                    .or_else(|| layout.optical_ink_center().map(|local| top + local)),
                InkCenter::Cap => layout
                    .optical_ink_center()
                    .map(|local| top + local)
                    .or_else(|| raster_ink_center(glyphs)),
            }?;
            // Translate device-grid draws by a whole device-pixel distance to preserve crispness;
            // keep exact logical coordinates when an ancestor transform scales vector outlines.
            Some(match device_scale {
                Some(scale) => ((request.target - center) * scale).round() / scale,
                None => request.target - center,
            })
        })
        .filter(|offset| offset.is_finite())
        .unwrap_or(0.0);
    if offset != 0.0 {
        let shift = |p: Point| Point::new(p.x(), p.y() + offset);
        for draw in glyphs {
            match draw {
                GlyphDraw::Image(glyph) => {
                    let [x0, y0, x1, y1] = glyph.rect.edges();
                    glyph.rect = Rect::new(x0, y0 + offset, x1, y1 + offset);
                }
                GlyphDraw::Vector(glyph) => {
                    glyph.origin = shift(glyph.origin);
                }
                GlyphDraw::Path(path, _) => {
                    let commands: Vec<_> = path
                        .commands()
                        .iter()
                        .map(|&cmd| match cmd {
                            PathCommand::MoveTo(p) => PathCommand::MoveTo(shift(p)),
                            PathCommand::LineTo(p) => PathCommand::LineTo(shift(p)),
                            PathCommand::QuadTo(c, p) => PathCommand::QuadTo(shift(c), shift(p)),
                            PathCommand::CubicTo(c1, c2, p) => {
                                PathCommand::CubicTo(shift(c1), shift(c2), shift(p))
                            }
                            PathCommand::Close => PathCommand::Close,
                        })
                        .collect();
                    if let Ok(shifted) = BezierPath::new(commands) {
                        *path = shifted;
                    }
                }
            }
        }
    }
    offset
}
