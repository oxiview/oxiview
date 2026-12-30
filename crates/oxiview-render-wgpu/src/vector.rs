//! Encodes vector fallback draws in painter order for the shared GPU device.

mod effects;
mod layer_cache;
mod raster_cache;
mod solids;
mod surface_cache;
pub(crate) use layer_cache::LayerCache;
pub use layer_cache::LayerCacheStats;
use layer_cache::{Item, Tile};

use crate::{
    Error, PixelSize,
    atlas::{Atlas, Frame, Source},
    encoding::{radii_fit, sdf_scale},
    glyph::GlyphPainter,
};
use oxiview_base::{Color, CornerRadii, GlyphKind, Point, Rect};
use oxiview_scene::{
    BlendMode, Brush, Clip, ColorStop, EncodedNode, EncodedOperation, EncodedScene, FillRule,
    PathCommand, Primitive, ResolvedClip, StrokeCap, StrokeDash, StrokeJoin, StrokeStyle,
};
use std::f64::consts::{FRAC_PI_2, PI};
use vello_gpu::{Image, RenderOptions, RenderTarget, RenderTargetConfig, kurbo, peniko};

pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(crate) fn needs_effects(scene: &EncodedScene) -> bool {
    scene.has_blurs() || scene.nodes.iter().any(|node| {
        matches!(node, EncodedNode::Draw { primitive, .. } if effects::fade_color(primitive).is_some())
    })
}

pub(crate) fn needs_vello(scene: &EncodedScene) -> bool {
    scene.has_repaint_boundaries()
        || scene.has_blurs()
        || scene.has_blend_modes()
        || scene.nodes.iter().any(|node| match node {
            EncodedNode::Draw {
                primitive,
                transform,
                clips,
            } => {
                let brush = match primitive {
                    Primitive::Fill(_, _, brush) | Primitive::Stroke(_, _, _, brush) => brush,
                    Primitive::BackdropGroup(_)
                    | Primitive::BackdropBlur { .. }
                    | Primitive::MaskedBackdropBlur { .. }
                    | Primitive::Image(..)
                    | Primitive::ExternalTexture(..)
                    | Primitive::Glyph(_)
                    | Primitive::FillPath(..)
                    | Primitive::StrokePath(..) => return true,
                };
                matches!(
                    brush,
                    Brush::RadialGradient { .. } | Brush::SweepGradient { .. }
                ) || sdf_scale(*transform).is_none()
                    || clips.iter().any(|clip| sdf_scale(clip.transform).is_none())
            }
            _ => false,
        })
}

#[derive(Clone, Copy)]
pub(crate) struct Target<'a> {
    pub(crate) view: &'a wgpu::TextureView,
    pub(crate) external: &'a crate::external::Registry,
    pub(crate) size: PixelSize,
}

#[derive(Clone, Copy)]
pub(crate) struct DeviceQueue<'a> {
    pub(crate) device: &'a wgpu::Device,
    pub(crate) queue: &'a wgpu::Queue,
}

pub(crate) struct Backend {
    renderer: vello_gpu::Renderer,
    resources: vello_gpu::Resources,
    scene: vello_gpu::Scene,
    glyphs: GlyphPainter,
    pub(crate) atlas: Atlas,
    filters: Option<crate::blur::Filters>,
    layers: effects::Layout,
    solids: solids::Batch,
    pub(crate) scratch: crate::blur::Pool,
}

impl Backend {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let (renderer, resources) = vello_gpu::Renderer::new(
            device,
            queue,
            &RenderTargetConfig {
                format: FORMAT,
                width: 1,
                height: 1,
            },
        );
        Self {
            renderer,
            resources,
            scene: vello_gpu::Scene::new(1, 1),
            glyphs: GlyphPainter::default(),
            atlas: Atlas::new(device),
            filters: None,
            layers: Default::default(),
            solids: Default::default(),
            scratch: Default::default(),
        }
    }

    pub(crate) fn encode(
        &mut self,
        gpu: DeviceQueue<'_>,
        cache: &mut LayerCache,
        encoder: &mut wgpu::CommandEncoder,
        input: &EncodedScene,
        target: Target<'_>,
    ) -> Result<(), Error> {
        let DeviceQueue { device, queue } = gpu;
        let Target {
            view,
            size,
            external,
        } = target;
        let width = u16::try_from(size.width).map_err(|_| Error::InvalidSize(size))?;
        let height = u16::try_from(size.height).map_err(|_| Error::InvalidSize(size))?;
        let tiles = self.prepare_tiles(gpu, cache, input, external, target)?;
        self.scene.reset_and_resize(width, height);
        self.glyphs.maintain();

        if cache.effects {
            return self.encode_effects(gpu, encoder, input, target, &tiles);
        }

        let mut nodes = input.nodes.as_slice();
        let mut options = RenderOptions::default();
        // Root blends sample Vello's intermediate layer. A target clear would
        // only reach the output attachment after that layer had been blended.
        while !input.has_blend_modes()
            && let Some((first, remaining)) = nodes.split_first()
            && let Some(color) = viewport_background(first, size)?
        {
            options.target_init =
                vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::Viewport {
                    color: peniko::color::AlphaColor::new(color),
                });
            nodes = remaining;
        }
        // Pin every atlas item referenced by the frame, including draws which have
        // not been translated yet. Texture writes precede submission of all draws.
        let mut frame = self
            .atlas
            .frame(nodes.iter().filter_map(source_key).collect());
        let mut paint = Paint {
            scene: &mut self.scene,
            atlas: &mut self.atlas,
            glyphs: &mut self.glyphs,
            frame: &mut frame,
            external,
            device,
            queue,
            shift: kurbo::Affine::IDENTITY,
        };
        let mut active_clips: &[ResolvedClip] = &[];
        let first_index = input.nodes.len() - nodes.len();
        for item in tiles.items(input, first_index) {
            match item {
                Item::Cached(tile, boundary) => {
                    let clips = &boundary.clips[boundary.filter_clip_count..];
                    let Some(inherited) = effects::visible_ink(
                        crate::blur::Region::full(size),
                        Some(tile.bounds),
                        clips,
                    )?
                    else {
                        continue;
                    };
                    let clips = &clips[inherited..];
                    paint.set_clips(active_clips, &[])?;
                    active_clips = &[];
                    paint.tile(tile, clips)?;
                }
                Item::Operation(op) => {
                    if let Some(inherited) =
                        effects::visible_draw(crate::blur::Region::full(size), op)?
                    {
                        paint.operation(op, &mut active_clips, inherited)?;
                    }
                }
            }
        }
        paint.set_clips(active_clips, &[])?;

        self.renderer
            .render(
                &self.scene,
                &mut self.resources,
                encoder,
                RenderTarget {
                    view,
                    depth_view: None,
                },
                &frame.bindings,
                options,
            )
            .map_err(|error| Error::SceneEncoding(error.to_string()))?;
        let counters = self.atlas.counters;
        tracing::trace!(target: "oxiview_render_wgpu",
            atlas_entries = self.atlas.resident_count(), atlas_hits = counters.hits,
            atlas_uploads = counters.uploads, atlas_evictions = counters.evictions,
            overflow_uploads = counters.overflow_uploads, "Vello frame encoded");
        Ok(())
    }
}

// A leading opaque fill that exactly covers the target can use the attachment
// clear. Successive full backgrounds replace one another before other draws.
fn viewport_background(node: &EncodedNode, size: PixelSize) -> Result<Option<[f32; 4]>, Error> {
    let EncodedNode::Draw {
        primitive: Primitive::Fill(rect, radii, Brush::Solid(color)),
        transform,
        clips,
    } = node
    else {
        return Ok(None);
    };
    let [a, b, c, d, x, y] = transform.coefficients();
    let [x0, y0, x1, y1] = rect.edges();
    if !clips.is_empty()
        || *radii != CornerRadii::default()
        || b != 0.0
        || c != 0.0
        || [a * x0 + x, d * y0 + y, a * x1 + x, d * y1 + y]
            != [0.0, 0.0, f64::from(size.width), f64::from(size.height)]
    {
        return Ok(None);
    }
    checked([a, d, x, y, x0, y0, x1, y1])?;
    let color = valid_color(*color)?;
    Ok((color[3] == 1.0).then_some(color))
}

fn source_key(node: &EncodedNode) -> Option<crate::atlas::Key> {
    let EncodedNode::Draw { primitive, .. } = node else {
        return None;
    };
    let source = match primitive {
        Primitive::Image(_, image) => Source::Image(image),
        Primitive::ExternalTexture(_, external) => Source::Image(external.fallback_image()),
        Primitive::Fill(_, _, Brush::Solid(color))
        | Primitive::FillPath(_, _, Brush::Solid(color))
        | Primitive::StrokePath(_, _, Brush::Solid(color))
        | Primitive::Stroke(_, _, _, Brush::Solid(color))
        | Primitive::MaskedBackdropBlur {
            mask: Brush::Solid(color),
            ..
        } => Source::Solid(linear(*color)),
        Primitive::Glyph(glyph) if glyph.kind == GlyphKind::Outline => {
            Source::Solid(linear(glyph.color))
        }
        _ => return None,
    };
    Some(source.key())
}

mod paint;
use paint::Paint;

fn blend(mode: BlendMode) -> peniko::BlendMode {
    match mode {
        BlendMode::Normal => peniko::Mix::Normal.into(),
        BlendMode::Multiply => peniko::Mix::Multiply.into(),
        BlendMode::Screen => peniko::Mix::Screen.into(),
        BlendMode::Overlay => peniko::Mix::Overlay.into(),
        BlendMode::Darken => peniko::Mix::Darken.into(),
        BlendMode::Lighten => peniko::Mix::Lighten.into(),
        BlendMode::PlusLighter => peniko::Compose::PlusLighter.into(),
    }
}

fn pixel_aligned(rect: Rect, transform: kurbo::Affine) -> bool {
    let [a, b, c, d, x, y] = transform.as_coeffs();
    let [x0, y0, x1, y1] = rect.edges();
    // Let Vello record a rectangle directly at whole-pixel edges. Preserve the
    // path coverage of clipped, skewed and fractional fill geometry.
    b == 0.0
        && c == 0.0
        && [a * x0 + x, d * y0 + y, a * x1 + x, d * y1 + y]
            .into_iter()
            .all(|edge| edge.fract() == 0.0 && f64::from(edge as f32) == edge)
}

fn affine(coefficients: [f64; 6]) -> Result<kurbo::Affine, Error> {
    checked(coefficients)?;
    Ok(kurbo::Affine::new(coefficients))
}

fn stroke(style: StrokeStyle, path: &kurbo::BezPath) -> Result<kurbo::Stroke, Error> {
    let cap = match style.cap {
        StrokeCap::Butt => kurbo::Cap::Butt,
        StrokeCap::Round => kurbo::Cap::Round,
        StrokeCap::Square => kurbo::Cap::Square,
    };
    let join = match style.join {
        StrokeJoin::Miter => kurbo::Join::Miter,
        StrokeJoin::Round => kurbo::Join::Round,
        StrokeJoin::Bevel => kurbo::Join::Bevel,
    };
    let stroke = kurbo::Stroke::new(style.width)
        .with_caps(cap)
        .with_join(join)
        .with_miter_limit(style.miter_limit);
    if let Some(dash) = style.dash {
        check_dash_precision(path, dash)?;
        return Ok(stroke.with_dashes(dash.offset, dash.intervals()));
    }
    Ok(stroke)
}

fn check_dash_precision(path: &kurbo::BezPath, dash: StrokeDash) -> Result<(), Error> {
    use kurbo::ParamCurveArclen;

    // Kurbo subtracts one interval at a time. If even the longest interval rounds
    // away (possibly after a first subtraction rounds to an even mantissa), it loops.
    let longest = dash.intervals().iter().copied().fold(0.0, f64::max);
    let stalls = |length: f64| {
        let remaining = length - longest;
        !length.is_finite() || (remaining > 0.0 && remaining - longest == remaining)
    };
    // Every segment has at most three control-polygon edges inside this box.
    let bounds = path.control_box();
    let upper = 3.0 * bounds.width().hypot(bounds.height());
    if stalls(upper) && path.segments().any(|segment| stalls(segment.arclen(1e-6))) {
        return Err(invalid(
            "dash interval is too small to advance along path segment",
        ));
    }
    Ok(())
}

fn bezier(commands: &[PathCommand], transform: kurbo::Affine) -> Result<kurbo::BezPath, Error> {
    let point = |local: Point| {
        let local = kurbo::Point::new(local.x(), local.y());
        let device = transform * local;
        checked([device.x, device.y])?;
        Ok(local)
    };
    let mut geometry = kurbo::BezPath::new();
    for &command in commands {
        match command {
            PathCommand::MoveTo(start) => geometry.move_to(point(start)?),
            PathCommand::LineTo(end) => geometry.line_to(point(end)?),
            PathCommand::QuadTo(control, end) => geometry.quad_to(point(control)?, point(end)?),
            PathCommand::CubicTo(first, second, end) => {
                geometry.curve_to(point(first)?, point(second)?, point(end)?);
            }
            PathCommand::Close => geometry.close_path(),
        }
    }
    Ok(geometry)
}

pub(crate) fn checked(values: impl IntoIterator<Item = f64>) -> Result<(), Error> {
    if values.into_iter().any(|value| !(value as f32).is_finite()) {
        return Err(invalid("non-finite or out-of-range GPU geometry"));
    }
    Ok(())
}

pub(crate) fn invalid(message: &str) -> Error {
    Error::SceneEncoding(message.into())
}

fn linear(color: Color) -> [f32; 4] {
    color.to_linear().map(|channel| channel.clamp(0.0, 1.0))
}

fn valid_color(color: Color) -> Result<[f32; 4], Error> {
    if !color.to_linear().into_iter().all(f32::is_finite) {
        return Err(invalid("non-finite GPU color"));
    }
    Ok(linear(color))
}

fn rounded(rect: Rect, radii: CornerRadii) -> Result<kurbo::BezPath, Error> {
    use kurbo::Shape;
    let [x0, y0, x1, y1] = rect.edges();
    let mut radii = radii.values().map(f64::abs);
    checked([x0, y0, x1, y1].into_iter().chain(radii))?;
    let rect = kurbo::Rect::new(x0, y0, x1, y1).abs();
    let max_radius = rect.width().min(rect.height()) * 0.5;
    if !radii_fit(rect.width(), rect.height(), radii) {
        radii = radii.map(|radius| radius.min(max_radius));
    }
    let [tl, tr, br, bl] = radii;
    if radii.into_iter().all(|radius| radius <= max_radius) {
        return Ok(rect
            .to_rounded_rect(kurbo::RoundedRectRadii::new(tl, tr, br, bl))
            .to_path(0.1));
    }
    // Fitted asymmetric radii can be larger than Kurbo's half-side clamp.
    let mut path = kurbo::BezPath::new();
    path.move_to((rect.x0 + tl, rect.y0));
    for (edge, center, radius, angle) in [
        (
            (rect.x1 - tr, rect.y0),
            (rect.x1 - tr, rect.y0 + tr),
            tr,
            -FRAC_PI_2,
        ),
        (
            (rect.x1, rect.y1 - br),
            (rect.x1 - br, rect.y1 - br),
            br,
            0.0,
        ),
        (
            (rect.x0 + bl, rect.y1),
            (rect.x0 + bl, rect.y1 - bl),
            bl,
            FRAC_PI_2,
        ),
        (
            (rect.x0, rect.y0 + tl),
            (rect.x0 + tl, rect.y0 + tl),
            tl,
            PI,
        ),
    ] {
        path.line_to(edge);
        if radius > 0.0 {
            path.extend(
                kurbo::Arc {
                    center: center.into(),
                    radii: kurbo::Vec2::new(radius, radius),
                    start_angle: angle,
                    sweep_angle: FRAC_PI_2,
                    x_rotation: 0.0,
                }
                .append_iter(0.1),
            );
        }
    }
    path.close_path();
    Ok(path)
}

#[cfg(test)]
pub(crate) fn solid_prefix(scene: &EncodedScene, size: PixelSize) -> Option<usize> {
    solids::Batch::default().prefix(&scene.nodes, size)
}
