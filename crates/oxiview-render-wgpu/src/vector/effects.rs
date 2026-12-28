//! Splits painter-order vector batches at operations that need neighboring pixels.

use super::layer_cache::{Item, Tiles};
use super::{Backend, Paint, Target, affine, invalid, source_key};
use crate::{
    Error, PixelSize,
    atlas::Frame,
    blur::{self, Composite, Filters, Region},
};
use oxiview_base::{Affine, Color, CornerRadii, Rect};
use oxiview_scene::{
    BlendMode, Brush, Clip, EncodedOperation, EncodedScene, GaussianKernel, Primitive, ResolvedClip,
};
use vello_gpu::{RenderOptions, RenderTarget, kurbo};

impl Backend {
    pub(super) fn encode_effects(
        &mut self,
        gpu: super::DeviceQueue<'_>,
        encoder: &mut wgpu::CommandEncoder,
        input: &EncodedScene,
        target: Target<'_>,
        tiles: &Tiles,
    ) -> Result<(), Error> {
        let frame = self
            .atlas
            .frame(input.nodes.iter().filter_map(source_key).collect());
        let mut pass = EffectFrame {
            backend: self,
            device: gpu.device,
            queue: gpu.queue,
            encoder,
            frame,
            external: target.external,
            size: target.size,
        };
        // Batches load their backdrop, so discard the previous frame on a reused canvas.
        drop(pass.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        pass.run(input, target.view.texture().clone(), tiles)
    }
}

impl EffectFrame<'_> {
    fn run(
        &mut self,
        input: &EncodedScene,
        mut canvas: wgpu::Texture,
        tiles: &Tiles,
    ) -> Result<(), Error> {
        let mut stack = Vec::new();
        let mut active_clips: &[ResolvedClip] = &[];
        let mut pending = false;
        let mut visibility = Visibility::default();
        for item in tiles.items(input, 0) {
            if visibility.omit(self.size, &item)? {
                continue;
            }
            if !visibility.deferred.is_empty() {
                if pending {
                    self.paint().set_clips(active_clips, &[])?;
                    self.flush(&canvas)?;
                    pending = false;
                    active_clips = &[];
                }
                for opening in visibility.deferred.drain(..) {
                    self.step_effect(opening, &mut canvas, &mut stack)?;
                }
            }
            let op = match item {
                Item::Operation(op) => op,
                Item::Cached(tile, boundary) => {
                    let clips = &boundary.clips[boundary.filter_clip_count..];
                    let mut paint = self.paint();
                    paint.set_clips(active_clips, &[])?;
                    active_clips = &[];
                    paint.tile(tile, clips)?;
                    pending = true;
                    continue;
                }
            };
            if let EncodedOperation::Draw {
                primitive,
                transform,
                clips,
            } = op
                && !matches!(
                    primitive,
                    Primitive::BackdropBlur { .. } | Primitive::MaskedBackdropBlur { .. }
                )
            {
                let transform = affine(transform.coefficients())?;
                if transform.determinant() != 0.0 {
                    let mut paint = self.paint();
                    paint.set_clips(active_clips, clips)?;
                    active_clips = clips;
                    paint.scene.set_transform(transform);
                    paint.draw(primitive, transform, clips.is_empty())?;
                    pending = true;
                }
                continue;
            }
            if pending {
                self.paint().set_clips(active_clips, &[])?;
                self.flush(&canvas)?;
                pending = false;
                active_clips = &[];
            }
            self.step_effect(op, &mut canvas, &mut stack)?;
        }
        if pending {
            self.paint().set_clips(active_clips, &[])?;
            self.flush(&canvas)?;
        }
        Ok(())
    }

    fn step_effect<'a>(
        &mut self,
        op: EncodedOperation<'a>,
        canvas: &mut wgpu::Texture,
        stack: &mut Vec<(wgpu::Texture, Layer<'a>)>,
    ) -> Result<(), Error> {
        match op {
            EncodedOperation::BeginLayer {
                opacity,
                blend_mode,
            } => {
                let next = blur::canvas(self.device, self.size);
                stack.push((
                    std::mem::replace(canvas, next),
                    Layer::Composite(blend_mode, opacity),
                ));
            }
            EncodedOperation::BeginLayerBlur {
                sigma,
                transform,
                clips,
            } => {
                let next = blur::canvas(self.device, self.size);
                stack.push((
                    std::mem::replace(canvas, next),
                    Layer::Blur {
                        sigma,
                        transform: *transform,
                        clips,
                    },
                ));
            }
            EncodedOperation::BeginAlphaMask {
                rect,
                radii,
                brush,
                transform,
                clips,
            } => {
                let next = blur::canvas(self.device, self.size);
                stack.push((
                    std::mem::replace(canvas, next),
                    Layer::AlphaMask {
                        panel: ResolvedClip {
                            shape: Clip::RoundedRect(rect, radii),
                            transform: *transform,
                        },
                        brush,
                        clips,
                    },
                ));
            }
            EncodedOperation::EndLayer => {
                let (parent, layer) = stack
                    .pop()
                    .ok_or_else(|| invalid("unbalanced filter layer"))?;
                self.finish_layer(canvas, &parent, layer)?;
                *canvas = parent;
            }
            EncodedOperation::Draw {
                primitive: Primitive::BackdropBlur { rect, radii, sigma },
                transform,
                clips,
            } => {
                let panel = ResolvedClip {
                    shape: Clip::RoundedRect(*rect, *radii),
                    transform: *transform,
                };
                let white = Brush::Solid(Color::from_rgba8(255, 255, 255, 255));
                self.backdrop(canvas, *sigma, &panel, &white, clips)?;
            }
            EncodedOperation::Draw {
                primitive:
                    Primitive::MaskedBackdropBlur {
                        rect,
                        radii,
                        sigma,
                        mask,
                    },
                transform,
                clips,
            } => {
                let panel = ResolvedClip {
                    shape: Clip::RoundedRect(*rect, *radii),
                    transform: *transform,
                };
                self.backdrop(canvas, *sigma, &panel, mask, clips)?;
            }
            EncodedOperation::Draw { .. } => return Err(invalid("expected filter operation")),
        }
        Ok(())
    }
}

enum Layer<'a> {
    Composite(BlendMode, f64),
    Blur {
        sigma: f64,
        transform: Affine,
        clips: &'a [ResolvedClip],
    },
    AlphaMask {
        panel: ResolvedClip,
        brush: &'a Brush,
        clips: &'a [ResolvedClip],
    },
}

struct EffectFrame<'a> {
    backend: &'a mut Backend,
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    encoder: &'a mut wgpu::CommandEncoder,
    frame: Frame,
    external: &'a crate::external::Registry,
    size: PixelSize,
}

impl EffectFrame<'_> {
    fn paint(&mut self) -> Paint<'_> {
        Paint {
            shift: kurbo::Affine::IDENTITY,
            scene: &mut self.backend.scene,
            atlas: &mut self.backend.atlas,
            glyphs: &mut self.backend.glyphs,
            frame: &mut self.frame,
            external: self.external,
            device: self.device,
            queue: self.queue,
        }
    }

    fn flush(&mut self, canvas: &wgpu::Texture) -> Result<(), Error> {
        let mut options = RenderOptions::default();
        options.target_init = vello_gpu::TargetInit::SrcOver;
        let view = canvas.create_view(&Default::default());
        self.backend
            .renderer
            .render(
                &self.backend.scene,
                &mut self.backend.resources,
                self.encoder,
                RenderTarget {
                    view: &view,
                    depth_view: None,
                },
                &self.frame.bindings,
                options,
            )
            .map_err(|error| Error::SceneEncoding(error.to_string()))?;
        // Vello reuses uploaded paints and glyph data on the next render call.
        // Submit the commands using these buffers before encoding another batch.
        let next = self.device.create_command_encoder(&Default::default());
        self.queue
            .submit([std::mem::replace(self.encoder, next).finish()]);
        self.backend
            .scene
            .reset_and_resize(self.size.width as u16, self.size.height as u16);
        Ok(())
    }

    fn backdrop(
        &mut self,
        canvas: &wgpu::Texture,
        sigma: f64,
        panel: &ResolvedClip,
        brush: &Brush,
        clips: &[ResolvedClip],
    ) -> Result<(), Error> {
        let Some(region) = visible_region(self.size, clips.iter().chain([panel]))? else {
            return Ok(());
        };
        let mask = if matches!(brush, Brush::Solid(color) if color.to_srgb()[3] == 1.0)
            && clips
                .iter()
                .chain([panel])
                .all(|clip| covers_region(clip, region))
        {
            None
        } else {
            Some(self.coverage(region, Some(panel), brush, clips)?)
        };
        let kernels = GaussianKernel::for_transform(sigma, panel.transform);
        let mut passes = self.passes();
        let filtered = passes.gaussian(canvas, region, &kernels);
        passes.composite(
            canvas,
            &filtered,
            region,
            mask.as_ref(),
            Composite::Backdrop,
        );
        Ok(())
    }

    fn finish_layer(
        &mut self,
        child: &wgpu::Texture,
        parent: &wgpu::Texture,
        layer: Layer<'_>,
    ) -> Result<(), Error> {
        match layer {
            Layer::Composite(mode, opacity) => {
                let region = Region::full(self.size);
                self.passes().composite(
                    parent,
                    child,
                    region,
                    None,
                    Composite::Layer(mode, opacity),
                );
            }
            Layer::Blur {
                sigma,
                transform,
                clips,
            } => {
                let Some(region) = visible_region(self.size, clips.iter())? else {
                    return Ok(());
                };
                let mask = if clips.iter().all(|clip| covers_region(clip, region)) {
                    None
                } else {
                    let white = Brush::Solid(Color::from_rgba8(255, 255, 255, 255));
                    Some(self.coverage(region, None, &white, clips)?)
                };
                let kernels = GaussianKernel::for_transform(sigma, transform);
                let mut passes = self.passes();
                let filtered = passes.gaussian(child, region, &kernels);
                passes.composite(
                    parent,
                    &filtered,
                    region,
                    mask.as_ref(),
                    Composite::Layer(BlendMode::Normal, 1.0),
                );
            }
            Layer::AlphaMask {
                panel,
                brush,
                clips,
            } => {
                let Some(region) = visible_region(self.size, clips.iter().chain([&panel]))? else {
                    return Ok(());
                };
                let mask = self.coverage(region, Some(&panel), brush, clips)?;
                let cropped;
                let source = if region.x == 0 && region.y == 0 {
                    child
                } else {
                    cropped = blur::canvas(self.device, region.size);
                    self.encoder.copy_texture_to_texture(
                        wgpu::TexelCopyTextureInfo {
                            origin: wgpu::Origin3d {
                                x: region.x,
                                y: region.y,
                                z: 0,
                            },
                            ..child.as_image_copy()
                        },
                        cropped.as_image_copy(),
                        cropped.size(),
                    );
                    &cropped
                };
                self.passes().composite(
                    parent,
                    source,
                    region,
                    Some(&mask),
                    Composite::Layer(BlendMode::Normal, 1.0),
                );
            }
        }
        Ok(())
    }

    fn passes(&mut self) -> blur::Passes<'_> {
        self.backend
            .filters
            .get_or_insert_with(|| Filters::new(self.device))
            .passes(self.device, self.encoder)
    }

    fn coverage(
        &mut self,
        region: Region,
        panel: Option<&ResolvedClip>,
        brush: &Brush,
        clips: &[ResolvedClip],
    ) -> Result<wgpu::Texture, Error> {
        let size = region.size;
        let mask = blur::canvas(self.device, size);
        self.backend
            .scene
            .reset_and_resize(size.width as u16, size.height as u16);
        let shift = Affine::new([
            1.0,
            0.0,
            0.0,
            1.0,
            -f64::from(region.x),
            -f64::from(region.y),
        ]);
        let clips = clips
            .iter()
            .map(|clip| ResolvedClip {
                shape: clip.shape.clone(),
                transform: clip.transform.then(shift),
            })
            .collect::<Vec<_>>();
        let (rect, radii, transform) = if let Some(panel) = panel {
            let (rect, radii) = geometry(&panel.shape);
            (rect, radii, panel.transform.then(shift))
        } else {
            (
                Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height)),
                CornerRadii::default(),
                Affine::IDENTITY,
            )
        };
        let mut paint = self.paint();
        paint.set_clips(&[], &clips)?;
        let transform = affine(transform.coefficients())?;
        paint.scene.set_transform(transform);
        paint.draw(
            &Primitive::Fill(rect, radii, brush.clone()),
            transform,
            clips.is_empty(),
        )?;
        paint.set_clips(&clips, &[])?;
        self.flush(&mask)?;
        Ok(mask)
    }
}

pub(super) fn geometry(clip: &Clip) -> (Rect, CornerRadii) {
    match *clip {
        Clip::Rect(rect) => (rect, CornerRadii::default()),
        Clip::RoundedRect(rect, radii) => (rect, radii),
    }
}

// Start isolated layers only after finding their first visible draw. Clipped
// descendants of a screen-blended lamp can otherwise allocate a full canvas,
// trigger Vello submissions and composite an entirely transparent surface.
#[derive(Default)]
struct Visibility<'a> {
    culled_depth: usize,
    deferred: Vec<EncodedOperation<'a>>,
}

impl<'a> Visibility<'a> {
    fn omit(&mut self, size: PixelSize, item: &Item<'a>) -> Result<bool, Error> {
        let op = match *item {
            Item::Cached(tile, _) => return Ok(self.culled_depth != 0 || tile.view.is_none()),
            Item::Operation(op) => op,
        };
        if skip_invisible(size, op, &mut self.culled_depth)? {
            return Ok(true);
        }
        match op {
            EncodedOperation::BeginLayer { .. }
            | EncodedOperation::BeginLayerBlur { .. }
            | EncodedOperation::BeginAlphaMask { .. } => {
                self.deferred.push(op);
                Ok(true)
            }
            EncodedOperation::EndLayer => Ok(self.deferred.pop().is_some()),
            EncodedOperation::Draw { .. } => Ok(false),
        }
    }
}

// A scroll clip outside the target cannot contribute pixels. Reject it before
// uploading images, opening temporary canvases or flushing the current batch.
// For layer filters only the final composite clip is safe to discard as a group.
fn skip_invisible(
    size: PixelSize,
    op: EncodedOperation<'_>,
    depth: &mut usize,
) -> Result<bool, Error> {
    if *depth > 0 {
        match op {
            EncodedOperation::BeginLayer { .. }
            | EncodedOperation::BeginLayerBlur { .. }
            | EncodedOperation::BeginAlphaMask { .. } => *depth += 1,
            EncodedOperation::EndLayer => *depth -= 1,
            EncodedOperation::Draw { .. } => {}
        }
        return Ok(true);
    }
    match op {
        EncodedOperation::BeginLayer { opacity: 0., .. } => {
            *depth = 1;
            Ok(true)
        }
        EncodedOperation::BeginAlphaMask {
            rect,
            radii,
            brush,
            transform,
            clips,
        } => {
            let panel = ResolvedClip {
                shape: Clip::RoundedRect(rect, radii),
                transform: *transform,
            };
            if transparent(brush) || visible_region(size, clips.iter().chain([&panel]))?.is_none() {
                *depth = 1;
                return Ok(true);
            }
            Ok(false)
        }
        EncodedOperation::Draw {
            primitive: Primitive::MaskedBackdropBlur { mask, .. },
            ..
        } if transparent(mask) => Ok(true),
        EncodedOperation::Draw {
            primitive:
                Primitive::BackdropBlur { rect, radii, .. }
                | Primitive::MaskedBackdropBlur { rect, radii, .. },
            transform,
            clips,
        } => {
            let panel = ResolvedClip {
                shape: Clip::RoundedRect(*rect, *radii),
                transform: *transform,
            };
            Ok(visible_region(size, clips.iter().chain([&panel]))?.is_none())
        }
        EncodedOperation::Draw { clips, .. } if !clips.is_empty() => {
            Ok(visible_region(size, clips.iter())?.is_none())
        }
        EncodedOperation::BeginLayerBlur { clips, .. }
            if !clips.is_empty() && visible_region(size, clips.iter())?.is_none() =>
        {
            *depth = 1;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn transparent(brush: &Brush) -> bool {
    match brush {
        Brush::Solid(color) => color.to_srgb()[3] == 0.,
        Brush::LinearGradient(_, _, stops)
        | Brush::RadialGradient { stops, .. }
        | Brush::SweepGradient { stops, .. } => {
            stops.iter().all(|stop| stop.color.to_srgb()[3] == 0.)
        }
    }
}

// The interior horizontal and vertical strips exclude every rounded corner.
// For fractional edges and sheared geometry keep Vello's exact antialiasing.
fn covers_region(clip: &ResolvedClip, region: Region) -> bool {
    let (rect, radii) = geometry(&clip.shape);
    let transform = kurbo::Affine::new(clip.transform.coefficients());
    if !super::pixel_aligned(rect, transform) {
        return false;
    }
    let [x0, y0, x1, y1] = rect.edges();
    let outer = transform.transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs());
    let left = f64::from(region.x) - outer.x0;
    let top = f64::from(region.y) - outer.y0;
    let right = outer.x1 - f64::from(region.x + region.size.width);
    let bottom = outer.y1 - f64::from(region.y + region.size.height);
    let dx = left.min(right);
    let dy = top.min(bottom);
    let [sx, _, _, sy, _, _] = transform.as_coeffs();
    let radius = radii.values().into_iter().map(f64::abs).fold(0., f64::max);
    dx >= 0. && dy >= 0. && (dx >= radius * sx.abs() || dy >= radius * sy.abs())
}

pub(super) fn visible_region<'a>(
    size: PixelSize,
    clips: impl Iterator<Item = &'a ResolvedClip>,
) -> Result<Option<Region>, Error> {
    let mut bounds = kurbo::Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height));
    for clip in clips {
        let [x0, y0, x1, y1] = geometry(&clip.shape).0.edges();
        super::checked([x0, y0, x1, y1])?;
        let matrix = affine(clip.transform.coefficients())?;
        if matrix.determinant() == 0.0 {
            return Ok(None);
        }
        let rect = matrix.transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs());
        bounds = bounds.intersect(rect.expand());
        if bounds.is_zero_area() {
            return Ok(None);
        }
    }
    Ok(Some(Region {
        x: bounds.x0 as u32,
        y: bounds.y0 as u32,
        size: PixelSize {
            width: bounds.width() as u32,
            height: bounds.height() as u32,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_sidebar_skips_only_fully_covered_masks() {
        let region = Region {
            x: 124,
            y: 64,
            size: PixelSize {
                width: 448,
                height: 512,
            },
        };
        let panel = ResolvedClip {
            shape: Clip::Rect(Rect::new(62., 32., 286., 480.)),
            transform: Affine::new([2., 0., 0., 2., 0., 0.]),
        };
        assert!(covers_region(&panel, region));
        let frame = ResolvedClip {
            shape: Clip::RoundedRect(Rect::new(10., 32., 640., 480.), CornerRadii::uniform(16.)),
            transform: panel.transform,
        };
        assert!(covers_region(&frame, region));
        assert!(!covers_region(&frame, Region { x: 20, ..region }));
        assert!(!covers_region(
            &ResolvedClip {
                transform: Affine::new([2., 0., 0., 2., 0., 0.25]),
                ..panel
            },
            region
        ));
    }

    #[test]
    fn invisible_nested_layers_never_allocate_or_split_batches() -> Result<(), Error> {
        let size = PixelSize {
            width: 256,
            height: 256,
        };
        let mut state = Visibility::default();
        let offscreen = [ResolvedClip {
            shape: Clip::Rect(Rect::new(0., 290., 100., 512.)),
            transform: Affine::IDENTITY,
        }];
        let brush = Brush::Solid(Color::from_rgba8(255, 255, 255, 0));
        let backdrop = Primitive::MaskedBackdropBlur {
            rect: Rect::new(4., 4., 100., 240.),
            radii: CornerRadii::default(),
            sigma: 30.,
            mask: brush,
        };
        for op in [
            EncodedOperation::BeginLayer {
                opacity: 1.,
                blend_mode: BlendMode::Screen,
            },
            EncodedOperation::BeginLayerBlur {
                sigma: 22.,
                transform: &Affine::IDENTITY,
                clips: &offscreen,
            },
            EncodedOperation::EndLayer,
            EncodedOperation::Draw {
                primitive: &backdrop,
                transform: &Affine::IDENTITY,
                clips: &[],
            },
            EncodedOperation::EndLayer,
        ] {
            assert!(state.omit(size, &Item::Operation(op))?);
        }
        assert!(state.deferred.is_empty());
        assert_eq!(state.culled_depth, 0);
        Ok(())
    }
}
