//! Reuse a filtered surface on the render thread when only its final draws change.
//! The saved pixels undo the previous foreground before a new foreground is painted.

use super::{Backend, DeviceQueue, Error, Region, Target, Tiles, affine, kurbo};
use crate::vector::effects::visible_region;
use oxiview_scene::{
    Brush, Clip, ColorStop, EncodedNode, EncodedScene, PixelSize, Primitive, ResolvedClip,
};

pub(in crate::vector) struct SavedBackdrop {
    draws: Box<[EncodedNode]>,
    area: Region,
    pixels: wgpu::Texture,
}

impl SavedBackdrop {
    pub(in crate::vector) fn bytes(&self) -> usize {
        bytes(self.area.size)
    }
}

#[derive(Default)]
pub(super) struct Repaint {
    pub(super) saved: Option<SavedBackdrop>,
    pub(super) reused: bool,
}

impl Backend {
    pub(super) fn paint_surface(
        &mut self,
        gpu: DeviceQueue<'_>,
        target: Target<'_>,
        local: &EncodedScene,
        previous: Option<SavedBackdrop>,
        available: usize,
    ) -> Result<Repaint, Error> {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let size = target.size;
        self.scene
            .reset_and_resize(size.width as u16, size.height as u16);
        let Some((prefix, area)) = split(local, size, available, self) else {
            self.encode_effects(gpu, &mut encoder, local, target, &Tiles::default())?;
            gpu.queue.submit([encoder.finish()]);
            return Ok(Repaint::default());
        };
        let canvas = target.view.texture();
        let matching = previous
            .as_ref()
            .filter(|saved| saved.draws.as_ref() == prefix);
        let reused = matching.is_some();
        if let Some(saved) = matching {
            encoder.copy_texture_to_texture(
                saved.pixels.as_image_copy(),
                at(canvas, saved.area),
                saved.pixels.size(),
            );
        } else {
            let before = Tiles::surface_draws(0..prefix.len());
            self.encode_effects(gpu, &mut encoder, local, target, &before)?;
        }
        let saved = save_backdrop(gpu.device, &mut encoder, canvas, previous, prefix, area);
        let after = Tiles::surface_draws(prefix.len()..local.nodes.len());
        self.scene
            .reset_and_resize(size.width as u16, size.height as u16);
        self.encode_effects(gpu, &mut encoder, local, target, &after)?;
        gpu.queue.submit([encoder.finish()]);
        Ok(Repaint {
            saved: Some(saved),
            reused,
        })
    }
}

// Restoration and capture share one ordered encoder. A moving foreground
// with the same extent can recycle its texture immediately after the read.
fn save_backdrop(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    canvas: &wgpu::Texture,
    previous: Option<SavedBackdrop>,
    prefix: &[EncodedNode],
    area: Region,
) -> SavedBackdrop {
    let mut saved = match previous {
        Some(old) if old.area.size == area.size => {
            let mut old = old;
            if old.draws.as_ref() == prefix {
                if old.area == area {
                    return old;
                }
            } else {
                old.draws = prefix.into();
            }
            old
        }
        _ => SavedBackdrop {
            draws: prefix.into(),
            area,
            pixels: crate::blur::canvas(device, area.size),
        },
    };
    saved.area = area;
    encoder.copy_texture_to_texture(
        at(canvas, area),
        saved.pixels.as_image_copy(),
        saved.pixels.size(),
    );
    saved
}

fn at(texture: &wgpu::Texture, area: Region) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        origin: wgpu::Origin3d {
            x: area.x,
            y: area.y,
            z: 0,
        },
        ..texture.as_image_copy()
    }
}

fn bytes(size: PixelSize) -> usize {
    size.width as usize * size.height as usize * 8
}

// A complete flat draw comparison includes transforms, clip stacks, blur
// parameters and all halo contributors. No spatial guess about blur inputs.
fn split<'a>(
    local: &'a EncodedScene,
    size: PixelSize,
    available: usize,
    backend: &Backend,
) -> Option<(&'a [EncodedNode], Region)> {
    if available == 0 || !local.has_blurs() {
        return None;
    }
    let last = local.nodes.iter().rposition(|node| {
        matches!(
            node,
            EncodedNode::Draw {
                primitive: Primitive::BackdropBlur { .. }
                    | Primitive::MaskedBackdropBlur { .. }
                    | Primitive::BackdropGroup(_),
                ..
            }
        )
    })?;
    let (prefix, foreground) = local.nodes.split_at(last + 1);
    let EncodedNode::Draw {
        primitive,
        transform,
        clips,
    } = prefix.last()?
    else {
        return None;
    };
    let (rect, radii) = match primitive {
        Primitive::BackdropBlur { rect, radii, .. } => (rect, radii),
        Primitive::BackdropGroup(group) if group.panes.len() == 1 => {
            let (rect, radii) = group.panes.first()?;
            (rect, radii)
        }
        Primitive::MaskedBackdropBlur {
            rect,
            radii,
            mask: Brush::Solid(color),
            ..
        } if color.to_srgb()[3] > 0. => (rect, radii),
        _ => return None,
    };
    // Keep a pane's tint and border in the same pass as its blur.
    if let Some(EncodedNode::Draw {
        primitive: Primitive::Fill(tint, ..) | Primitive::Stroke(tint, ..),
        ..
    }) = foreground.first()
        && tint == rect
    {
        return None;
    }
    // A culled filter never terminates a Vello batch. Splitting at one
    // would introduce an extra rounding boundary into the surrounding paint.
    let panel = ResolvedClip {
        shape: Clip::RoundedRect(*rect, *radii),
        transform: *transform,
    };
    visible_region(size, clips.iter().chain([&panel])).ok()??;
    let area = foreground_bounds(foreground, size, backend)?;
    // A large overlay is likely the pane's own tint. Avoid storing a
    // second full surface and leave space for the normal placement cache.
    let limit = bytes(size) / 4;
    if bytes(area.size) > available.min(limit) || !bounded_key(prefix, limit.min(64 << 10)) {
        return None;
    }
    Some((prefix, area))
}

fn bounded_key(draws: &[EncodedNode], limit: usize) -> bool {
    let mut cost = std::mem::size_of_val(draws);
    if cost > limit {
        return false;
    }
    for node in draws {
        let EncodedNode::Draw {
            primitive, clips, ..
        } = node
        else {
            return false;
        };
        // Charge the complete size of any retained gradients and images,
        // even when the pixels are shared. Leave fonts and paths uncached.
        let extra = match primitive {
            Primitive::BackdropBlur { .. } => 0,
            Primitive::BackdropGroup(group) => std::mem::size_of_val(group.panes.as_ref()),
            Primitive::MaskedBackdropBlur { mask: brush, .. }
            | Primitive::Fill(_, _, brush)
            | Primitive::Stroke(_, _, _, brush) => match brush {
                Brush::Solid(_) => 0,
                Brush::LinearGradient(_, _, stops)
                | Brush::RadialGradient { stops, .. }
                | Brush::SweepGradient { stops, .. } => stops.len() * size_of::<ColorStop>(),
            },
            Primitive::Image(_, image) => image.pixels().len(),
            _ => return false,
        };
        cost = cost
            .saturating_add(extra)
            .saturating_add(clips.len() * size_of::<ResolvedClip>());
        if cost > limit {
            return false;
        }
    }
    true
}

// Restrict the copy to bounded ink, including its antialias fringe.
// Clips may shrink ink, but never expand it.
fn foreground_bounds(draws: &[EncodedNode], size: PixelSize, backend: &Backend) -> Option<Region> {
    let mut union: Option<kurbo::Rect> = None;
    for node in draws {
        let EncodedNode::Draw {
            primitive,
            transform,
            ..
        } = node
        else {
            return None;
        };
        let matrix = affine(transform.coefficients()).ok()?;
        let ink = match primitive {
            Primitive::Glyph(glyph) if glyph.kind == oxiview_base::GlyphKind::Outline => {
                backend.glyphs.ink_bounds(glyph, matrix).ok()??
            }
            Primitive::Fill(rect, ..) | Primitive::Image(rect, _) | Primitive::Stroke(rect, ..) => {
                let pad = if let Primitive::Stroke(_, _, width, _) = primitive {
                    width / 2.
                } else {
                    0.
                };
                let [x0, y0, x1, y1] = rect.edges();
                matrix.transform_rect_bbox(kurbo::Rect::new(x0, y0, x1, y1).abs().inflate(pad, pad))
            }
            _ => return None,
        };
        // Fall back for far-away geometry outside Vello's u16 extent.
        if [ink.x0, ink.y0, ink.x1, ink.y1]
            .iter()
            .any(|v| !v.is_finite() || v.abs() > f64::from(u16::MAX))
        {
            return None;
        }
        union = Some(union.map_or(ink, |bounds| bounds.union(ink)));
    }
    let viewport = kurbo::Rect::new(0., 0., f64::from(size.width), f64::from(size.height));
    let area = union?.expand().inflate(2., 2.).intersect(viewport);
    if area.is_zero_area() {
        return None;
    }
    Some(Region {
        x: area.x0 as u32,
        y: area.y0 as u32,
        size: PixelSize {
            width: area.width() as u32,
            height: area.height() as u32,
        },
    })
}
