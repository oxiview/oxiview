//! Rasterizes owned vector contours through the CPU backend.

use crate::{Error, paint};
use oxiview_base::Point;
use oxiview_scene::{
    BezierPath, Brush, FillRule, PathCommand, StrokeCap, StrokeDash, StrokeJoin, StrokeStyle,
};
use vello_cpu::{RenderContext, kurbo, peniko};

pub(super) fn fill(
    context: &mut RenderContext,
    path: &BezierPath,
    rule: FillRule,
    brush: &Brush,
) -> Result<(), Error> {
    let transform = *context.transform();
    if path.commands().is_empty() || transform.determinant() == 0.0 {
        return Ok(());
    }
    let geometry = geometry(path.commands(), transform)?;
    paint(context, brush)?;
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
    let transform = *context.transform();
    if style.width == 0.0 || transform.determinant() == 0.0 {
        return Ok(());
    }
    let commands = style
        .trimmed_commands(path)
        .map_err(|error| Error::SceneEncoding(error.to_string()))?;
    if commands.is_empty() {
        return Ok(());
    }
    if !(style.width as f32).is_finite() {
        return Err(Error::SceneEncoding("out-of-range CPU stroke width".into()));
    }
    let geometry = geometry(&commands, transform)?;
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
    let mut stroke = kurbo::Stroke::new(style.width)
        .with_caps(cap)
        .with_join(join)
        .with_miter_limit(style.miter_limit);
    if let Some(dash) = style.dash {
        check_dash_precision(&geometry, dash)?;
        stroke = stroke.with_dashes(dash.offset, dash.intervals());
    }
    paint(context, brush)?;
    context.set_stroke(stroke);
    context.stroke_path(&geometry);
    context.set_stroke(kurbo::Stroke::default());
    Ok(())
}

fn check_dash_precision(path: &kurbo::BezPath, dash: StrokeDash) -> Result<(), Error> {
    use kurbo::ParamCurveArclen;
    let longest = dash.intervals().iter().copied().fold(0.0, f64::max);
    let stalls = |length: f64| {
        let remaining = length - longest;
        // A half-ULP subtraction may advance once before ties-to-even stalls it.
        !length.is_finite() || (remaining > 0.0 && remaining - longest == remaining)
    };
    let bounds = path.control_box();
    // A cubic's control polygon has at most three edges across this box.
    // Only marginal paths need the same per-segment arclen estimate used by kurbo's dasher.
    if stalls(3.0 * bounds.width().hypot(bounds.height()))
        && path.segments().any(|segment| stalls(segment.arclen(1e-6)))
    {
        return Err(Error::SceneEncoding(
            "dash interval is too small to advance along path segment".into(),
        ));
    }
    Ok(())
}

fn geometry(commands: &[PathCommand], transform: kurbo::Affine) -> Result<kurbo::BezPath, Error> {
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
    for &command in commands {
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
    Ok(geometry)
}
