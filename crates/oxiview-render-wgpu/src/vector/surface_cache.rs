//! An explicitly bounded, isolated surface owns its complete backdrop.
//! Render it in local device pixels once and apply the moving viewport clip
//! when the parent samples the finished panel.

use super::{
    Backend, DeviceQueue, Error, LayerCache, Target, affine,
    effects::visible_ink,
    layer_cache::{Placement, RasterMode, Tile, Tiles},
};
use crate::blur::Region;
use oxiview_base::Affine;
use oxiview_scene::{
    EncodedLayerBoundary, EncodedOperation, EncodedScene, GaussianKernel, Primitive,
};
use vello_gpu::kurbo;

impl Backend {
    pub(super) fn prepare_surface(
        &mut self,
        gpu: DeviceQueue<'_>,
        cache: &mut LayerCache,
        input: &EncodedScene,
        boundary: &EncodedLayerBoundary,
        target: Target<'_>,
    ) -> Result<Option<Tile>, Error> {
        let Some(rect) = boundary.surface else {
            return Ok(None);
        };
        let matrix = affine(boundary.transform.coefficients())?;
        let [x0, y0, x1, y1] = rect.edges();
        let bounds = matrix
            .transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs())
            .expand();
        let mut tile = Tile {
            mode: RasterMode::Surface,
            bounds,
            view: None,
        };
        let clips = &boundary.clips[boundary.filter_clip_count..];
        if bounds.is_zero_area()
            || visible_ink(Region::full(target.size), Some(bounds), clips)?.is_none()
        {
            return Ok(Some(tile));
        }
        let Some(placement) = Placement::new(boundary) else {
            return Ok(None);
        };
        let limit = f64::from(gpu.device.limits().max_texture_dimension_2d.min(4096));
        let Some(bounds) = sampling_bounds(input, boundary, bounds)? else {
            return Ok(None);
        };
        if bounds.width() > limit || bounds.height() > limit {
            return Ok(None);
        }
        // A disabled or full cache affects only storage lifetime. Keep the
        // same local sampling coordinates when the panel straddles a viewport.
        tile.bounds = bounds;
        let size = tile.size();
        let retain = cache.enabled && cache.reserve(boundary.id, placement, &mut tile);
        let shift = Affine::new([1., 0., 0., 1., -bounds.x0, -bounds.y0]);
        let Some(local) = input.surface_content(boundary.opening, shift) else {
            return Ok(None);
        };
        let view = tile.view.take().unwrap_or_else(|| {
            crate::blur::canvas(gpu.device, size).create_view(&Default::default())
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.scene
            .reset_and_resize(size.width as u16, size.height as u16);
        self.encode_effects(
            gpu,
            &mut encoder,
            &local,
            Target {
                view: &view,
                size,
                external: target.external,
            },
            &Tiles::default(),
        )?;
        gpu.queue.submit([encoder.finish()]);
        tile.view = Some(view);
        if retain {
            cache.store(boundary, placement, tile.clone(), Vec::new());
        } else {
            cache.stats.bypasses += 1;
        }
        Ok(Some(tile))
    }
}

// The surface rectangle limits output, not the input of a backdrop blur.
// Keep the support of every filtered rectangle, even outside the panel.
// Nested subtree blur chains and externally updated textures take the
// ordinary isolation path until their sampling extent can be proven stable.
fn sampling_bounds(
    input: &EncodedScene,
    boundary: &EncodedLayerBoundary,
    mut area: kurbo::Rect,
) -> Result<Option<kurbo::Rect>, Error> {
    for op in input
        .operations()
        .skip(boundary.opening + 2)
        .take(boundary.closing - boundary.opening - 3)
    {
        match op {
            EncodedOperation::Draw {
                primitive:
                    Primitive::BackdropBlur { rect, sigma, .. }
                    | Primitive::MaskedBackdropBlur { rect, sigma, .. },
                transform,
                ..
            } => {
                let [x0, y0, x1, y1] = rect.edges();
                let panel = affine(transform.coefficients())?
                    .transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs());
                let [x, y] = GaussianKernel::for_transform(*sigma, *transform)
                    .map(|kernel| kernel.radius() as f64);
                area = area.union(panel.expand().inflate(x, y));
            }
            EncodedOperation::BeginLayerBlur { .. }
            | EncodedOperation::Draw {
                primitive: Primitive::ExternalTexture(..),
                ..
            } => return Ok(None),
            _ => {}
        }
    }
    Ok(Some(area))
}
