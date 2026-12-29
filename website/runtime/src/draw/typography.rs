//! Shape once for measurement and drawing using the bundled variable fonts.
use super::{Box2, Ink, Paint};
use oxiview::{
    Affine, Point,
    text::{GlyphDraw, TextLayout, TextStyle},
    window::{BezierPath, Brush, FillRule, NodeKind, Primitive, StrokeStyle},
};
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Layouts(std::collections::HashMap<LayoutKey, Rc<TextLayout>>);

#[derive(Eq, PartialEq, Hash)]
struct LayoutKey {
    text: String,
    metrics: [u64; 3],
    color: [u32; 4],
    weight: u16,
    mono: bool,
    light: bool,
    zh: bool,
}

impl Paint<'_> {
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
        let key = LayoutKey {
            text: text.to_owned(),
            metrics: [size, width, line].map(f64::to_bits),
            color: color.to_srgb().map(f32::to_bits),
            weight,
            mono,
            light: self.light,
            zh: self.zh,
        };
        if let Some(layout) = self.cache.0.get(&key) {
            return Some(Rc::clone(layout));
        }
        if self.cache.0.len() > 2048 {
            self.cache.0.clear();
        }
        let tracking = if mono || self.zh && text.contains(|c: char| !c.is_ascii()) {
            0.
        } else if size >= 44. {
            -0.064 * size
        } else if size >= 24. {
            -0.044 * size
        } else if weight >= 550 {
            -0.025 * size
        } else {
            -0.01 * size
        };
        let family = if mono {
            "Website Mono, Website Sans, Website CJK"
        } else {
            "Website Sans, Website CJK"
        };
        let style = TextStyle {
            family: Some(family.into()),
            tracking,
            weight: if self.light {
                weight
            } else {
                weight.saturating_sub(25)
            },
            font_size: size,
            color,
            line_height: line / size,
            ..Default::default()
        };
        match self.fonts.layout(text, &style, Some(width.max(1.))) {
            Ok(layout) => {
                let layout = Rc::new(layout);
                self.cache.0.insert(key, Rc::clone(&layout));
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
        let Some(layout) = self.layout(text, size, weight, b.w, line, mono, color) else {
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

    fn glyphs(&mut self, layout: &TextLayout, at: Point) {
        let scale = Affine::new([self.scale, 0., 0., self.scale, 0., 0.]);
        match self.fonts.glyph_draws(layout, at, scale) {
            Ok(draws) => {
                for draw in draws {
                    self.primitive(match draw {
                        GlyphDraw::Image(i) => Primitive::Image(i.rect, i.image),
                        GlyphDraw::Vector(g) => Primitive::Glyph(g),
                        GlyphDraw::Path(path, c) => {
                            Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(c))
                        }
                    });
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
