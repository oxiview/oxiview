//! Splits painter-order vector batches at operations that need neighboring pixels.

mod fade;
mod glass;
mod layout;
pub(super) use fade::fade_color;
pub(crate) use layout::Layout;
pub(super) use layout::{visible_draw, visible_ink};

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
use vello_gpu::{ClearSettings, RenderOptions, RenderTarget, TargetInit, kurbo, peniko};

impl Backend {
    pub(super) fn encode_effects(
        &mut self,
        gpu: super::DeviceQueue<'_>,
        encoder: &mut wgpu::CommandEncoder,
        input: &EncodedScene,
        target: Target<'_>,
        tiles: &Tiles,
    ) -> Result<(), Error> {
        self.encode_effect_region(
            gpu,
            encoder,
            input,
            (target, Region::full(target.size)),
            tiles,
        )
    }

    // Keep visibility and background-clear decisions in the original device
    // coordinates. Only painting and sampling shift into the local attachment.
    pub(super) fn encode_effect_region(
        &mut self,
        gpu: super::DeviceQueue<'_>,
        encoder: &mut wgpu::CommandEncoder,
        input: &EncodedScene,
        (target, area): (Target<'_>, Region),
        tiles: &Tiles,
    ) -> Result<(), Error> {
        self.plan_layers(input, tiles, target.size)?;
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
            area,
            last_mask: None,
        };
        pass.run(input, target.view.texture().clone(), tiles)?;
        if let Some((_, mask)) = pass.last_mask.take() {
            pass.backend.scratch.release(mask);
        }
        Ok(())
    }
}

#[derive(Default)]
struct Batch<'a> {
    clips: &'a [ResolvedClip],
    pending: bool,
    clear: Option<[f32; 4]>,
}

impl EffectFrame<'_> {
    fn finish_batch(&mut self, canvas: &wgpu::Texture, batch: &mut Batch<'_>) -> Result<(), Error> {
        let clear = batch.clear.take();
        if std::mem::take(&mut batch.pending) {
            self.paint()
                .set_clips(std::mem::take(&mut batch.clips), &[])?;
            let init = clear.map_or(TargetInit::SrcOver, |rgba| {
                TargetInit::Clear(ClearSettings::Viewport {
                    color: peniko::color::AlphaColor::new(rgba),
                })
            });
            self.flush(canvas, init)?;
        } else if let Some(color) = clear {
            // A backdrop or nested layer can be the first reader, before Vello
            // has had a chance to run its attachment clear.
            self.clear(&canvas.create_view(&Default::default()), color);
        }
        Ok(())
    }

    fn clear(&mut self, view: &wgpu::TextureView, color: [f32; 4]) {
        let [r, g, b, a] = color.map(f64::from);
        drop(self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
    }

    fn select(&mut self, area: Region) {
        self.area = area;
        self.backend
            .scene
            .reset_and_resize(area.size.width as u16, area.size.height as u16);
    }

    fn cached(
        &mut self,
        tile: &super::Tile,
        boundary: &oxiview_scene::EncodedLayerBoundary,
        batch: &mut Batch<'_>,
    ) -> Result<(), Error> {
        if tile.view.is_none() {
            return Ok(());
        }
        let clips = &boundary.clips[boundary.filter_clip_count..];
        let Some(inherited) = visible_ink(self.area, Some(tile.bounds), clips)? else {
            return Ok(());
        };
        let clips = &clips[inherited..];
        let mut paint = self.paint();
        paint.set_clips(std::mem::take(&mut batch.clips), &[])?;
        if let Some(rect) = boundary.surface {
            let mut panel = clips.to_vec();
            panel.push(ResolvedClip {
                shape: Clip::Rect(rect),
                transform: boundary.transform,
            });
            paint.tile(tile, &panel)?;
        } else {
            paint.tile(tile, clips)?;
        }
        batch.pending = true;
        Ok(())
    }

    fn start_batch<'a>(
        &mut self,
        input: &'a EncodedScene,
        canvas: &wgpu::Texture,
        tiles: &Tiles,
    ) -> Result<(usize, Batch<'a>), Error> {
        let mut first = tiles.first_draw();
        let mut batch = Batch {
            clear: (first == 0).then_some([0.; 4]),
            ..Batch::default()
        };
        // Effect groups blend after their parent batch. Consecutive opaque
        // backgrounds can initialize that batch directly, even for root blends.
        while batch.clear.is_some()
            && let Some(node) = input.nodes.get(first)
            && let Some(color) = super::viewport_background(node, self.size)?
        {
            batch.clear = Some(color);
            first += 1;
        }
        if self.area == Region::full(self.size)
            && !input.has_repaint_boundaries()
            && let Some(clear) = batch.clear
            && let Some(count) = self.backend.solids.prefix(&input.nodes[first..], self.size)
        {
            self.backend
                .solids
                .draw(self.device, self.encoder, canvas, clear);
            // Give the GPU the backdrop while we encode the dependent
            // filters. Queue order supplies the barrier without a CPU wait.
            let next = self.device.create_command_encoder(&Default::default());
            self.queue
                .submit([std::mem::replace(self.encoder, next).finish()]);
            first += count;
            batch.clear = None;
        }
        Ok((first, batch))
    }

    fn run(
        &mut self,
        input: &EncodedScene,
        mut canvas: wgpu::Texture,
        tiles: &Tiles,
    ) -> Result<(), Error> {
        let mut stack = Vec::new();
        let (first, mut batch) = self.start_batch(input, &canvas, tiles)?;
        let mut items = tiles.items(input, 0).enumerate().skip(first).peekable();
        while let Some((index, item)) = items.next() {
            if self.backend.layers.skip(index) {
                continue;
            }
            let op = match item {
                Item::Operation(op) => op,
                Item::Cached(tile, boundary) => {
                    self.cached(tile, boundary, &mut batch)?;
                    continue;
                }
            };
            if let EncodedOperation::Draw { primitive, .. } = op {
                if matches!(
                    primitive,
                    Primitive::BackdropGroup(_)
                        | Primitive::BackdropBlur { .. }
                        | Primitive::MaskedBackdropBlur { .. }
                ) {
                    if invisible(self.size, op)? {
                        continue;
                    }
                } else {
                    if let Some(inherited) = visible_draw(self.area, op)? {
                        if let Some(color) = fade_color(primitive) {
                            self.fade(&canvas, &mut batch, op, color, inherited)?;
                            continue;
                        }
                        self.paint().operation(op, &mut batch.clips, inherited)?;
                        batch.pending = true;
                    }
                    continue;
                }
            }
            let opening = if matches!(
                op,
                EncodedOperation::BeginLayer { .. }
                    | EncodedOperation::BeginLayerBlur { .. }
                    | EncodedOperation::BeginAlphaMask { .. }
            ) {
                let Some(area) = self.backend.layers.open()? else {
                    continue;
                };
                Some(area)
            } else {
                None
            };
            self.finish_batch(&canvas, &mut batch)?;
            if let Some(area) = opening {
                let next = self.backend.scratch.canvas(self.device, area.size);
                batch.clear = Some([0.; 4]);
                stack.push((
                    std::mem::replace(&mut canvas, next),
                    self.area,
                    Layer::from_op(op)?,
                ));
                self.select(area);
                continue;
            }
            if let EncodedOperation::EndLayer = op {
                let (parent, parent_area, layer) = stack
                    .pop()
                    .ok_or_else(|| invalid("unbalanced filter layer"))?;
                self.finish_layer(&canvas, &parent, parent_area, layer)?;
                self.backend.scratch.release(canvas);
                canvas = parent;
                self.select(parent_area);
                continue;
            }
            if let EncodedOperation::Draw {
                primitive: Primitive::BackdropGroup(group),
                transform,
                clips,
            } = op
            {
                self.group(&canvas, group, *transform, clips, &mut items)?;
            } else {
                self.draw_backdrop(op, &canvas)?;
            }
        }
        self.finish_batch(&canvas, &mut batch)
    }

    fn draw_backdrop(
        &mut self,
        op: EncodedOperation<'_>,
        canvas: &wgpu::Texture,
    ) -> Result<(), Error> {
        match op {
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
            _ => return Err(invalid("expected filter operation")),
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

impl<'a> Layer<'a> {
    fn from_op(op: EncodedOperation<'a>) -> Result<Self, Error> {
        match op {
            EncodedOperation::BeginLayer {
                opacity,
                blend_mode,
            } => Ok(Self::Composite(blend_mode, opacity)),
            EncodedOperation::BeginLayerBlur {
                sigma,
                transform,
                clips,
            } => Ok(Self::Blur {
                sigma,
                transform: *transform,
                clips,
            }),
            EncodedOperation::BeginAlphaMask {
                rect,
                radii,
                brush,
                transform,
                clips,
            } => Ok(Self::AlphaMask {
                panel: ResolvedClip {
                    shape: Clip::RoundedRect(rect, radii),
                    transform: *transform,
                },
                brush,
                clips,
            }),
            _ => Err(invalid("expected isolated layer")),
        }
    }
}

struct EffectFrame<'a> {
    backend: &'a mut Backend,
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    encoder: &'a mut wgpu::CommandEncoder,
    frame: Frame,
    external: &'a crate::external::Registry,
    size: PixelSize,
    area: Region,
    last_mask: Option<((PixelSize, CornerRadii, f64), wgpu::Texture)>,
}

impl EffectFrame<'_> {
    fn paint(&mut self) -> Paint<'_> {
        Paint {
            shift: self.area.shift(),
            scene: &mut self.backend.scene,
            atlas: &mut self.backend.atlas,
            glyphs: &mut self.backend.glyphs,
            frame: &mut self.frame,
            external: self.external,
            device: self.device,
            queue: self.queue,
        }
    }

    fn flush(&mut self, canvas: &wgpu::Texture, init: TargetInit<'_>) -> Result<(), Error> {
        let mut options = RenderOptions::default();
        options.target_init = init;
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
        #[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
        crate::profile::flushed();
        // Vello reuses uploaded paints and glyph data on the next render call.
        // Submit the commands using these buffers before encoding another batch.
        let next = self.device.create_command_encoder(&Default::default());
        self.queue
            .submit([std::mem::replace(self.encoder, next).finish()]);
        self.backend
            .scene
            .reset_and_resize(self.area.size.width as u16, self.area.size.height as u16);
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
        let Some(region) = visible_region(self.size, clips.iter().chain([panel]))?
            .and_then(|r| r.intersection(self.area))
        else {
            return Ok(());
        };
        let key = glass::mask_key(region, panel, brush, clips);
        let mask = if matches!(brush, Brush::Solid(color) if color.to_srgb()[3] == 1.0)
            && clips
                .iter()
                .chain([panel])
                .all(|clip| covers_region(clip, region))
        {
            None
        } else if let Some((_, mask)) = self.last_mask.as_ref().filter(|(id, _)| Some(*id) == key) {
            Some(mask.clone())
        } else {
            Some(self.coverage(region, Some(panel), brush, clips)?)
        };
        let kernels = GaussianKernel::for_transform(sigma, panel.transform);
        let region = region.relative_to(self.area);
        let mut passes = self.passes();
        let filtered = passes.gaussian(canvas, region, &kernels);
        passes.composite(
            canvas,
            &filtered,
            region,
            mask.as_ref(),
            Composite::Backdrop,
        );
        self.backend.scratch.release(filtered);
        if let Some(mask) = mask {
            if let Some(id) = key {
                if let Some((_, old)) = self.last_mask.replace((id, mask.clone()))
                    && old != mask
                {
                    self.backend.scratch.release(old);
                }
            } else {
                self.backend.scratch.release(mask);
            }
        }
        Ok(())
    }

    fn finish_layer(
        &mut self,
        child: &wgpu::Texture,
        parent: &wgpu::Texture,
        parent_area: Region,
        layer: Layer<'_>,
    ) -> Result<(), Error> {
        match layer {
            Layer::Composite(mode, opacity) => {
                let region = self.area.relative_to(parent_area);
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
                let Some(region) = visible_region(self.size, clips.iter())?
                    .and_then(|r| r.intersection(self.area))
                else {
                    return Ok(());
                };
                let mask = if clips.iter().all(|clip| covers_region(clip, region)) {
                    None
                } else {
                    let white = Brush::Solid(Color::from_rgba8(255, 255, 255, 255));
                    Some(self.coverage(region, None, &white, clips)?)
                };
                let kernels = GaussianKernel::for_transform(sigma, transform);
                let source = region.relative_to(self.area);
                let mut passes = self.passes();
                let filtered = passes.gaussian(child, source, &kernels);
                passes.composite(
                    parent,
                    &filtered,
                    region.relative_to(parent_area),
                    mask.as_ref(),
                    Composite::Layer(BlendMode::Normal, 1.0),
                );
                self.backend.scratch.release(filtered);
                if let Some(mask) = mask {
                    self.backend.scratch.release(mask);
                }
            }
            Layer::AlphaMask {
                panel,
                brush,
                clips,
            } => {
                let Some(region) = visible_region(self.size, clips.iter().chain([&panel]))?
                    .and_then(|r| r.intersection(self.area))
                else {
                    return Ok(());
                };
                let mask = self.coverage(region, Some(&panel), brush, clips)?;
                let source = region.relative_to(self.area);
                self.passes().composite(
                    parent,
                    child,
                    region.relative_to(parent_area),
                    Some(&mask),
                    Composite::Mask([source.x, source.y]),
                );
                self.backend.scratch.release(mask);
            }
        }
        Ok(())
    }

    fn passes(&mut self) -> blur::Passes<'_> {
        self.backend
            .filters
            .get_or_insert_with(|| Filters::new(self.device))
            .passes(self.device, self.encoder, &mut self.backend.scratch)
    }

    fn coverage(
        &mut self,
        region: Region,
        panel: Option<&ResolvedClip>,
        brush: &Brush,
        clips: &[ResolvedClip],
    ) -> Result<wgpu::Texture, Error> {
        let size = region.size;
        let mask = self.backend.scratch.canvas(self.device, size);
        self.backend
            .scene
            .reset_and_resize(size.width as u16, size.height as u16);
        let mut paint = self.paint();
        paint.shift = region.shift();
        paint.set_clips(&[], clips)?;
        let (rect, radii, transform) = if let Some(panel) = panel {
            let (rect, radii) = geometry(&panel.shape);
            (
                rect,
                radii,
                paint.shift * affine(panel.transform.coefficients())?,
            )
        } else {
            (
                Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height)),
                CornerRadii::default(),
                kurbo::Affine::IDENTITY,
            )
        };
        paint.scene.set_transform(transform);
        paint.draw(
            &Primitive::Fill(rect, radii, brush.clone()),
            transform,
            clips.is_empty(),
        )?;
        paint.set_clips(clips, &[])?;
        self.flush(&mask, TargetInit::Clear(Default::default()))?;
        Ok(mask)
    }
}

pub(super) fn geometry(clip: &Clip) -> (Rect, CornerRadii) {
    match *clip {
        Clip::Rect(rect) => (rect, CornerRadii::default()),
        Clip::RoundedRect(rect, radii) => (rect, radii),
    }
}

// A scroll clip outside the target cannot contribute pixels. Reject it before
// uploading images, opening temporary canvases or flushing the current batch.
// For layer filters only the final composite clip is safe to discard as a group.
fn invisible(size: PixelSize, op: EncodedOperation<'_>) -> Result<bool, Error> {
    match op {
        EncodedOperation::BeginLayer { opacity: 0., .. } => Ok(true),
        EncodedOperation::Draw {
            primitive: Primitive::BackdropGroup(group),
            transform,
            clips,
        } => {
            let bounds = group.bounds();
            let panel = ResolvedClip {
                shape: Clip::Rect(bounds),
                transform: *transform,
            };
            Ok(bounds.size().width() <= 0.
                || bounds.size().height() <= 0.
                || visible_region(size, clips.iter().chain([&panel]))?.is_none())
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
            Ok(transparent(brush) || visible_region(size, clips.iter().chain([&panel]))?.is_none())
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
        EncodedOperation::BeginLayerBlur { clips, .. }
            if !clips.is_empty() && visible_region(size, clips.iter())?.is_none() =>
        {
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
    fn clipped_filters_and_transparent_backdrops_are_invisible() -> Result<(), Error> {
        let size = PixelSize {
            width: 256,
            height: 256,
        };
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
            EncodedOperation::BeginLayerBlur {
                sigma: 22.,
                transform: &Affine::IDENTITY,
                clips: &offscreen,
            },
            EncodedOperation::Draw {
                primitive: &backdrop,
                transform: &Affine::IDENTITY,
                clips: &[],
            },
        ] {
            assert!(invisible(size, op)?);
        }
        Ok(())
    }
}
