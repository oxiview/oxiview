//! Resolves filters at painter-order boundaries. A backdrop samples the current
//! isolated target, and ancestor clips mask the completed layer blur.

use crate::{Error, PixelSize, blend, paint, path, push_clips};
use kurbo::Shape;
use oxiview_base::{Affine, CornerRadii, Rect};
use oxiview_scene::{
    BlendMode, Brush, Clip, EncodedOperation, EncodedScene, GaussianKernel, Primitive, ResolvedClip,
};
use std::collections::BTreeSet;
use vello_cpu::{LinearImages, RenderContext, kurbo, peniko};

mod raster;
use raster::{Raster, Tile};

pub(super) struct Layers<'a> {
    backdrop_roots: BTreeSet<usize>,
    depth: usize,
    isolated: Vec<(usize, RenderContext, Effect<'a>)>,
}

pub(super) struct MaskSpec<'a> {
    pub(super) rect: Rect,
    pub(super) radii: CornerRadii,
    pub(super) brush: &'a Brush,
    pub(super) transform: Affine,
}

enum Effect<'a> {
    Composite(f64, BlendMode),
    Gaussian(f64, Affine, &'a [ResolvedClip]),
    AlphaMask(MaskSpec<'a>, &'a [ResolvedClip]),
}

impl<'a> Layers<'a> {
    pub(super) fn new(scene: &EncodedScene) -> Self {
        let mut backdrop_roots = BTreeSet::new();
        // Only a group whose own backdrop will be sampled needs a readable
        // target. Other opacity and blend groups stay in Vello's float compositor.
        if scene.has_blurs() {
            let mut groups = Vec::new();
            for (index, op) in scene.operations().enumerate() {
                match op {
                    EncodedOperation::BeginLayer { .. }
                    | EncodedOperation::BeginLayerBlur { .. }
                    | EncodedOperation::BeginAlphaMask { .. } => groups.push(index),
                    EncodedOperation::EndLayer => {
                        groups.pop();
                    }
                    EncodedOperation::Draw {
                        primitive:
                            Primitive::BackdropBlur { .. }
                            | Primitive::MaskedBackdropBlur { .. }
                            | Primitive::BackdropGroup(_),
                        ..
                    } => {
                        if let Some(group) = groups.last() {
                            backdrop_roots.insert(*group);
                        }
                    }
                    EncodedOperation::Draw { .. } => {}
                }
            }
        }
        Self {
            backdrop_roots,
            depth: 0,
            isolated: Vec::new(),
        }
    }

    pub(super) fn begin(
        &mut self,
        context: &mut RenderContext,
        index: usize,
        opacity: f64,
        mode: BlendMode,
    ) {
        self.depth += 1;
        if self.backdrop_roots.contains(&index) {
            self.isolate(context, Effect::Composite(opacity, mode));
        } else {
            context.push_layer(None, Some(blend(mode)), Some(opacity as f32), None, None);
        }
    }

    pub(super) fn begin_blur(
        &mut self,
        context: &mut RenderContext,
        sigma: f64,
        transform: Affine,
        clips: &'a [ResolvedClip],
    ) {
        self.depth += 1;
        self.isolate(context, Effect::Gaussian(sigma, transform, clips));
    }

    pub(super) fn begin_alpha_mask(
        &mut self,
        context: &mut RenderContext,
        spec: MaskSpec<'a>,
        clips: &'a [ResolvedClip],
    ) {
        self.depth += 1;
        self.isolate(context, Effect::AlphaMask(spec, clips));
    }

    fn isolate(&mut self, context: &mut RenderContext, effect: Effect<'a>) {
        let child = RenderContext::new(context.width(), context.height());
        let parent = std::mem::replace(context, child);
        self.isolated.push((self.depth, parent, effect));
    }

    pub(super) fn end(
        &mut self,
        context: &mut RenderContext,
        images: &mut LinearImages<'_>,
    ) -> Result<(), Error> {
        let detached = self
            .isolated
            .last()
            .is_some_and(|(depth, ..)| *depth == self.depth);
        self.depth -= 1;
        if !detached {
            context.pop_layer();
            return Ok(());
        }
        let Some((_, parent, effect)) = self.isolated.pop() else {
            return Ok(());
        };
        let child = std::mem::replace(context, parent);
        let raster = Raster::read(&child, images)?;
        let Some(content) = raster.ink_bounds() else {
            return Ok(());
        };
        match effect {
            Effect::Gaussian(sigma, transform, clips) => {
                let kernels = GaussianKernel::for_transform(sigma, transform);
                let output =
                    content.inflate(kernels[0].radius() as f64, kernels[1].radius() as f64);
                let bounds = clipped_bounds(output, clips).intersect(raster.bounds());
                if let Some(tile) = raster.filter(bounds, &kernels) {
                    let state = context.save_current_state();
                    push_clips(context, clips);
                    paint_tile(context, images, tile, None)?;
                    for _ in clips {
                        context.pop_clip();
                    }
                    context.restore_state(state);
                }
            }
            Effect::Composite(opacity, mode) => {
                context.push_layer(None, Some(blend(mode)), Some(opacity as f32), None, None);
                let state = context.save_current_state();
                paint_tile(context, images, raster.tile(content), None)?;
                context.restore_state(state);
                context.pop_layer();
            }
            Effect::AlphaMask(spec, clips) => {
                let affine = kurbo::Affine::new(spec.transform.coefficients());
                if affine.determinant() == 0.0 {
                    return Ok(());
                }
                let shape_bounds = (affine * path(spec.rect, spec.radii)).bounding_box();
                let bounds = clipped_bounds(content.intersect(shape_bounds), clips)
                    .intersect(raster.bounds())
                    .expand()
                    .intersect(raster.bounds());
                if bounds.is_zero_area() {
                    return Ok(());
                }
                let mut tile = raster.tile(bounds);
                let mask_alpha = rasterize_mask(bounds, &spec, clips)?;
                for (pixel, alpha) in tile.pixels.iter_mut().zip(mask_alpha) {
                    for channel in pixel {
                        *channel *= alpha;
                    }
                }
                let state = context.save_current_state();
                paint_tile(context, images, tile, None)?;
                context.restore_state(state);
            }
        }
        Ok(())
    }
}

pub(super) fn group_path(group: &oxiview_scene::BackdropGroup) -> kurbo::BezPath {
    let mut shape = kurbo::BezPath::new();
    for (rect, radii) in group.contours() {
        shape.extend(path(rect, radii));
    }
    shape
}

pub(super) fn backdrop(
    context: &mut RenderContext,
    images: &mut LinearImages<'_>,
    local_shape: kurbo::BezPath,
    kernels: impl FnOnce(Affine) -> [GaussianKernel; 2],
    transform: Affine,
    clips: &[ResolvedClip],
) -> Result<(), Error> {
    let affine = kurbo::Affine::new(transform.coefficients());
    if affine.determinant() == 0.0 {
        return Ok(());
    }
    let shape = affine * local_shape;
    let viewport = kurbo::Rect::new(0.0, 0.0, context.width().into(), context.height().into());
    let bounds = clipped_bounds(shape.bounding_box(), clips).intersect(viewport);
    if bounds.is_zero_area() {
        return Ok(());
    }
    let kernels = kernels(transform);
    let raster = Raster::read_backdrop(context, images, bounds, &kernels)?;
    if let Some(tile) = raster.filter(bounds, &kernels) {
        let state = context.save_current_state();
        // The blurred pixel replaces the sampled destination, including alpha.
        context.set_blend_mode(peniko::Compose::Copy.into());
        context.set_fill_rule(peniko::Fill::NonZero);
        paint_tile(context, images, tile, Some(&shape))?;
        context.restore_state(state);
    }
    Ok(())
}

pub(super) fn masked_backdrop(
    context: &mut RenderContext,
    images: &mut LinearImages<'_>,
    spec: &MaskSpec<'_>,
    sigma: f64,
    clips: &[ResolvedClip],
) -> Result<(), Error> {
    let affine = kurbo::Affine::new(spec.transform.coefficients());
    if sigma == 0.0 || affine.determinant() == 0.0 {
        return Ok(());
    }
    let shape = affine * path(spec.rect, spec.radii);
    let viewport = kurbo::Rect::new(0.0, 0.0, context.width().into(), context.height().into());
    let bounds = clipped_bounds(shape.bounding_box(), clips).intersect(viewport);
    if bounds.is_zero_area() {
        return Ok(());
    }
    let kernels = GaussianKernel::for_transform(sigma, spec.transform);
    let raster = Raster::read_backdrop(context, images, bounds, &kernels)?;
    let Some(mut blurred) = raster.filter(bounds, &kernels) else {
        return Ok(());
    };
    let orig = raster.tile(blurred.bounds);
    // Enclosing clips are already active on `context`, so omit them from `mask_ctx`
    // to avoid squaring fractional clip coverage when compositing with Compose::Copy.
    let mask_alpha = rasterize_mask(blurred.bounds, spec, &[])?;
    for ((pixel, orig), alpha) in blurred.pixels.iter_mut().zip(orig.pixels).zip(mask_alpha) {
        let inv = 1.0 - alpha;
        for c in 0..4 {
            pixel[c] = orig[c] * inv + pixel[c] * alpha;
        }
    }
    let state = context.save_current_state();
    context.set_blend_mode(peniko::Compose::Copy.into());
    paint_tile(context, images, blurred, None)?;
    context.restore_state(state);
    Ok(())
}

fn rasterize_mask(
    bounds: kurbo::Rect,
    spec: &MaskSpec<'_>,
    clips: &[ResolvedClip],
) -> Result<Vec<f32>, Error> {
    let width = bounds.width() as u16;
    let height = bounds.height() as u16;
    let mut mask_ctx = RenderContext::new(width, height);
    let shift = Affine::new([1.0, 0.0, 0.0, 1.0, -bounds.x0, -bounds.y0]);
    for clip in clips {
        mask_ctx.set_transform(kurbo::Affine::new(
            clip.transform.then(shift).coefficients(),
        ));
        let clip_path = match clip.shape {
            Clip::Rect(clip_rect) => path(clip_rect, CornerRadii::default()),
            Clip::RoundedRect(clip_rect, clip_radii) => path(clip_rect, clip_radii),
        };
        mask_ctx.push_clip_path(&clip_path);
    }
    mask_ctx.set_transform(kurbo::Affine::new(
        spec.transform.then(shift).coefficients(),
    ));
    mask_ctx.reset_paint_transform();
    paint(&mut mask_ctx, spec.brush)?;
    mask_ctx.fill_path(&path(spec.rect, spec.radii));
    for _ in clips {
        mask_ctx.pop_clip();
    }
    Ok(Raster::read(&mask_ctx, &LinearImages::default())?.alpha_channel())
}

fn clipped_bounds(mut bounds: kurbo::Rect, clips: &[ResolvedClip]) -> kurbo::Rect {
    for clip in clips {
        let (Clip::Rect(rect) | Clip::RoundedRect(rect, _)) = clip.shape;
        let [x0, y0, x1, y1] = rect.edges();
        let rect = kurbo::Rect::new(x0, y0, x1, y1).abs();
        bounds = bounds
            .intersect(kurbo::Affine::new(clip.transform.coefficients()).transform_rect_bbox(rect));
    }
    bounds
}

fn paint_tile(
    context: &mut RenderContext,
    images: &mut LinearImages<'_>,
    tile: Tile,
    shape: Option<&kurbo::BezPath>,
) -> Result<(), Error> {
    let bounds = tile.bounds;
    let (width, height) = (bounds.width() as u16, bounds.height() as u16);
    let image = images
        .insert_tile(width, height, tile.pixels.into_flattened())
        .ok_or(Error::InvalidSize(PixelSize {
            width: width.into(),
            height: height.into(),
        }))?;
    context.set_transform(kurbo::Affine::IDENTITY);
    context.set_paint_transform(kurbo::Affine::translate((bounds.x0, bounds.y0)));
    context.set_paint(image);
    if let Some(shape) = shape {
        context.fill_path(shape);
    } else {
        context.fill_rect(&bounds);
    }
    Ok(())
}
