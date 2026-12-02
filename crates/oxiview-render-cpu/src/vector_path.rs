//! Rasterizes owned vector contours through the CPU backend.

use crate::{Error, paint};
use oxiview_base::Point;
use oxiview_scene::{BezierPath, Brush, FillRule, PathCommand, StrokeCap, StrokeJoin, StrokeStyle};
use vello_cpu::{RenderContext, kurbo, peniko};

pub(super) fn fill(
    context: &mut RenderContext,
    path: &BezierPath,
    rule: FillRule,
    brush: &Brush,
) -> Result<(), Error> {
    let Some(geometry) = geometry(path, *context.transform())? else {
        return Ok(());
    };
    paint(context, brush);
    context.set_fill_rule(match rule {
        FillRule::NonZero => peniko::Fill::NonZero,
        FillRule::EvenOdd => peniko::Fill::EvenOdd,
    });
    context.fill_path(&geometry);
    context.set_fill_rule(peniko::Fill::NonZero);
    Ok(())
}

pub(super) fn stroke(
    context: &mut RenderContext,
    path: &BezierPath,
    style: StrokeStyle,
    brush: &Brush,
) -> Result<(), Error> {
    if style.width == 0.0 {
        return Ok(());
    }
    let Some(geometry) = geometry(path, *context.transform())? else {
        return Ok(());
    };
    if !(style.width as f32).is_finite() {
        return Err(Error::SceneEncoding("out-of-range CPU stroke width".into()));
    }
    let cap = match style.cap {
        StrokeCap::Butt => kurbo::Cap::Butt,
        StrokeCap::Round => kurbo::Cap::Round,
        StrokeCap::Square => kurbo::Cap::Square,
    };
    let join = match style.join {
        StrokeJoin::Miter => kurbo::Join::Miter,
        StrokeJoin::Round => kurbo::Join::Round,
        StrokeJoin::Bevel => kurbo::Join::Bevel,
    };
    paint(context, brush);
    context.set_stroke(
        kurbo::Stroke::new(style.width)
            .with_caps(cap)
            .with_join(join)
            .with_miter_limit(style.miter_limit),
    );
    context.stroke_path(&geometry);
    context.set_stroke(kurbo::Stroke::default());
    Ok(())
}

fn geometry(path: &BezierPath, transform: kurbo::Affine) -> Result<Option<kurbo::BezPath>, Error> {
    if transform.determinant() == 0.0 {
        return Ok(None);
    }
    let point = |local: Point| {
        let local = kurbo::Point::new(local.x(), local.y());
        let device = transform * local;
        if !(device.x as f32).is_finite() || !(device.y as f32).is_finite() {
            return Err(Error::SceneEncoding(
                "non-finite or out-of-range CPU path geometry".into(),
            ));
        }
        Ok(local)
    };
    let mut geometry = kurbo::BezPath::new();
    for &command in path.commands() {
        match command {
            PathCommand::MoveTo(start) => geometry.move_to(point(start)?),
            PathCommand::LineTo(end) => geometry.line_to(point(end)?),
            PathCommand::QuadTo(control, end) => geometry.quad_to(point(control)?, point(end)?),
            PathCommand::CubicTo(first, second, end) => {
                geometry.curve_to(point(first)?, point(second)?, point(end)?);
            }
            PathCommand::Close => geometry.close_path(),
        }
    }
    Ok(Some(geometry))
}
