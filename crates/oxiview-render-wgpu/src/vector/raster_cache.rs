//! Measures unclipped device-space ink and submits tight offscreen boundary rasters.

use super::{
    Backend, Error, Paint, PixelSize, affine, bezier, checked,
    layer_cache::{Placement, RasterMode, Tile, Tiles, soft_clips},
    source_key, stroke,
};
use crate::external::Registry;
use oxiview_scene::{
    EncodedLayerBoundary, EncodedOperation, EncodedScene, ExternalTextureId, Primitive,
};
use vello_gpu::{
    RenderTarget,
    kurbo::{self, Shape},
};

struct Raster {
    bounds: kurbo::Rect,
    external: Vec<(ExternalTextureId, Option<u64>)>,
}

// A row of dots or glyphs usually extends rightward below every previous
// row. Only irregular placements need to examine individual covered pixels.
#[derive(Default)]
struct Coverage {
    previous_rows: Option<kurbo::Rect>,
    row: Option<kurbo::Rect>,
    ink: Vec<kurbo::Rect>,
}

impl Coverage {
    fn add(&mut self, pixels: kurbo::Rect) -> bool {
        let overlaps = |r: &kurbo::Rect| !r.intersect(pixels).is_zero_area();
        if let Some(row) = self.row
            && row.y1 <= pixels.y0
        {
            self.previous_rows = Some(self.previous_rows.map_or(row, |prev| prev.union(row)));
            self.row = None;
        }
        if (self.previous_rows.as_ref().is_some_and(overlaps)
            || self.row.as_ref().is_some_and(overlaps))
            && self.ink.iter().any(overlaps)
        {
            return false;
        }
        self.row = Some(self.row.map_or(pixels, |row| row.union(pixels)));
        self.ink.push(pixels);
        true
    }
}

impl Backend {
    pub(super) fn prepare_tiles(
        &mut self,
        gpu: super::DeviceQueue<'_>,
        cache: &mut super::LayerCache,
        input: &EncodedScene,
        external: &Registry,
        target: super::Target<'_>,
    ) -> Result<Tiles, Error> {
        let mut tiles = cache.hits(input, external);
        let mut skip_until = 0;
        for (index, boundary) in input.repaint_boundaries().iter().enumerate() {
            if boundary.opening < skip_until {
                continue;
            }
            if boundary.surface.is_some() {
                if tiles.0.contains_key(&boundary.opening) {
                    skip_until = boundary.closing;
                    continue;
                }
                if let Some(tile) = self.prepare_surface(gpu, cache, input, boundary, target)? {
                    tiles.0.insert(boundary.opening, tile);
                    skip_until = boundary.closing;
                } else {
                    cache.stats.bypasses += 1;
                }
                continue;
            }
            // Avoid rasterizing a whole scrolled-out boundary before its draws
            // can be culled by the effect pass. Parent filter clips apply later.
            if cache.effects
                && super::effects::visible_region(
                    target.size,
                    boundary.clips[boundary.filter_clip_count..].iter(),
                )?
                .is_none()
            {
                tiles.0.insert(
                    boundary.opening,
                    Tile {
                        mode: RasterMode::Filtered,
                        bounds: kurbo::Rect::ZERO,
                        view: None,
                    },
                );
                continue;
            }
            if tiles.0.contains_key(&boundary.opening) {
                continue;
            }
            let placement = Placement::new(boundary);
            // Cache innermost boundaries so a changing parent can still reuse its children.
            let nested = input
                .repaint_boundaries()
                .get(index + 1)
                .is_some_and(|next| next.opening < boundary.closing);
            if cache.enabled
                && cache.budget != 0
                && !nested
                && let Some(placement) = placement
                && let Some(raster) = self.measure(input, boundary, external, cache.effects)?
            {
                let mut tile = Tile {
                    mode: RasterMode::new(boundary, cache.effects),
                    bounds: raster.bounds,
                    view: None,
                };
                let size = tile.size();
                let limit = gpu.device.limits().max_texture_dimension_2d.min(4096);
                if raster.bounds.width() <= f64::from(limit)
                    && raster.bounds.height() <= f64::from(limit)
                    && cache.reserve(boundary.id, placement, &mut tile)
                {
                    if size.width != 0 && size.height != 0 {
                        let view = tile.view.take().unwrap_or_else(|| {
                            crate::blur::canvas(gpu.device, size).create_view(&Default::default())
                        });
                        self.rasterize(
                            gpu,
                            input,
                            boundary,
                            super::Target {
                                view: &view,
                                external,
                                size,
                            },
                            &tile,
                        )?;
                        tile.view = Some(view);
                    }
                    cache.store(boundary, placement, tile.clone(), raster.external);
                    tiles.0.insert(boundary.opening, tile);
                    continue;
                }
            }
            cache.stats.bypasses += 1;
        }
        Ok(tiles)
    }

    fn measure(
        &self,
        input: &EncodedScene,
        boundary: &EncodedLayerBoundary,
        registry: &Registry,
        effects: bool,
    ) -> Result<Option<Raster>, Error> {
        let mut bounds: Option<kurbo::Rect> = None;
        let mut external = Vec::new();
        // A fractional mask applied to overlapping paints cannot be factored
        // out of source-over. Only lift it across draws with disjoint pixel ink.
        let soft = soft_clips(boundary);
        let mut covered = Coverage::default();
        for op in contents(input, boundary) {
            let EncodedOperation::Draw {
                primitive,
                transform,
                clips,
            } = op
            else {
                if matches!(
                    op,
                    EncodedOperation::BeginLayerBlur { .. }
                        | EncodedOperation::BeginAlphaMask { .. }
                ) || (effects && matches!(op, EncodedOperation::BeginLayer { .. }))
                {
                    return Ok(None);
                }
                continue;
            };
            // The direct Vello tile path cannot apply a float tint to a ramp.
            if super::effects::fade_color(primitive).is_some() {
                return Ok(None);
            }
            if let Primitive::ExternalTexture(_, image) = primitive
                && !external.iter().any(|&(id, _)| id == image.id)
            {
                external.push((image.id, registry.revision(image.id)));
            }
            let matrix = affine(transform.coefficients())?;
            let mut rect = match primitive {
                Primitive::Fill(rect, ..)
                | Primitive::Image(rect, _)
                | Primitive::ExternalTexture(rect, _) => {
                    matrix.transform_rect_bbox(device_rect(*rect)?)
                }
                Primitive::Stroke(rect, _, width, _) => {
                    matrix.transform_rect_bbox(device_rect(*rect)?.inflate(width / 2., width / 2.))
                }
                Primitive::FillPath(path, ..) => {
                    (matrix * bezier(path.commands(), matrix)?).bounding_box()
                }
                Primitive::StrokePath(path, style, _) => {
                    let commands = style
                        .trimmed_commands(path)
                        .map_err(|e| Error::SceneEncoding(e.to_string()))?;
                    let path = bezier(&commands, matrix)?;
                    let pen = stroke(*style, &path)?;
                    let outline = kurbo::stroke(path, &pen, &kurbo::StrokeOpts::default(), 0.01);
                    (matrix * outline).bounding_box()
                }
                Primitive::Glyph(glyph) => {
                    let Some(bounds) = self.glyphs.ink_bounds(glyph, matrix)? else {
                        return Ok(None);
                    };
                    bounds
                }
                Primitive::BackdropGroup(_)
                | Primitive::BackdropBlur { .. }
                | Primitive::MaskedBackdropBlur { .. } => {
                    return Ok(None);
                }
            };
            checked([rect.x0, rect.y0, rect.x1, rect.y1])?;
            if let Primitive::Fill(.., oxiview_scene::Brush::Solid(color)) = primitive
                && super::valid_color(*color)?[3] == 0.
            {
                continue;
            }
            // Only descendant clips belong to the raster. Keep incoming viewport clips on the quad.
            for clip in &clips[boundary.clips.len() - boundary.filter_clip_count..] {
                let (clip_rect, _) = super::effects::geometry(&clip.shape);
                rect = rect.intersect(
                    affine(clip.transform.coefficients())?
                        .transform_rect_bbox(device_rect(clip_rect)?)
                        .expand(),
                );
            }
            if !rect.is_zero_area() {
                if soft && !covered.add(rect.expand()) {
                    return Ok(None);
                }
                bounds = Some(bounds.map_or(rect, |old| old.union(rect)));
            }
        }
        Ok(Some(Raster {
            bounds: bounds.unwrap_or_default().expand(),
            external,
        }))
    }

    fn rasterize(
        &mut self,
        gpu: super::DeviceQueue<'_>,
        input: &EncodedScene,
        boundary: &EncodedLayerBoundary,
        target: super::Target<'_>,
        tile: &Tile,
    ) -> Result<(), Error> {
        let super::DeviceQueue { device, queue } = gpu;
        let PixelSize { width, height } = target.size;
        self.scene.reset_and_resize(width as u16, height as u16);
        let nodes = &input.nodes[boundary.opening + 1..boundary.closing];
        let mut frame = self
            .atlas
            .frame(nodes.iter().filter_map(source_key).collect());
        let mut paint = Paint {
            scene: &mut self.scene,
            atlas: &mut self.atlas,
            glyphs: &mut self.glyphs,
            external: target.external,
            device,
            queue,
            frame: &mut frame,
            shift: kurbo::Affine::translate((-tile.bounds.x0, -tile.bounds.y0)),
        };
        // Match the intermediate precision and blend isolation of the direct layer.
        let isolate = tile.mode == RasterMode::Isolated;
        if isolate {
            paint.scene.push_opacity_layer(1.);
        }
        let mut clips = &[][..];
        let inherited = boundary.clips.len() - boundary.filter_clip_count;
        for op in contents(input, boundary) {
            paint.operation(op, &mut clips, inherited)?;
        }
        paint.set_clips(clips, &[])?;
        if isolate {
            paint.scene.pop_layer();
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        self.renderer
            .render(
                &self.scene,
                &mut self.resources,
                &mut encoder,
                RenderTarget {
                    view: target.view,
                    depth_view: None,
                },
                &frame.bindings,
                Default::default(),
            )
            .map_err(|e| Error::SceneEncoding(e.to_string()))?;
        // A subsequent Vello render overwrites the shared scene and paint buffers.
        queue.submit([encoder.finish()]);
        Ok(())
    }
}

fn contents<'a>(
    input: &'a EncodedScene,
    boundary: &EncodedLayerBoundary,
) -> impl Iterator<Item = EncodedOperation<'a>> {
    input
        .operations()
        .skip(boundary.opening + 1)
        .take(boundary.closing - boundary.opening - 1)
}

fn device_rect(rect: oxiview_base::Rect) -> Result<kurbo::Rect, Error> {
    let [x0, y0, x1, y1] = rect.edges();
    checked([x0, y0, x1, y1])?;
    Ok(kurbo::Rect::new(x0, y0, x1, y1).abs())
}

#[cfg(test)]
mod tests {
    use super::Coverage;
    use vello_gpu::kurbo::Rect;

    #[test]
    fn soft_clip_coverage_accepts_gaps_but_checks_old_rows_after_reordering() {
        let mut covered = Coverage::default();
        for y in [0., 12., 24.] {
            for x in [0., 12., 24.] {
                assert!(covered.add(Rect::new(x, y, x + 5., y + 7.)));
            }
        }
        assert!(covered.add(Rect::new(5., 0., 12., 7.)));
        assert!(!covered.add(Rect::new(13., 13., 15., 15.)));
        assert!(!covered.add(Rect::new(24., 6., 27., 20.)));
    }
}
