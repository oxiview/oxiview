//! Translates resolved draws, clip stacks and cached texels into Vello paint operations.

use super::*;

pub(super) struct Paint<'a> {
    pub(super) shift: kurbo::Affine,
    pub(super) scene: &'a mut vello_gpu::Scene,
    pub(super) atlas: &'a mut Atlas,
    pub(super) glyphs: &'a mut GlyphPainter,
    pub(super) frame: &'a mut Frame,
    pub(super) external: &'a crate::external::Registry,
    pub(super) device: &'a wgpu::Device,
    pub(super) queue: &'a wgpu::Queue,
}

impl Paint<'_> {
    pub(super) fn operation<'a>(
        &mut self,
        op: EncodedOperation<'a>,
        active: &mut &'a [ResolvedClip],
        inherited: usize,
    ) -> Result<(), Error> {
        match op {
            EncodedOperation::BeginLayer {
                opacity,
                blend_mode,
            } => {
                self.set_clips(active, &[])?;
                *active = &[];
                self.scene.push_layer(
                    None,
                    Some(blend(blend_mode)),
                    Some(opacity as f32),
                    None,
                    None,
                );
            }
            EncodedOperation::EndLayer => {
                self.set_clips(active, &[])?;
                *active = &[];
                self.scene.pop_layer();
            }
            EncodedOperation::BeginLayerBlur { .. } | EncodedOperation::BeginAlphaMask { .. } => {
                return Err(invalid("missing blur pass"));
            }
            EncodedOperation::Draw {
                primitive,
                transform,
                clips,
            } => {
                let transform = self.shift * affine(transform.coefficients())?;
                if transform.determinant() != 0.0 {
                    let clips = &clips[inherited..];
                    self.set_clips(active, clips)?;
                    *active = clips;
                    self.scene.set_transform(transform);
                    self.draw(primitive, transform, clips.is_empty())?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn tile(&mut self, tile: &Tile, clips: &[ResolvedClip]) -> Result<(), Error> {
        if let Some(view) = &tile.view {
            let isolate = tile.mode == layer_cache::RasterMode::Clipped;
            if isolate {
                self.scene.push_opacity_layer(1.);
            }
            self.set_clips(&[], clips)?;
            let id = self.frame.bind_view(view.clone());
            self.scene.set_transform(
                self.shift * kurbo::Affine::translate(tile.bounds.origin().to_vec2()),
            );
            self.scene.reset_paint_transform();
            self.scene.set_paint(Image {
                image: vello_gpu::ImageSource::external_texture(
                    id,
                    vello_gpu::TextureRegion::Full,
                    true,
                ),
                sampler: peniko::ImageSampler::default().with_quality(peniko::ImageQuality::Low),
            });
            self.scene
                .fill_rect(&kurbo::Rect::from_origin_size((0., 0.), tile.bounds.size()));
            self.set_clips(clips, &[])?;
            if isolate {
                self.scene.pop_layer();
            }
        }
        Ok(())
    }

    pub(super) fn set_clips(
        &mut self,
        previous: &[ResolvedClip],
        next: &[ResolvedClip],
    ) -> Result<(), Error> {
        // Clip paths mask individual draws. Retain the common prefix across
        // adjacent draws to reuse their rasterized intersections.
        let shared = previous
            .iter()
            .zip(next)
            .take_while(|(a, b)| a == b)
            .count();
        for _ in shared..previous.len() {
            self.scene.pop_clip();
        }
        for clip in next.iter().skip(shared) {
            self.scene
                .set_transform(self.shift * affine(clip.transform.coefficients())?);
            let (rect, radii) = match clip.shape {
                Clip::Rect(rect) => (rect, CornerRadii::default()),
                Clip::RoundedRect(rect, radii) => (rect, radii),
            };
            if radii == CornerRadii::default() {
                let [x0, y0, x1, y1] = rect.edges();
                checked([x0, y0, x1, y1])?;
                self.scene
                    .push_clip_rect(&kurbo::Rect::new(x0, y0, x1, y1).abs());
            } else {
                self.scene.push_clip_path(&rounded(rect, radii)?);
            }
        }
        Ok(())
    }

    pub(super) fn draw(
        &mut self,
        primitive: &Primitive,
        transform: kurbo::Affine,
        unclipped: bool,
    ) -> Result<(), Error> {
        self.scene.reset_paint_transform();
        match primitive {
            Primitive::Fill(rect, radii, brush) => {
                if unclipped && *radii == CornerRadii::default() && pixel_aligned(*rect, transform)
                {
                    let [x0, y0, x1, y1] = rect.edges();
                    checked([x0, y0, x1, y1])?;
                    if self.brush(brush)? {
                        self.scene
                            .fill_rect(&kurbo::Rect::new(x0, y0, x1, y1).abs());
                    }
                } else {
                    let path = rounded(*rect, *radii)?;
                    if self.brush(brush)? {
                        self.scene.fill_path(&path);
                    }
                }
            }
            Primitive::FillPath(path, rule, brush) => {
                let path = bezier(path.commands(), transform)?;
                if self.brush(brush)? {
                    self.scene.set_fill_rule(match rule {
                        FillRule::NonZero => peniko::Fill::NonZero,
                        FillRule::EvenOdd => peniko::Fill::EvenOdd,
                    });
                    self.scene.fill_path(&path);
                    self.scene.set_fill_rule(peniko::Fill::NonZero);
                }
            }
            Primitive::Stroke(rect, radii, width, brush) if *width > 0.0 => {
                checked([*width])?;
                let path = rounded(*rect, *radii)?;
                if self.brush(brush)? {
                    self.scene.set_stroke(kurbo::Stroke::new(*width));
                    self.scene.stroke_path(&path);
                }
            }
            Primitive::StrokePath(path, style, brush) if style.width > 0.0 => {
                let commands = style
                    .trimmed_commands(path)
                    .map_err(|error| Error::SceneEncoding(error.to_string()))?;
                if commands.is_empty() {
                    return Ok(());
                }
                checked([style.width])?;
                let path = bezier(&commands, transform)?;
                let stroke = stroke(*style, &path)?;
                if self.brush(brush)? {
                    self.scene.set_stroke(stroke);
                    self.scene.stroke_path(&path);
                }
            }
            Primitive::Stroke(..) | Primitive::StrokePath(..) => {}
            Primitive::Image(rect, image) => self.image(*rect, image)?,
            Primitive::ExternalTexture(rect, external) => {
                if let Some((id, size)) = self.frame.external(self.external, external) {
                    self.scene.set_paint(Image {
                        image: vello_gpu::ImageSource::external_texture(
                            id,
                            vello_gpu::TextureRegion::Full,
                            true,
                        ),
                        sampler: peniko::ImageSampler::default()
                            .with_quality(peniko::ImageQuality::Medium),
                    });
                    self.image_rect(*rect, size)?;
                } else {
                    self.image(*rect, external.fallback_image())?;
                }
            }
            Primitive::BackdropGroup(_)
            | Primitive::BackdropBlur { .. }
            | Primitive::MaskedBackdropBlur { .. } => {
                return Err(invalid("missing backdrop pass"));
            }
            Primitive::Glyph(glyph) => match glyph.kind {
                GlyphKind::Outline => {
                    self.texture(Source::Solid(valid_color(glyph.color)?))?;
                    let (path, placement) = self.glyphs.outline(glyph, transform)?;
                    self.scene.set_transform(placement);
                    self.scene.fill_path(&path);
                }
                GlyphKind::Color => self.glyphs.color(self.scene, glyph, transform)?,
            },
        }
        Ok(())
    }

    fn image(&mut self, rect: Rect, image: &crate::RgbaImage) -> Result<(), Error> {
        self.texture(Source::Image(image))?;
        self.image_rect(
            rect,
            PixelSize {
                width: image.width(),
                height: image.height(),
            },
        )
    }

    fn image_rect(&mut self, rect: Rect, size: PixelSize) -> Result<(), Error> {
        let [x0, y0, x1, y1] = rect.edges();
        checked([x0, y0, x1, y1])?;
        self.scene.set_paint_transform(kurbo::Affine::new([
            (x1 - x0) / f64::from(size.width),
            0.0,
            0.0,
            (y1 - y0) / f64::from(size.height),
            x0,
            y0,
        ]));
        self.scene
            .fill_rect(&kurbo::Rect::new(x0, y0, x1, y1).abs());
        Ok(())
    }

    fn brush(&mut self, brush: &Brush) -> Result<bool, Error> {
        match brush {
            Brush::Solid(color) => {
                let rgba = valid_color(*color)?;
                if rgba[3] == 0.0 {
                    return Ok(false);
                }
                if rgba[3] == 1.0
                    && rgba[..3]
                        .iter()
                        .all(|&channel| channel == 0.0 || channel == 1.0)
                {
                    // Both Vello's packed solid and our half-float atlas represent
                    // these colors exactly. The solid skips a texture sample.
                    self.scene
                        .set_paint(peniko::color::AlphaColor::<peniko::color::Srgb>::new(rgba));
                } else {
                    self.texture(Source::Solid(rgba))?;
                }
            }
            Brush::LinearGradient(start, end, stops) => {
                checked([start.x(), start.y(), end.x(), end.y()])?;
                self.gradient(
                    peniko::Gradient::new_linear((start.x(), start.y()), (end.x(), end.y())),
                    stops,
                )?;
            }
            Brush::RadialGradient {
                start_center,
                start_radius,
                end_center,
                end_radius,
                stops,
            } => {
                checked([
                    start_center.x(),
                    start_center.y(),
                    *start_radius,
                    end_center.x(),
                    end_center.y(),
                    *end_radius,
                ])?;
                self.gradient(
                    peniko::Gradient::new_two_point_radial(
                        (start_center.x(), start_center.y()),
                        *start_radius as f32,
                        (end_center.x(), end_center.y()),
                        *end_radius as f32,
                    ),
                    stops,
                )?;
            }
            Brush::SweepGradient {
                center,
                start_angle,
                end_angle,
                stops,
            } => {
                let span = end_angle - start_angle;
                checked([center.x(), center.y(), span])?;
                // Rotate Vello's +x seam to the requested start direction.
                self.scene.set_paint_transform(
                    kurbo::Affine::translate((center.x(), center.y()))
                        * kurbo::Affine::rotate(*start_angle),
                );
                self.gradient(
                    peniko::Gradient::new_sweep((0.0, 0.0), 0.0, span as f32),
                    stops,
                )?;
            }
        }
        Ok(true)
    }

    fn gradient(
        &mut self,
        mut gradient: peniko::Gradient,
        stops: &[ColorStop],
    ) -> Result<(), Error> {
        for stop in stops {
            gradient.stops.push(peniko::ColorStop::from((
                stop.position as f32,
                peniko::color::AlphaColor::<peniko::color::Srgb>::new(valid_color(stop.color)?),
            )));
        }
        self.scene.set_paint(gradient);
        Ok(())
    }

    fn texture(&mut self, source: Source<'_>) -> Result<(), Error> {
        let quality = match source {
            Source::Solid(_) => peniko::ImageQuality::Low,
            Source::Image(_) => peniko::ImageQuality::Medium,
        };
        let source = self
            .atlas
            .image(self.device, self.queue, self.frame, source)?;
        self.scene.set_paint(Image {
            image: source,
            sampler: peniko::ImageSampler::default().with_quality(quality),
        });
        Ok(())
    }
}
