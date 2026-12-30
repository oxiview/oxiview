//! A group samples earlier draws once. Only opt-in, axis-aligned panels
//! may fold their immediately following tint and border into reconstruction.
use super::{
    EffectFrame, Error, Item, Region, TargetInit, covers_region, kurbo, peniko, visible_region,
};
use crate::blur::{Composite, Pane};
use oxiview_base::{Affine, CornerRadii, Rect};
use oxiview_scene::{
    BackdropGroup, BlurQuality, Brush, Clip, EncodedOperation, Primitive, ResolvedClip,
};
use std::iter::Peekable;

impl EffectFrame<'_> {
    pub(super) fn group<'a>(
        &mut self,
        canvas: &wgpu::Texture,
        group: &BackdropGroup,
        transform: Affine,
        clips: &[ResolvedClip],
        items: &mut Peekable<impl Iterator<Item = (usize, Item<'a>)>>,
    ) -> Result<(), Error> {
        let bounds = group.bounds();
        if bounds.size().width() <= 0. || bounds.size().height() <= 0. {
            return Ok(());
        }
        let panel = ResolvedClip {
            shape: Clip::Rect(bounds),
            transform,
        };
        let Some(region) = visible_region(self.size, clips.iter().chain([&panel]))?
            .and_then(|v| v.intersection(self.area))
        else {
            return Ok(());
        };
        let sigma = group.sigmas(transform);
        let min = sigma[0].min(sigma[1]);
        let max = sigma[0].max(sigma[1]);
        let accelerated = group.quality != BlurQuality::Exact && min >= 6. && max <= min * 2.;
        let quality = if group.quality == BlurQuality::DualKawase && (max - min) > 1e-4 {
            BlurQuality::Adaptive
        } else {
            group.quality
        };
        let grid_origin = [self.area.x, self.area.y];
        if accelerated
            && let Some((area, pane)) =
                simple_pane(group, transform, clips, region, self.area, items)?
        {
            self.passes().accelerated(
                canvas,
                area,
                (quality, sigma, grid_origin),
                Some(pane),
                None,
            );
            return Ok(());
        }
        let mask = self.group_mask(group, transform, clips, region)?;
        let area = region.relative_to(self.area);
        let mut passes = self.passes();
        if accelerated {
            passes.accelerated(
                canvas,
                area,
                (quality, sigma, grid_origin),
                None,
                Some(&mask),
            );
        } else {
            let filtered = passes.gaussian(canvas, area, &group.kernels(transform));
            passes.composite(canvas, &filtered, area, Some(&mask), Composite::Backdrop);
            self.backend.scratch.release(filtered);
        }
        self.backend.scratch.release(mask);
        Ok(())
    }

    fn group_mask(
        &mut self,
        group: &BackdropGroup,
        transform: Affine,
        clips: &[ResolvedClip],
        region: Region,
    ) -> Result<wgpu::Texture, Error> {
        let mask = self.backend.scratch.canvas(self.device, region.size);
        self.backend
            .scene
            .reset_and_resize(region.size.width as u16, region.size.height as u16);
        let mut paint = self.paint();
        paint.shift = region.shift();
        paint.set_clips(&[], clips)?;
        paint
            .scene
            .set_transform(paint.shift * super::affine(transform.coefficients())?);
        paint
            .scene
            .set_paint(peniko::color::AlphaColor::<peniko::color::Srgb>::new(
                [1.; 4],
            ));
        let mut path = kurbo::BezPath::new();
        for (rect, radii) in group.contours() {
            path.extend(super::super::rounded(rect, radii)?);
        }
        paint.scene.fill_path(&path);
        paint.set_clips(clips, &[])?;
        self.flush(&mask, TargetInit::Clear(Default::default()))?;
        Ok(mask)
    }
}

fn simple_pane<'a>(
    group: &BackdropGroup,
    transform: Affine,
    clips: &[ResolvedClip],
    region: Region,
    canvas: Region,
    items: &mut Peekable<impl Iterator<Item = (usize, Item<'a>)>>,
) -> Result<Option<(Region, Pane)>, Error> {
    let [(rect, radii)] = group.panes.as_ref() else {
        return Ok(None);
    };
    let [s, b, c, d, x, y] = transform.coefficients();
    let r = radii.values()[0];
    let [l, t, u, v] = rect.edges();
    if s <= 0.
        || s != d
        || b != 0.
        || c != 0.
        || *radii != CornerRadii::uniform(r)
        || (u - l).min(v - t) < 2. * r
        || (u - l).min(v - t) * s < 1.
        || clips.iter().any(|clip| !covers_region(clip, region))
    {
        return Ok(None);
    }
    let half = [(u - l) * s * 0.5, (v - t) * s * 0.5];
    let center = [l * s + x + half[0], t * s + y + half[1]];
    let mut pane = Pane {
        radius: (r * s) as f32,
        center: [
            (center[0] - f64::from(canvas.x)) as f32,
            (center[1] - f64::from(canvas.y)) as f32,
        ],
        half: half.map(|a| a as f32),
        ..Pane::default()
    };
    if pane
        .half
        .iter()
        .chain(&pane.center)
        .any(|a| !a.is_finite() || a.abs() > 65536.)
    {
        return Ok(None);
    }
    if let Some((
        _,
        Item::Operation(EncodedOperation::Draw {
            primitive: Primitive::Fill(a, h, Brush::Solid(color)),
            transform: m,
            clips: k,
        }),
    )) = items.peek()
        && a == rect
        && h == radii
        && *m == &transform
        && *k == clips
    {
        pane.fill = super::super::valid_color(*color)?;
        items.next();
    }
    let mut outer = region;
    if let Some((
        _,
        Item::Operation(EncodedOperation::Draw {
            primitive: Primitive::Stroke(a, h, w, Brush::Solid(color)),
            transform: m,
            clips: k,
        }),
    )) = items.peek()
        && a == rect
        && h == radii
        && *m == &transform
        && *k == clips
        && *w > 0.
        && *w <= 2. * r
    {
        let pad = w * 0.5;
        let stroke = ResolvedClip {
            shape: Clip::Rect(Rect::new(l - pad, t - pad, u + pad, v + pad)),
            transform,
        };
        if let Some(expanded) = visible_region(
            crate::PixelSize {
                width: canvas.x + canvas.size.width,
                height: canvas.y + canvas.size.height,
            },
            std::iter::once(&stroke),
        )?
        .and_then(|v| v.intersection(canvas))
            && clips.iter().all(|clip| covers_region(clip, expanded))
        {
            outer = expanded;
            pane.edge = super::super::valid_color(*color)?;
            pane.half_width = (pad * s) as f32;
            items.next();
        }
    }
    Ok(Some((outer.relative_to(canvas), pane)))
}

// Only full, integral, untranslated-in-local-space masks are interchangeable.
// Never reuse a cropped fringe or an independent clip with partial coverage.
pub(super) fn mask_key(
    region: Region,
    panel: &ResolvedClip,
    brush: &Brush,
    clips: &[ResolvedClip],
) -> Option<(crate::PixelSize, CornerRadii, f64)> {
    let Clip::RoundedRect(rect, radii) = panel.shape else {
        return None;
    };
    let [s, b, c, d, x, y] = panel.transform.coefficients();
    if s <= 0.
        || s != d
        || b != 0.
        || c != 0.
        || !matches!(brush,Brush::Solid(col) if col.to_srgb()==[1.;4])
        || !clips.iter().all(|clip| covers_region(clip, region))
    {
        return None;
    }
    let [l, t, u, v] = rect.edges();
    let expected = region.rect();
    if [l * s + x, t * s + y, u * s + x, v * s + y]
        != [expected.x0, expected.y0, expected.x1, expected.y1]
    {
        return None;
    }
    Some((region.size, radii, s))
}
