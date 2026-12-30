mod inline;

use oxiview_base::{Affine, BezierPath, Color, CornerRadii, PathCommand, Point, Rect};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::linear::{LinearMetrics as Metrics, LinearPalette, TypeRole};
use oxiview_text::{
    Error, GlyphDraw, RichText, TextAlign, TextDecorationKind, TextLayout, TextShaping, TextStyle,
    TextSystem,
};
use std::sync::Arc;

use super::{
    Block, BlockKind, CellAlignment, Diagnostic, Graphic, GraphicContent, ListItem,
    PreviewDocument, Table,
};

use crate::view::typography;

const PADDING_TOP: f64 = Metrics::SPACE_6;
const BLOCK_GAP: f64 = Metrics::SPACE_4;

fn shaping(role: TypeRole) -> TextShaping {
    let metrics = role.metrics();
    TextShaping {
        tracking: metrics.tracking,
        tabular_nums: metrics.tabular_nums,
        ..Default::default()
    }
}

#[derive(Clone)]
enum Paint {
    Text(TextLayout),
    Code {
        layout: TextLayout,
        background: Color,
        horizontal_padding: f64,
    },
    Graphic(Arc<Graphic>, f64),
    Primitive(Primitive),
}

struct Item {
    bounds: Rect,
    paint: Paint,
}

/// Native preview measurements for one document revision and viewport width.
pub struct PreviewLayout {
    height: f64,
    foreground: Color,
    items: Vec<Item>,
}

impl PreviewDocument {
    /// Measures the document at the viewport's full logical width, including padding.
    pub fn layout(&self, text: &mut TextSystem, width: f64) -> Result<PreviewLayout, Error> {
        self.layout_with_palette(text, width, LinearPalette::light())
    }

    /// Measures preview content with the supplied Linear Precision appearance.
    pub(crate) fn layout_with_palette(
        &self,
        text: &mut TextSystem,
        width: f64,
        palette: LinearPalette,
    ) -> Result<PreviewLayout, Error> {
        if !width.is_finite() || width < 0.0 {
            return Err(Error::InvalidInput);
        }
        if width == 0.0 || self.blocks.is_empty() {
            return Ok(PreviewLayout {
                height: 0.0,
                foreground: palette.text_primary,
                items: Vec::new(),
            });
        }
        let inset = (width * 0.09).min(Metrics::COMFORTABLE_PADDING_MAX);
        let content = (width - 2.0 * inset).clamp(1.0, 760.0);
        let mut measure = Measure {
            items: Vec::new(),
            text,
            diagnostics: &self.diagnostics,
            palette,
        };
        let bottom = measure.blocks(&self.blocks, (width - content) * 0.5, PADDING_TOP, content)?;
        Ok(PreviewLayout {
            height: bottom + PADDING_TOP,
            foreground: palette.text_primary,
            items: measure.items,
        })
    }
}

impl PreviewLayout {
    /// Full height of the document in logical pixels.
    pub fn height(&self) -> f64 {
        self.height
    }

    /// Generates viewport-relative logical draws, culling invisible content.
    ///
    /// Attach the primitives below a Scene clip using the supplied viewport.
    /// Scale is the current logical-to-device scale and selects native glyph
    /// rasterization without changing placement or scroll measurements.
    pub fn primitives(
        &self,
        text: &mut TextSystem,
        viewport: Rect,
        scroll_y: f64,
        scale: f64,
    ) -> Result<Vec<Primitive>, Error> {
        self.primitives_in_scene(text, viewport, scroll_y, scale, Point::default())
    }

    /// Renders local draws that the scene will translate by the pane's window origin.
    pub(crate) fn primitives_in_scene(
        &self,
        text: &mut TextSystem,
        viewport: Rect,
        scroll_y: f64,
        scale: f64,
        window_origin: Point,
    ) -> Result<Vec<Primitive>, Error> {
        let device_x = window_origin.x() * scale;
        let device_y = window_origin.y() * scale;
        if !viewport.edges().into_iter().all(f64::is_finite)
            || ![scroll_y, scale, device_x, device_y]
                .into_iter()
                .all(f64::is_finite)
            || scale <= 0.0
        {
            return Err(Error::InvalidInput);
        }
        let size = viewport.size();
        if size.width() <= 0.0 || size.height() <= 0.0 {
            return Ok(Vec::new());
        }
        let scroll_y = scroll_y.clamp(0.0, (self.height - size.height()).max(0.0));
        let offset = Point::new(viewport.origin().x(), viewport.origin().y() - scroll_y);
        let device = Affine::new([scale, 0.0, 0.0, scale, device_x, device_y]);
        let bottom = scroll_y + size.height();
        let mut primitives = Vec::new();
        for item in &self.items {
            let [x0, y0, x1, y1] = item.bounds.edges();
            // Leave a small allowance for italic ink and font accent overhangs.
            if y1 + 3.0 < scroll_y || y0 - 3.0 > bottom || x1 + 3.0 < 0.0 || x0 - 3.0 > size.width()
            {
                continue;
            }
            let origin = Point::new(x0 + offset.x(), y0 + offset.y());
            match &item.paint {
                Paint::Text(layout) => paint_text(text, layout, origin, device, &mut primitives)?,
                Paint::Code {
                    layout,
                    background,
                    horizontal_padding,
                } => {
                    primitives.push(Primitive::Fill(
                        map_rect(item.bounds, offset, 1.0),
                        CornerRadii::uniform(Metrics::RADIUS_SM),
                        Brush::Solid(*background),
                    ));
                    let text_origin = Point::new(
                        origin.x() + horizontal_padding,
                        origin.y() + Metrics::SPACE_1 * 0.5,
                    );
                    paint_text(text, layout, text_origin, device, &mut primitives)?;
                }
                Paint::Graphic(graphic, scale) => match &graphic.content {
                    GraphicContent::Raster(image) => primitives.push(Primitive::Image(
                        map_rect(item.bounds, offset, 1.0),
                        image.clone(),
                    )),
                    GraphicContent::Diagram(image) => {
                        let bounds = map_rect(item.bounds, offset, 1.0);
                        // Keep transparent parts of a light diagram on the surface
                        // that its labels and connecting lines were designed for.
                        primitives.push(Primitive::Fill(
                            bounds,
                            CornerRadii::default(),
                            Brush::Solid(LinearPalette::light().elevated),
                        ));
                        primitives.push(Primitive::Image(bounds, image.clone()));
                    }
                    GraphicContent::Math(math) => {
                        for primitive in math {
                            let color = primitive.inherits_foreground.then_some(self.foreground);
                            primitives.push(map_primitive(&primitive.draw, origin, *scale, color)?);
                        }
                    }
                },
                Paint::Primitive(primitive) => {
                    primitives.push(map_primitive(primitive, offset, 1.0, None)?);
                }
            }
        }
        Ok(primitives)
    }
}

struct Measure<'a> {
    items: Vec<Item>,
    text: &'a mut TextSystem,
    diagnostics: &'a [Diagnostic],
    palette: LinearPalette,
}

impl Measure<'_> {
    fn blocks(&mut self, blocks: &[Block], x: f64, y: f64, width: f64) -> Result<f64, Error> {
        let mut bottom = y;
        for (index, block) in blocks.iter().enumerate() {
            if index != 0 {
                bottom += BLOCK_GAP;
            }
            bottom = self.block(block, x, bottom, width)?;
        }
        Ok(bottom)
    }

    fn block(&mut self, block: &Block, x: f64, y: f64, width: f64) -> Result<f64, Error> {
        match &block.kind {
            BlockKind::Paragraph(inlines) => {
                let role = TypeRole::BodyMd;
                let style = typography(role, self.palette.text_primary);
                let paragraph = self.layout_paragraph(inlines, &style, role, width)?;
                let height = paragraph.height;
                self.paragraph(paragraph, x, y);
                Ok(y + height)
            }
            BlockKind::Heading(level, inlines) => {
                let role = match level {
                    1 => TypeRole::DisplayLg,
                    2 => TypeRole::HeadlineLg,
                    3 | 4 => TypeRole::HeadlineMd,
                    _ => TypeRole::TitleSm,
                };
                let style = typography(role, self.palette.text_primary);
                let top = y + if *level == 1 { 0.0 } else { Metrics::SPACE_1 };
                let paragraph = self.layout_paragraph(inlines, &style, role, width)?;
                let bottom = top + paragraph.height;
                self.paragraph(paragraph, x, top);
                Ok(bottom)
            }
            BlockKind::Code(code) => self.code(code, x, y, width),
            BlockKind::Quote(children) => self.quote(children, x, y, width),
            BlockKind::List(start, items) => self.list(*start, items, x, y, width),
            BlockKind::Table(table) => self.table(table, x, y, width),
            BlockKind::Rule => {
                self.rectangle(
                    Rect::new(x, y + 4.0, x + width, y + 5.0),
                    0.0,
                    self.palette.border_subtle,
                );
                Ok(y + 9.0)
            }
            BlockKind::Graphic { graphic, math } => {
                let em = if *math { 21.0 } else { 1.0 };
                let piece = inline::Piece::graphic(graphic.clone(), em, width);
                let left = x + (width - piece.size.width()).max(0.0) * 0.5;
                let bottom = y + piece.size.height() + 3.0;
                self.piece(piece, Point::new(left, y + 3.0));
                Ok(bottom + 3.0)
            }
            BlockKind::Diagnostic(index) => self.diagnostic(*index, x, y, width),
        }
    }

    fn code(&mut self, code: &str, x: f64, y: f64, width: f64) -> Result<f64, Error> {
        let start = self.items.len();
        let role = TypeRole::CodeMd;
        let style = typography(role, self.palette.text_primary);
        let inset = (width * 0.12).min(Metrics::SPACE_3);
        let mut bottom = y + Metrics::SPACE_3;
        for line in code.split('\n') {
            let line = line.trim_end_matches('\r');
            let height = self.text(
                line,
                &style,
                role,
                Point::new(x + inset, bottom),
                (width - inset * 2.0).max(1.0),
            )?;
            bottom += height.max(style.font_size * style.line_height);
        }
        bottom += Metrics::SPACE_3;
        self.items.insert(
            start,
            rectangle(
                Rect::new(x, y, x + width, bottom),
                Metrics::RADIUS_BASE,
                self.palette.container,
            ),
        );
        Ok(bottom)
    }

    fn quote(&mut self, children: &[Block], x: f64, y: f64, width: f64) -> Result<f64, Error> {
        let start = self.items.len();
        let inset = (width * 0.15).min(17.0);
        let bottom =
            self.blocks(children, x + inset, y + 8.0, (width - inset * 2.0).max(1.0))? + 8.0;
        self.items.insert(
            start,
            rectangle(
                Rect::new(x, y, x + width, bottom),
                Metrics::RADIUS_SM,
                self.palette.base,
            ),
        );
        self.rectangle(
            Rect::new(x, y, x + 3.0_f64.min(width), bottom),
            1.5,
            self.palette.text_secondary,
        );
        Ok(bottom)
    }

    fn list(
        &mut self,
        start: Option<u64>,
        items: &[ListItem],
        x: f64,
        y: f64,
        width: f64,
    ) -> Result<f64, Error> {
        let role = TypeRole::BodyMd;
        let style = typography(role, self.palette.text_secondary);
        let ordinal = start.map_or(0, |start| start.saturating_add(items.len() as u64));
        let label_width = if start.is_some() {
            self.text
                .layout(&format!("{ordinal}."), &style, None)?
                .size()
                .width()
                + 10.0
        } else {
            27.0
        };
        let indent = label_width.max(27.0).min(width * 0.45);
        let mut bottom = y;
        for (index, item) in items.iter().enumerate() {
            if index != 0 {
                bottom += 5.0;
            }
            if let Some(checked) = item.task {
                self.checkbox(x + 2.0, bottom + 5.0, checked)?;
            } else {
                let label = start.map_or_else(
                    || "•".into(),
                    |start| format!("{}.", start.saturating_add(index as u64)),
                );
                self.text(
                    &label,
                    &style,
                    role,
                    Point::new(x + 1.0, bottom),
                    indent.max(1.0),
                )?;
            }
            let next = self.blocks(&item.blocks, x + indent, bottom, (width - indent).max(1.0))?;
            bottom = next.max(bottom + role.metrics().line_height);
        }
        Ok(bottom)
    }

    fn checkbox(&mut self, x: f64, y: f64, checked: bool) -> Result<(), Error> {
        let bounds = Rect::new(x, y, x + 13.0, y + 13.0);
        if checked {
            self.rectangle(bounds, Metrics::RADIUS_SM, self.palette.accent);
            let points = [
                (2.8, 6.5),
                (4.0, 5.5),
                (5.7, 7.6),
                (9.3, 3.9),
                (10.4, 4.9),
                (5.6, 9.9),
            ];
            let vertices = points.map(|(dx, dy)| Point::new(x + dx, y + dy));
            let mut commands = vec![PathCommand::MoveTo(vertices[0])];
            commands.extend(vertices[1..].iter().copied().map(PathCommand::LineTo));
            commands.push(PathCommand::Close);
            self.items.push(Item {
                bounds,
                paint: Paint::Primitive(Primitive::FillPath(
                    BezierPath::new(commands).map_err(|_| Error::InvalidInput)?,
                    oxiview_scene::FillRule::NonZero,
                    Brush::Solid(self.palette.on_accent),
                )),
            });
        } else {
            self.items.push(Item {
                bounds,
                paint: Paint::Primitive(Primitive::Stroke(
                    bounds,
                    CornerRadii::uniform(Metrics::RADIUS_SM),
                    Metrics::BORDER_WIDTH,
                    Brush::Solid(self.palette.border_strong),
                )),
            });
        }
        Ok(())
    }

    fn table(&mut self, table: &Table, x: f64, y: f64, width: f64) -> Result<f64, Error> {
        let columns = table.alignments.len();
        if columns == 0 {
            return Ok(y);
        }
        let cell_width = width / columns as f64;
        let inset = (cell_width * 0.14).min(10.0);
        let mut top = y + 1.0;
        for (index, row) in table.rows.iter().enumerate() {
            let mut height = 20.0_f64;
            let mut cells = Vec::new();
            let role = if index == 0 {
                TypeRole::LabelSm
            } else {
                TypeRole::BodySm
            };
            for (runs, alignment) in row.iter().zip(&table.alignments) {
                let style = TextStyle {
                    align: match alignment {
                        CellAlignment::Start => TextAlign::Start,
                        CellAlignment::Center => TextAlign::Center,
                        CellAlignment::End => TextAlign::End,
                    },
                    ..typography(role, self.palette.text_primary)
                };
                let cell =
                    self.layout_paragraph(runs, &style, role, (cell_width - inset * 2.0).max(1.0))?;
                height = height.max(cell.height);
                cells.push(cell);
            }
            let bottom = top + height + 13.0;
            if index == 0 || index % 2 == 0 {
                let fill = if index == 0 {
                    self.palette.container
                } else {
                    self.palette.base
                };
                self.rectangle(Rect::new(x, top, x + width, bottom), 0.0, fill);
            }
            for (column, cell) in cells.into_iter().enumerate() {
                self.paragraph(cell, x + column as f64 * cell_width + inset, top + 6.0);
            }
            self.rectangle(
                Rect::new(x, bottom - 1.0, x + width, bottom),
                0.0,
                self.palette.border_subtle,
            );
            top = bottom;
        }
        self.rectangle(
            Rect::new(x, y, x + width, y + 1.0),
            0.0,
            self.palette.border_subtle,
        );
        for column in 0..=columns {
            let left = (x + column as f64 * cell_width).min(x + width - 1.0);
            self.rectangle(
                Rect::new(left, y, left + 1.0, top),
                0.0,
                self.palette.border_subtle,
            );
        }
        Ok(top)
    }

    fn diagnostic(&mut self, index: usize, x: f64, y: f64, width: f64) -> Result<f64, Error> {
        let Some(diagnostic) = self.diagnostics.get(index) else {
            return Ok(y);
        };
        let start = self.items.len();
        let role = TypeRole::BodySm;
        let style = typography(role, self.palette.text_primary);
        let inset = (width * 0.12).min(Metrics::SPACE_3);
        let height = self.text(
            &format!("Preview error: {diagnostic}"),
            &style,
            role,
            Point::new(x + inset, y + Metrics::SPACE_2),
            (width - inset * 2.0).max(1.0),
        )?;
        let bottom = y + height + Metrics::SPACE_4;
        self.items.insert(
            start,
            rectangle(
                Rect::new(x, y, x + width, bottom),
                Metrics::RADIUS_BASE,
                self.palette.error_bg,
            ),
        );
        self.rectangle(
            Rect::new(
                x,
                y,
                x + Metrics::SELECTION_INDICATOR_WIDTH.min(width),
                bottom,
            ),
            Metrics::BORDER_WIDTH,
            self.palette.error,
        );
        Ok(bottom)
    }

    fn layout_paragraph(
        &mut self,
        runs: &[super::Inline],
        style: &TextStyle,
        role: TypeRole,
        width: f64,
    ) -> Result<inline::Paragraph, Error> {
        inline::paragraph(
            self.text,
            runs,
            self.diagnostics,
            inline::ParagraphStyle {
                text: style,
                shaping: shaping(role),
            },
            self.palette,
            width,
        )
    }

    fn paragraph(&mut self, paragraph: inline::Paragraph, x: f64, mut y: f64) {
        for line in paragraph.lines {
            let mut left = x + line.offset;
            for piece in line.pieces {
                let top = y + line.baseline - piece.baseline;
                let width = piece.size.width();
                self.piece(piece, Point::new(left, top));
                left += width;
            }
            y += line.height;
        }
    }

    fn piece(&mut self, piece: inline::Piece, origin: Point) {
        self.items.push(Item {
            bounds: Rect::from_origin_size(origin, piece.size),
            paint: piece.paint,
        });
    }

    fn text(
        &mut self,
        value: &str,
        style: &TextStyle,
        role: TypeRole,
        origin: Point,
        width: f64,
    ) -> Result<f64, Error> {
        let layout = self.text.layout_rich_with_shaping(
            &RichText::plain(value),
            style,
            shaping(role),
            Some(width),
        )?;
        let size = layout.size();
        self.items.push(Item {
            bounds: Rect::from_origin_size(origin, size),
            paint: Paint::Text(layout),
        });
        Ok(size.height())
    }

    fn rectangle(&mut self, bounds: Rect, radius: f64, color: Color) {
        self.items.push(rectangle(bounds, radius, color));
    }
}

fn rectangle(bounds: Rect, radius: f64, color: Color) -> Item {
    Item {
        bounds,
        paint: Paint::Primitive(Primitive::Fill(
            bounds,
            CornerRadii::uniform(radius),
            Brush::Solid(color),
        )),
    }
}

fn paint_text(
    system: &mut TextSystem,
    layout: &TextLayout,
    origin: Point,
    device: Affine,
    primitives: &mut Vec<Primitive>,
) -> Result<(), Error> {
    let decorations = |kind| {
        layout
            .decorations()
            .filter(move |decoration| decoration.kind == kind)
            .map(|decoration| {
                Primitive::Fill(
                    map_rect(decoration.rect, origin, 1.0),
                    CornerRadii::default(),
                    Brush::Solid(decoration.color),
                )
            })
    };
    primitives.extend(decorations(TextDecorationKind::Underline));
    primitives.extend(system.glyph_draws(layout, origin, device)?.into_iter().map(
        |draw| match draw {
            GlyphDraw::Image(glyph) => Primitive::Image(glyph.rect, glyph.image),
            GlyphDraw::Vector(glyph) => Primitive::Glyph(glyph),
            GlyphDraw::Path(path, color) => {
                Primitive::FillPath(path, oxiview_scene::FillRule::NonZero, Brush::Solid(color))
            }
        },
    ));
    primitives.extend(decorations(TextDecorationKind::Strikethrough));
    Ok(())
}

fn map_rect(rect: Rect, offset: Point, scale: f64) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    Rect::new(
        left * scale + offset.x(),
        top * scale + offset.y(),
        right * scale + offset.x(),
        bottom * scale + offset.y(),
    )
}

fn map_brush(brush: &Brush, offset: Point, scale: f64, foreground: Option<Color>) -> Brush {
    let point = |point: Point| {
        Point::new(
            point.x() * scale + offset.x(),
            point.y() * scale + offset.y(),
        )
    };
    match brush {
        Brush::Solid(color) => Brush::Solid(foreground.unwrap_or(*color)),
        Brush::LinearGradient(start, end, stops) => {
            Brush::LinearGradient(point(*start), point(*end), stops.clone())
        }
        Brush::RadialGradient {
            start_center,
            start_radius,
            end_center,
            end_radius,
            stops,
        } => Brush::RadialGradient {
            start_center: point(*start_center),
            start_radius: start_radius * scale,
            end_center: point(*end_center),
            end_radius: end_radius * scale,
            stops: stops.clone(),
        },
        Brush::SweepGradient {
            center,
            start_angle,
            end_angle,
            stops,
        } => Brush::SweepGradient {
            center: point(*center),
            start_angle: *start_angle,
            end_angle: *end_angle,
            stops: stops.clone(),
        },
    }
}

fn map_primitive(
    primitive: &Primitive,
    offset: Point,
    scale: f64,
    foreground: Option<Color>,
) -> Result<Primitive, Error> {
    let point = |point: Point| {
        Point::new(
            point.x() * scale + offset.x(),
            point.y() * scale + offset.y(),
        )
    };
    let rect = |rect| map_rect(rect, offset, scale);
    let radii = |radii: CornerRadii| {
        let [tl, tr, br, bl] = radii.values().map(|radius| radius * scale);
        CornerRadii::new(tl, tr, br, bl)
    };
    let brush = |brush: &Brush| map_brush(brush, offset, scale, foreground);
    let map_path = |path: &BezierPath| -> Result<BezierPath, Error> {
        let commands = path
            .commands()
            .iter()
            .map(|command| match *command {
                PathCommand::MoveTo(p) => PathCommand::MoveTo(point(p)),
                PathCommand::LineTo(p) => PathCommand::LineTo(point(p)),
                PathCommand::QuadTo(a, b) => PathCommand::QuadTo(point(a), point(b)),
                PathCommand::CubicTo(a, b, c) => PathCommand::CubicTo(point(a), point(b), point(c)),
                PathCommand::Close => PathCommand::Close,
            })
            .collect();
        BezierPath::new(commands).map_err(|_| Error::InvalidInput)
    };
    Ok(match primitive {
        Primitive::BackdropGroup(group) => {
            let mut mapped = group.clone();
            mapped.sigma *= scale.abs();
            mapped.panes = group
                .panes
                .iter()
                .map(|&(r, c)| (rect(r), radii(c)))
                .collect();
            Primitive::BackdropGroup(mapped)
        }
        Primitive::BackdropBlur {
            rect: value,
            radii: corners,
            sigma,
        } => Primitive::BackdropBlur {
            rect: rect(*value),
            radii: radii(*corners),
            sigma: sigma * scale.abs(),
        },
        Primitive::MaskedBackdropBlur {
            rect: value,
            radii: corners,
            sigma,
            mask,
        } => Primitive::MaskedBackdropBlur {
            rect: rect(*value),
            radii: radii(*corners),
            sigma: sigma * scale.abs(),
            mask: brush(mask),
        },
        Primitive::Fill(value, corners, color) => {
            Primitive::Fill(rect(*value), radii(*corners), brush(color))
        }
        Primitive::Stroke(value, corners, width, color) => {
            Primitive::Stroke(rect(*value), radii(*corners), width * scale, brush(color))
        }
        Primitive::Image(value, image) => Primitive::Image(rect(*value), image.clone()),
        Primitive::ExternalTexture(value, texture) => {
            Primitive::ExternalTexture(rect(*value), texture.clone())
        }
        Primitive::FillPath(path, rule, color) => {
            Primitive::FillPath(map_path(path)?, *rule, brush(color))
        }
        Primitive::StrokePath(path, style, color) => Primitive::StrokePath(
            map_path(path)?,
            oxiview_scene::StrokeStyle {
                width: style.width * scale,
                ..*style
            },
            brush(color),
        ),
        Primitive::Glyph(glyph) => {
            let mut glyph = glyph.clone();
            glyph.origin = point(glyph.origin);
            glyph.size *= scale as f32;
            glyph.color = foreground.unwrap_or(glyph.color);
            Primitive::Glyph(glyph)
        }
    })
}
