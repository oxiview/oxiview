//! Preserve straight color while Vello rasterizes gradient alpha and shape coverage.
use super::{
    Batch, Brush, Composite, EffectFrame, EncodedOperation, Error, Item, Primitive, Region,
    TargetInit,
};

pub(in crate::vector) fn fade_color(primitive: &Primitive) -> Option<[f32; 3]> {
    let (Primitive::Fill(_, _, brush)
    | Primitive::FillPath(_, _, brush)
    | Primitive::Stroke(_, _, _, brush)
    | Primitive::StrokePath(_, _, brush)) = primitive
    else {
        return None;
    };
    let stops = match brush {
        Brush::LinearGradient(_, _, stops)
        | Brush::RadialGradient { stops, .. }
        | Brush::SweepGradient { stops, .. } => stops,
        Brush::Solid(_) => return None,
    };
    let (first, rest) = stops.split_first()?;
    let [r, g, b, alpha] = super::super::linear(first.color);
    // In these channels the premultiplied value is always zero or exactly alpha.
    if [r, g, b].iter().all(|&c| c == 0. || c == 1.) {
        return None;
    }
    let mut varies = false;
    for stop in rest {
        let [x, y, z, a] = super::super::linear(stop.color);
        if [x, y, z] != [r, g, b] {
            return None;
        }
        varies |= a != alpha;
    }
    varies.then_some([r, g, b])
}

impl EffectFrame<'_> {
    pub(super) fn fade(
        &mut self,
        canvas: &wgpu::Texture,
        batch: &mut Batch<'_>,
        op: EncodedOperation<'_>,
        color: [f32; 3],
        inherited: usize,
    ) -> Result<(), Error> {
        let Some(region) = self
            .backend
            .item_bounds(self.size, Item::Operation(op))?
            .and_then(|rect| Region::from_rect(rect).intersection(self.area))
        else {
            return Ok(());
        };
        self.finish_batch(canvas, batch)?;
        let size = region.size;
        let mask = self.backend.scratch.canvas(self.device, size);
        self.backend
            .scene
            .reset_and_resize(size.width as u16, size.height as u16);
        let mut paint = self.paint();
        paint.shift = region.shift();
        let mut clips = &[][..];
        paint.operation(op, &mut clips, inherited)?;
        paint.set_clips(clips, &[])?;
        self.flush(&mask, TargetInit::Clear(Default::default()))?;
        // Vello 0.4 quantizes premultiplied linear channels to RGBA8 in its
        // ramp. Only consume alpha and apply the original RGB in float here.
        let local = region.relative_to(self.area);
        self.passes()
            .composite(canvas, &mask, local, None, Composite::Fade(color));
        self.backend.scratch.release(mask);
        Ok(())
    }
}
