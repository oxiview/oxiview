//! An explicitly bounded, isolated surface owns its complete backdrop.
//! Render it in local device pixels once and apply the moving viewport clip
//! when the parent samples the finished panel.

mod background;
mod foreground;
use super::{
    Backend, DeviceQueue, Error, LayerCache, Target, affine,
    effects::visible_ink,
    layer_cache::{Placement, RasterMode, Tile, Tiles},
};
use crate::blur::Region;

use oxiview_base::Affine;
use oxiview_scene::{
    EncodedLayerBoundary, EncodedNode, EncodedOperation, EncodedScene, GaussianKernel, Primitive,
};
use vello_gpu::kurbo;

pub(super) enum SavedBackdrop {
    Foreground(foreground::SavedBackdrop),
    Background(Box<[EncodedNode]>),
}

impl SavedBackdrop {
    pub(super) fn bytes(&self) -> usize {
        match self {
            Self::Foreground(saved) => saved.bytes(),
            // The background uses the existing surface tile without a second texture.
            Self::Background(_) => 0,
        }
    }
}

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
        // Leave room for a second device-pixel phase. A wide sampling
        // halo is transient input, so large surfaces need only retain the
        // clipped output. Smaller surfaces can update their halo in place.
        let crop = bounds != tile.bounds && bounds.area() * 8. > (cache.budget / 2) as f64;
        if !crop {
            tile.bounds = bounds;
        }
        let size = tile.size();
        let previous = if cache.enabled {
            cache.take_backdrop(boundary.id, placement, &tile)
        } else {
            None
        };
        let retain = cache.enabled && cache.reserve(boundary.id, placement, &mut tile);
        let shift = Affine::new([1., 0., 0., 1., -bounds.x0, -bounds.y0]);
        let Some(local) = input.surface_content(boundary.opening, shift) else {
            return Ok(None);
        };
        let view = tile.view.take().unwrap_or_else(|| {
            crate::blur::canvas(gpu.device, size).create_view(&Default::default())
        });
        let destination = Target {
            view: &view,
            size,
            external: target.external,
        };
        let available = if retain {
            cache.budget - cache.stats.resident_bytes - tile.bytes()
        } else {
            0
        };
        let saved = if crop {
            self.paint_with_halo(gpu, destination, &local, bounds, tile.bounds)?;
            None
        } else if retain && background::eligible(&local, size) {
            let damage = match previous {
                Some(SavedBackdrop::Background(old)) => background::damage(&old, &local, size),
                _ => None,
            };
            if let Some(patch) = damage {
                self.repair_background(gpu, destination, &local, patch)?;
                cache.stats.background_repaints += 1;
            } else {
                self.paint_surface(gpu, destination, &local, None, 0)?;
            }
            Some(SavedBackdrop::Background(local.nodes.into_iter().collect()))
        } else {
            let previous = match previous {
                Some(SavedBackdrop::Foreground(saved)) => Some(saved),
                _ => None,
            };
            let repaint = self.paint_surface(gpu, destination, &local, previous, available)?;
            cache.stats.foreground_repaints += u64::from(repaint.reused);
            repaint.saved.map(SavedBackdrop::Foreground)
        };
        tile.view = Some(view);
        if retain {
            cache.store(boundary, placement, tile.clone(), Vec::new());
            if let Some(saved) = saved {
                cache.keep_backdrop(boundary.id, placement, saved);
            }
        } else {
            cache.stats.bypasses += 1;
        }
        Ok(Some(tile))
    }

    fn paint_with_halo(
        &mut self,
        gpu: DeviceQueue<'_>,
        destination: Target<'_>,
        local: &EncodedScene,
        input: kurbo::Rect,
        output: kurbo::Rect,
    ) -> Result<(), Error> {
        let size = oxiview_scene::PixelSize {
            width: input.width() as u32,
            height: input.height() as u32,
        };
        let temp = self.scratch.canvas(gpu.device, size);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let target = Target {
            view: &temp.create_view(&Default::default()),
            size,
            external: destination.external,
        };
        self.scene
            .reset_and_resize(size.width as u16, size.height as u16);
        self.encode_effects(gpu, &mut encoder, local, target, &Tiles::default())?;
        let origin = wgpu::Origin3d {
            x: (output.x0 - input.x0) as u32,
            y: (output.y0 - input.y0) as u32,
            z: 0,
        };
        let texture = destination.view.texture();
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                origin,
                ..temp.as_image_copy()
            },
            texture.as_image_copy(),
            texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        self.scratch.release(temp);
        Ok(())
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
                primitive: Primitive::BackdropGroup(group),
                transform,
                ..
            } => {
                let [x0, y0, x1, y1] = group.bounds().edges();
                let panel = affine(transform.coefficients())?
                    .transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1));
                let [x, y] = if group.quality == oxiview_scene::BlurQuality::Exact {
                    group.kernels(*transform).map(|k| k.radius() as f64)
                } else {
                    group.sigmas(*transform).map(|s| (4. * s).ceil() + 2.)
                };
                area = area.union(panel.expand().inflate(x, y));
            }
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
