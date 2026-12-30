//! Repair small changes beneath one exact backdrop on the render thread.
//! A second halo supplies unchanged input around the output pixels being replaced.

use super::{
    Backend, DeviceQueue, EncodedNode, EncodedScene, Error, GaussianKernel, Primitive, Region,
    Target, Tiles, kurbo,
};
use crate::vector::pixel_aligned;
use oxiview_base::{Affine, CornerRadii, Rect};
use oxiview_scene::{Brush, PixelSize};

pub(super) struct Patch {
    input: Region,
    output: Region,
}

// Keep only flat, solid rectangles with no clip allocations. Retaining the
// previous draw list costs at most one quarter of the texture and 16 draws.
pub(super) fn eligible(scene: &EncodedScene, size: PixelSize) -> bool {
    let nodes = scene.nodes.as_slice();
    if !(2..=16).contains(&nodes.len())
        || std::mem::size_of_val(nodes) > size.width as usize * size.height as usize * 2
    {
        return false;
    }
    let Some((filter, draws)) = nodes.split_last() else {
        return false;
    };
    let EncodedNode::Draw {
        primitive: Primitive::BackdropBlur { rect, radii, .. },
        transform,
        clips,
    } = filter
    else {
        return false;
    };
    clips.is_empty()
        && *radii == CornerRadii::default()
        && bounds(*rect, *transform).is_some()
        && draws.iter().all(|draw| fill_bounds(draw).is_some())
}

fn bounds(rect: Rect, transform: Affine) -> Option<kurbo::Rect> {
    let matrix = kurbo::Affine::new(transform.coefficients());
    let [l, t, r, b] = rect.edges();
    if !pixel_aligned(rect, matrix) || l >= r || t >= b {
        return None;
    }
    let ink = matrix.transform_rect_bbox(kurbo::Rect::new(l, t, r, b));
    let edges = [ink.x0, ink.y0, ink.x1, ink.y1];
    (!ink.is_zero_area() && edges.iter().all(|edge| edge.abs() <= 65535.)).then_some(ink)
}

fn fill_bounds(draw: &EncodedNode) -> Option<kurbo::Rect> {
    let EncodedNode::Draw {
        primitive: Primitive::Fill(rect, radii, Brush::Solid(_)),
        transform,
        clips,
    } = draw
    else {
        return None;
    };
    if !clips.is_empty() || *radii != CornerRadii::default() {
        return None;
    }
    bounds(*rect, *transform)
}

pub(super) fn damage(old: &[EncodedNode], scene: &EncodedScene, size: PixelSize) -> Option<Patch> {
    let (filter, draws) = scene.nodes.split_last()?;
    let (prior, before) = old.split_last()?;
    if filter != prior || draws.len() != before.len() {
        return None;
    }
    let EncodedNode::Draw {
        primitive: Primitive::BackdropBlur { rect, sigma, .. },
        transform,
        ..
    } = filter
    else {
        return None;
    };
    let pane = bounds(*rect, *transform)?;
    let mut changed: Option<kurbo::Rect> = None;
    for (last, now) in before.iter().zip(draws) {
        if last != now {
            let both = fill_bounds(last)?.union(fill_bounds(now)?);
            changed = Some(changed.map_or(both, |area| area.union(both)));
        }
    }
    let [rx, ry] = GaussianKernel::for_transform(*sigma, *transform).map(|k| k.radius() as f64);
    let output = changed?.inflate(rx, ry);
    let input = output.inflate(rx, ry);
    let canvas = kurbo::Rect::new(0., 0., f64::from(size.width), f64::from(size.height));
    if output.intersect(pane) != output
        || input.intersect(canvas) != input
        || input.width() * input.height() > canvas.width() * canvas.height() * 0.5
    {
        return None;
    }
    // A large translation can cancel a large local origin. Shifting the
    // attachment first must yield the same pixel edges as cropping afterwards.
    let shift = kurbo::Affine::translate((-input.x0, -input.y0));
    for draw in draws {
        let EncodedNode::Draw {
            primitive: Primitive::Fill(rect, ..),
            transform,
            ..
        } = draw
        else {
            return None;
        };
        let [l, t, r, b] = rect.edges();
        let matrix = shift * kurbo::Affine::new(transform.coefficients());
        if matrix.transform_rect_bbox(kurbo::Rect::new(l, t, r, b))
            != shift.transform_rect_bbox(fill_bounds(draw)?)
        {
            return None;
        }
    }
    let region = |r: kurbo::Rect| Region {
        x: r.x0 as u32,
        y: r.y0 as u32,
        size: PixelSize {
            width: r.width() as u32,
            height: r.height() as u32,
        },
    };
    Some(Patch {
        input: region(input),
        output: region(output),
    })
}

impl Backend {
    pub(super) fn repair_background(
        &mut self,
        gpu: DeviceQueue<'_>,
        target: Target<'_>,
        local: &EncodedScene,
        patch: Patch,
    ) -> Result<(), Error> {
        let Patch { input, output } = patch;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let canvas = self.scratch.canvas(gpu.device, input.size);
        let cropped = Target {
            view: &canvas.create_view(&Default::default()),
            ..target
        };
        self.scene
            .reset_and_resize(input.size.width as u16, input.size.height as u16);
        self.encode_effect_region(
            gpu,
            &mut encoder,
            local,
            (cropped, input),
            &Tiles::default(),
        )?;
        let source = wgpu::Origin3d {
            x: output.x - input.x,
            y: output.y - input.y,
            z: 0,
        };
        let destination = wgpu::Origin3d {
            x: output.x,
            y: output.y,
            z: 0,
        };
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                origin: source,
                ..canvas.as_image_copy()
            },
            wgpu::TexelCopyTextureInfo {
                origin: destination,
                ..target.view.texture().as_image_copy()
            },
            wgpu::Extent3d {
                width: output.size.width,
                height: output.size.height,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit([encoder.finish()]);
        self.scratch.release(canvas);
        Ok(())
    }
}
