//! Bounds isolated filter surfaces in device pixels before any GPU work.
//! Coordinates stay in the root canvas until each pass selects its attachment.

use super::{
    Backend, EncodedOperation, EncodedScene, Error, GaussianKernel, Item, PixelSize, Primitive,
    Region, Tiles, affine, invalid, kurbo, visible_region,
};
use oxiview_scene::{PathCommand, ResolvedClip, StrokeJoin};

#[derive(Default)]
pub(crate) struct Layout {
    groups: Vec<Group>,
    next: usize,
    skip_until: usize,
}

struct Group {
    parent: Option<usize>,
    area: Option<kurbo::Rect>,
    halo: [f64; 2],
    hidden: bool,
    next_item: usize,
    next_group: usize,
}

impl Group {
    fn add(&mut self, rect: kurbo::Rect) {
        if !rect.is_zero_area() {
            self.area = Some(self.area.map_or(rect, |area| area.union(rect)));
        }
    }
}

impl Backend {
    pub(super) fn plan_layers(
        &mut self,
        scene: &EncodedScene,
        tiles: &Tiles,
        size: PixelSize,
    ) -> Result<(), Error> {
        self.layers.groups.clear();
        self.layers.next = 0;
        self.layers.skip_until = 0;
        let mut active = None;
        let viewport = Region::full(size).rect();
        for (index, item) in tiles.items(scene, 0).enumerate() {
            let groups = &mut self.layers.groups;
            match item {
                Item::Operation(EncodedOperation::EndLayer) => {
                    let id = active.ok_or_else(|| invalid("unbalanced filter layer"))?;
                    let next_group = groups.len();
                    let group: &mut Group = &mut groups[id];
                    group.next_item = index + 1;
                    group.next_group = next_group;
                    active = group.parent;
                    if let Some(area) = group.area {
                        let [dx, dy] = group.halo;
                        let rect = area.inflate(dx, dy).intersect(viewport);
                        group.area = Some(rect);
                        if let Some(parent) = active {
                            groups[parent].add(rect);
                        }
                    }
                }
                Item::Operation(
                    op @ (EncodedOperation::BeginLayer { .. }
                    | EncodedOperation::BeginAlphaMask { .. }
                    | EncodedOperation::BeginLayerBlur { .. }),
                ) => {
                    let hidden =
                        active.is_some_and(|i| groups[i].hidden) || super::invisible(size, op)?;
                    let halo = match op {
                        EncodedOperation::BeginLayerBlur {
                            sigma, transform, ..
                        } => GaussianKernel::for_transform(sigma, *transform)
                            .map(|k| k.radius() as f64),
                        _ => [0.; 2],
                    };
                    groups.push(Group {
                        parent: active,
                        area: None,
                        halo,
                        hidden,
                        next_item: 0,
                        next_group: 0,
                    });
                    active = Some(groups.len() - 1);
                }
                item => {
                    if let Some(id) = active
                        && !groups[id].hidden
                        && groups[id].area != Some(viewport)
                        && let Some(ink) = self.item_bounds(size, item)?
                    {
                        self.layers.groups[id].add(ink);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn item_bounds(
        &self,
        size: PixelSize,
        item: Item<'_>,
    ) -> Result<Option<kurbo::Rect>, Error> {
        let clips = match item {
            Item::Cached(tile, boundary) if tile.view.is_some() => {
                &boundary.clips[boundary.filter_clip_count..]
            }
            Item::Operation(EncodedOperation::Draw {
                primitive: Primitive::MaskedBackdropBlur { mask, .. },
                ..
            }) if super::transparent(mask) => return Ok(None),
            Item::Operation(EncodedOperation::Draw { clips, .. }) => clips,
            _ => return Ok(None),
        };
        let Some(clip) = visible_region(size, clips.iter())? else {
            return Ok(None);
        };
        let ink = match item {
            Item::Cached(tile, _) => Some(tile.bounds),
            Item::Operation(EncodedOperation::Draw {
                primitive,
                transform,
                ..
            }) => {
                let matrix = affine(transform.coefficients())?;
                if let Primitive::Glyph(glyph) = primitive {
                    self.glyphs.ink_bounds(glyph, matrix)?
                } else {
                    bounds(primitive, matrix)
                }
            }
            _ => return Ok(None),
        };
        // One transparent texel prevents Gaussian edge clamping from extending
        // interior ink. A real viewport edge still clamps as before.
        let bounds = clip.rect();
        let rect = ink.unwrap_or(bounds).expand().intersect(bounds);
        Ok((!rect.is_zero_area())
            .then(|| rect.inflate(1., 1.).intersect(Region::full(size).rect())))
    }
}

// Control polygons enclose every point of a Bézier, including the
// trimmed/dashed portions. Never stroke or flatten a path for visibility.
fn bounds(primitive: &Primitive, matrix: kurbo::Affine) -> Option<kurbo::Rect> {
    let rect = match primitive {
        Primitive::BackdropGroup(group) => {
            let [a, b, c, d] = group.bounds().edges();
            kurbo::Rect::new(a, b, c, d)
        }
        Primitive::Glyph(_) => return None,
        Primitive::FillPath(path, ..) => control_box(path.commands())?,
        Primitive::StrokePath(path, style, _) => {
            let radius = if style.join == StrokeJoin::Miter {
                style.width * style.miter_limit
            } else {
                style.width
            };
            control_box(path.commands())?.inflate(radius, radius)
        }
        Primitive::Fill(rect, ..)
        | Primitive::Image(rect, _)
        | Primitive::ExternalTexture(rect, _)
        | Primitive::BackdropBlur { rect, .. }
        | Primitive::MaskedBackdropBlur { rect, .. }
        | Primitive::Stroke(rect, ..) => {
            let [x0, y0, x1, y1] = rect.edges();
            let rect = kurbo::Rect::new(x0, y0, x1, y1).abs();
            if let Primitive::Stroke(_, _, width, _) = primitive {
                rect.inflate(width / 2., width / 2.)
            } else {
                rect
            }
        }
    };
    let ink = matrix.transform_rect_bbox(rect);
    [ink.x0, ink.y0, ink.x1, ink.y1]
        .iter()
        .all(|v| (*v as f32).is_finite())
        .then_some(ink)
}

fn control_box(commands: &[PathCommand]) -> Option<kurbo::Rect> {
    let PathCommand::MoveTo(first) = commands.first()? else {
        return None;
    };
    let mut rect = kurbo::Rect::new(first.x(), first.y(), first.x(), first.y());
    for command in commands {
        let mut add =
            |p: &oxiview_base::Point| rect = rect.union_pt(kurbo::Point::new(p.x(), p.y()));
        match command {
            PathCommand::MoveTo(p) | PathCommand::LineTo(p) => add(p),
            PathCommand::QuadTo(a, b) => {
                add(a);
                add(b);
            }
            PathCommand::CubicTo(a, b, c) => {
                add(a);
                add(b);
                add(c);
            }
            PathCommand::Close => {}
        }
    }
    Some(rect)
}

// Keep rounded or fractional boundaries on any draw touching the fringe.
// A fully interior draw needs no clip strips or path intersection.
pub(in crate::vector) fn visible_draw(
    area: Region,
    op: EncodedOperation<'_>,
) -> Result<Option<usize>, Error> {
    let EncodedOperation::Draw {
        primitive,
        transform,
        clips,
    } = op
    else {
        return Ok(Some(0));
    };
    let matrix = affine(transform.coefficients())?;
    if matrix.determinant() == 0. {
        return Ok(None);
    }
    visible_ink(area, bounds(primitive, matrix), clips)
}

pub(in crate::vector) fn visible_ink(
    area: Region,
    ink: Option<kurbo::Rect>,
    clips: &[ResolvedClip],
) -> Result<Option<usize>, Error> {
    let mut visible = area.rect();
    if let Some(rect) = ink {
        visible = visible.intersect(rect.expand().inflate(1., 1.));
        if visible.is_zero_area() {
            return Ok(None);
        }
    }
    if clips.is_empty() {
        return Ok(Some(0));
    }
    let mut inherited = 0;
    for (i, clip) in clips.iter().enumerate() {
        let (rect, radii) = super::geometry(&clip.shape);
        let [x0, y0, x1, y1] = rect.edges();
        super::super::checked([x0, y0, x1, y1])?;
        let transform = affine(clip.transform.coefficients())?;
        let [a, b, c, d, _, _] = transform.as_coeffs();
        if transform.determinant() == 0. {
            return Ok(None);
        }
        let outer = transform.transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs());
        if i == inherited && b == 0. && c == 0. {
            let radius = radii.values().into_iter().map(f64::abs).fold(0., f64::max);
            let dx = (visible.x0 - outer.x0).min(outer.x1 - visible.x1);
            let dy = (visible.y0 - outer.y0).min(outer.y1 - visible.y1);
            if dx >= 1. && dy >= 1. && (dx >= 1. + radius * a.abs() || dy >= 1. + radius * d.abs())
            {
                inherited += 1;
                continue;
            }
        }
        visible = visible.intersect(outer.expand());
        if visible.is_zero_area() {
            return Ok(None);
        }
    }
    Ok(Some(inherited))
}

impl Layout {
    pub(super) fn skip(&self, index: usize) -> bool {
        index < self.skip_until
    }

    pub(super) fn open(&mut self) -> Result<Option<Region>, Error> {
        let group = self
            .groups
            .get(self.next)
            .ok_or_else(|| invalid("missing filter bounds"))?;
        if let Some(rect) = group.area {
            self.next += 1;
            return Ok(Some(Region::from_rect(rect)));
        }
        self.next = group.next_group;
        self.skip_until = group.next_item;
        Ok(None)
    }
}

impl Region {
    pub(super) fn rect(self) -> kurbo::Rect {
        kurbo::Rect::new(
            f64::from(self.x),
            f64::from(self.y),
            f64::from(self.x + self.size.width),
            f64::from(self.y + self.size.height),
        )
    }

    pub(super) fn from_rect(rect: kurbo::Rect) -> Self {
        Self {
            x: rect.x0 as u32,
            y: rect.y0 as u32,
            size: PixelSize {
                width: rect.width() as u32,
                height: rect.height() as u32,
            },
        }
    }

    pub(super) fn intersection(self, other: Self) -> Option<Self> {
        let rect = self.rect().intersect(other.rect());
        (!rect.is_zero_area()).then(|| Self::from_rect(rect))
    }

    pub(super) fn relative_to(self, canvas: Self) -> Self {
        Self {
            x: self.x - canvas.x,
            y: self.y - canvas.y,
            ..self
        }
    }

    pub(super) fn shift(self) -> kurbo::Affine {
        kurbo::Affine::translate((-f64::from(self.x), -f64::from(self.y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_base::{Affine, CornerRadii, Rect};
    use oxiview_scene::Clip;

    #[test]
    fn clip_elision_keeps_rounded_edges_and_culls_only_separated_ink() -> Result<(), Error> {
        let view = Region::full(PixelSize {
            width: 2553,
            height: 1322,
        });
        let clips = [ResolvedClip {
            shape: Clip::RoundedRect(Rect::new(8., 8., 220., 160.), CornerRadii::uniform(18.)),
            transform: Affine::new([1., 0., 0., 1., 100.25, 12.5]),
        }];
        let prefix = |r| visible_ink(view, Some(r), &clips);
        assert_eq!(prefix(kurbo::Rect::new(120., 45., 177., 89.))?, Some(1));
        assert_eq!(prefix(kurbo::Rect::new(108., 25., 117., 37.))?, Some(0));
        assert_eq!(prefix(kurbo::Rect::new(280., 171., 318., 186.))?, Some(0));
        assert_eq!(prefix(kurbo::Rect::new(320., 0., 390., 60.))?, Some(0));
        assert_eq!(prefix(kurbo::Rect::new(325., 0., 390., 60.))?, None);
        assert_eq!(
            visible_ink(view, Some(kurbo::Rect::new(10., 1324., 64., 1450.)), &[])?,
            None
        );
        Ok(())
    }

    #[test]
    fn offscreen_endpoints_cannot_hide_a_curve_crossing_the_viewport() {
        use oxiview_base::Point;
        let commands = [
            PathCommand::MoveTo(Point::new(-20., 25.)),
            PathCommand::CubicTo(
                Point::new(120., 28.),
                Point::new(120., 73.),
                Point::new(-20., 75.),
            ),
        ];
        assert_eq!(
            control_box(&commands),
            Some(kurbo::Rect::new(-20., 25., 120., 75.))
        );
    }
}
