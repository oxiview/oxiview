//! Shape once for measurement and drawing using the bundled variable fonts.
use super::{Box2, Ink, Paint};
use oxiview::{
    Affine, PixelSize, Point, RgbaImage,
    text::{GlyphDraw, TextLayout, TextShaping, TextStyle},
    window::{BezierPath, Brush, FillRule, NodeKind, Primitive, StrokeStyle},
};
use std::{collections::HashMap, rc::Rc, sync::LazyLock};

#[derive(Default)]
pub(crate) struct Layouts {
    shaped: HashMap<LayoutKey, Rc<TextLayout>>,
    masks: HashMap<usize, (RgbaImage, RgbaImage)>,
    bytes: usize,
}

impl Layouts {
    // The WebGPU target composites in linear light. The edges of a pale
    // outline over the dark page need lower coverage to match sRGB blending.
    // Cache corrected masks by allocation, keeping each original alive until
    // eviction so a newly allocated glyph can never reuse its address.
    fn dark_mask(&mut self, image: RgbaImage) -> RgbaImage {
        static COVERAGE: LazyLock<[u8; 256]> = LazyLock::new(|| {
            std::array::from_fn(|i| ((i as f32 / 255.).powf(1.75) * 255.).round() as u8)
        });
        let key = image.pixels().as_ptr() as usize;
        if let Some((_, result)) = self.masks.get(&key) {
            return result.clone();
        }
        let bytes = image.pixels().len() * 2;
        if bytes > 64 * 1024 {
            return image;
        }
        if self.bytes + bytes > 4 * 1024 * 1024 || self.masks.len() >= 4096 {
            self.masks.clear();
            self.bytes = 0;
        }
        let mut pixels = image.pixels().to_vec();
        let mut changed = false;
        for [r, g, b, a] in pixels.as_chunks_mut::<4>().0 {
            if *a > 0 && *a < 255 && (*r).max(*g).max(*b) > 115 {
                *a = COVERAGE[usize::from(*a)];
                changed = true;
            }
        }
        let corrected = if changed {
            let size = PixelSize {
                width: image.width(),
                height: image.height(),
            };
            RgbaImage::new(size, pixels).unwrap_or_else(|_| image.clone())
        } else {
            image.clone()
        };
        self.bytes += bytes;
        self.masks.insert(key, (image, corrected.clone()));
        corrected
    }
}

#[derive(Eq, PartialEq, Hash)]
struct LayoutKey {
    text: String,
    metrics: [u64; 4],
    color: [u32; 4],
    weight: u16,
    mono: bool,
    light: bool,
    zh: bool,
}

impl Paint<'_> {
    // Match role-specific spacing in the reference theme. Only the optical
    // size of the font varies with type size. Display scale affects rasterization.
    fn spacing(&self, size: f64, weight: u16, mono: bool) -> f64 {
        if mono {
            if weight == 500 && matches!(size, 10.5 | 11.5) {
                0.1
            } else {
                0.
            }
        } else if weight == 660 {
            -0.057
        } else if weight == 620 && size > 42. {
            if self.zh { -0.05 } else { -0.043 }
        } else if weight >= 580 && size >= 20. {
            if self.zh {
                -0.018
            } else if size >= 35. {
                -0.038
            } else if size >= 24. {
                -0.03
            } else {
                -0.025
            }
        } else if matches!(weight, 470 | 490) || size == 18. && weight == 400 {
            -0.01
        } else if weight == 550 && size == 16. {
            -0.025
        } else {
            0.
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Mirror the individual text metrics shared by measurement and drawing"
    )]
    pub(super) fn layout(
        &mut self,
        text: &str,
        size: f64,
        weight: u16,
        width: f64,
        line: f64,
        mono: bool,
        color: Ink,
    ) -> Option<Rc<TextLayout>> {
        self.tracked_layout(
            text,
            size,
            weight,
            width,
            line,
            mono,
            color,
            self.spacing(size, weight, mono),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Mirror the individual text metrics shared by measurement and drawing"
    )]
    pub(super) fn tracked_layout(
        &mut self,
        text: &str,
        size: f64,
        weight: u16,
        width: f64,
        line: f64,
        mono: bool,
        color: Ink,
        spacing: f64,
    ) -> Option<Rc<TextLayout>> {
        let key = LayoutKey {
            text: text.to_owned(),
            metrics: [size, width, line, spacing].map(f64::to_bits),
            color: color.to_srgb().map(f32::to_bits),
            weight,
            mono,
            light: self.light,
            zh: self.zh,
        };
        if let Some(layout) = self.cache.shaped.get(&key) {
            return Some(Rc::clone(layout));
        }
        if self.cache.shaped.len() > 2048 {
            self.cache.shaped.clear();
        }
        let tracking = spacing * size;
        let family = if mono {
            "Website Mono, Website Sans, Website CJK"
        } else {
            "Website Sans, Website CJK"
        };
        let style = TextStyle {
            family: Some(family.into()),
            tracking,
            weight,
            font_size: size,
            color,
            line_height: line / size,
            ..Default::default()
        };
        let shaping = TextShaping {
            optical_sizing: !mono,
            ..Default::default()
        };
        match self
            .fonts
            .layout_with_shaping(text, &style, shaping, Some(width.max(1.)))
        {
            Ok(layout) => {
                let layout = Rc::new(layout);
                self.cache.shaped.insert(key, Rc::clone(&layout));
                Some(layout)
            }
            Err(e) => {
                self.failure = Some(format!("Text layout failed for {text}: {e}"));
                None
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Mirror the individual text metrics shared by measurement and drawing"
    )]
    pub(super) fn measure(
        &mut self,
        text: &str,
        size: f64,
        weight: u16,
        width: f64,
        line: f64,
        mono: bool,
    ) -> (f64, f64) {
        self.layout(text, size, weight, width, line, mono, self.colors.ink)
            .map_or((0., 0.), |l| (l.size().width(), l.size().height()))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Mirror the individual text metrics shared by measurement and drawing"
    )]
    pub(super) fn text(
        &mut self,
        b: Box2,
        text: &str,
        size: f64,
        weight: u16,
        color: Ink,
        line: f64,
        mono: bool,
    ) -> f64 {
        self.tracked_text(
            b,
            text,
            size,
            weight,
            color,
            line,
            mono,
            self.spacing(size, weight, mono),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Mirror the individual text metrics shared by measurement and drawing"
    )]
    pub(super) fn tracked_text(
        &mut self,
        b: Box2,
        text: &str,
        size: f64,
        weight: u16,
        color: Ink,
        line: f64,
        mono: bool,
        spacing: f64,
    ) -> f64 {
        let Some(layout) = self.tracked_layout(text, size, weight, b.w, line, mono, color, spacing)
        else {
            return 0.;
        };
        let height = layout.size().height();
        if self.visible(Box2::new(b.x, b.y, b.w, height)) {
            self.glyphs(&layout, Point::new(b.x, b.y));
        }
        height
    }

    pub(super) fn label(&mut self, b: Box2, text: &str, size: f64, weight: u16, color: Ink) {
        if !self.visible(b) {
            return;
        }
        if let Some(layout) = self.layout(text, size, weight, 100_000., size * 1.25, false, color) {
            let x = b.x + (b.w - layout.size().width()) / 2.;
            let y = b.y + (b.h - layout.size().height()) / 2.;
            self.glyphs(&layout, Point::new(x, y));
        }
    }

    pub(super) fn glyphs(&mut self, layout: &Rc<TextLayout>, at: Point) {
        self.selectable(layout, at);
        let scale = Affine::new([self.scale, 0., 0., self.scale, 0., 0.]);
        match self.fonts.glyph_draws(layout, at, scale) {
            Ok(draws) => {
                for draw in draws {
                    let primitive = match draw {
                        GlyphDraw::Image(i) => {
                            let image = if self.light {
                                i.image
                            } else {
                                self.cache.dark_mask(i.image)
                            };
                            Primitive::Image(i.rect, image)
                        }
                        GlyphDraw::Vector(g) => Primitive::Glyph(g),
                        GlyphDraw::Path(path, c) => {
                            Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(c))
                        }
                    };
                    self.primitive(primitive);
                }
            }
            Err(error) => self.failure = Some(error.to_string()),
        }
    }

    pub(super) fn icon(&mut self, b: Box2, name: &str, color: Ink) {
        if !self.visible(b) || name.is_empty() {
            return;
        }
        let filled = name.starts_with("fill:");
        let path = self.data["icons"][name]
            .as_str()
            .unwrap_or_else(|| name.trim_start_matches("fill:"));
        let units = if path == name || filled { 16. } else { 24. };
        let Ok(shape) = BezierPath::from_svg_path(path) else {
            return;
        };
        let scope = self.scope();
        let matrix = Affine::new([b.w / units, 0., 0., b.h / units, b.x, b.y]);
        let id = self.add(NodeKind::Transform(matrix));
        self.stack.push((id, scope.1));
        let ink = Brush::Solid(color);
        self.primitive(if matches!(name, "github" | "x") || filled {
            Primitive::FillPath(shape, FillRule::EvenOdd, ink)
        } else {
            Primitive::StrokePath(
                shape,
                StrokeStyle::round(if units == 16. { 1.4 } else { 1.75 }),
                ink,
            )
        });
        self.pop();
    }
}
