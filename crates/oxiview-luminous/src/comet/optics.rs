//! Evaluate the light along parallel rounded contours. The glow follows the
//! border through turns and never needs an offscreen blur or a moving disk.

mod track;
use super::{
    CometFrame, CometMode, CometPreset, CometTrailOptions, Error, LuminousPalette,
    validate_rounded_rect,
};
use crate::LuminousAppearance;
use crate::oklch::with_alpha;
use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_scene::{Brush, ColorStop, Primitive, StrokeStyle};
use std::f64::consts::TAU;
use track::Track;

#[derive(Clone, Copy)]
struct Profile {
    line: f64,
    core: f64,
    depth: f64,
    bloom: f32,
    power: f32,
}

impl CometPreset {
    fn profile(self) -> Profile {
        match self {
            Self::Subtle => Profile {
                line: 1.2,
                core: 4.,
                depth: 6.,
                bloom: 0.052,
                power: 0.78,
            },
            Self::Standard => Profile {
                line: 1.45,
                core: 6.,
                depth: 9.,
                bloom: 0.105,
                power: 0.94,
            },
            Self::Showcase => Profile {
                line: 1.8,
                core: 8.,
                depth: 12.,
                bloom: 0.19,
                power: 1.,
            },
        }
    }
}

struct Light {
    tail: Color,
    body: Color,
    core: Color,
    strength: f32,
    reach: f64,
    wake: f64,
    peak: f64,
}

// Positions are signed distances from the peak, in logical points. A short
// leading shoulder softens the leading edge without obscuring the cyan wake.
type Stop = (f64, Color);
impl Light {
    fn line(&self) -> [Stop; 11] {
        let color = |ink, alpha| with_alpha(ink, alpha * self.strength);
        let shoulder = self.peak.min(self.wake * 0.21);
        [
            (-self.reach, color(self.tail, 0.)),
            (-self.reach * 0.78, color(self.tail, 0.045)),
            (-self.reach * 0.54, color(self.tail, 0.16)),
            (-self.wake, color(self.tail, 0.31)),
            (-self.wake * 0.56, color(self.body, 0.50)),
            (-self.wake * 0.24, color(self.body, 0.74)),
            (-shoulder, color(self.body, 0.91)),
            (-shoulder * 0.35, color(self.core, 0.97)),
            (0., color(self.core, 1.)),
            (shoulder * 0.45, color(self.body, 0.65)),
            (shoulder * 1.15, color(self.body, 0.)),
        ]
    }

    fn glow(&self, gain: f32) -> [Stop; 8] {
        let color = |ink, alpha| with_alpha(ink, alpha * gain * self.strength);
        [
            (-self.wake, color(self.tail, 0.)),
            (-self.wake * 0.66, color(self.tail, 0.10)),
            (-self.wake * 0.38, color(self.tail, 0.33)),
            (-self.wake * 0.16, color(self.body, 0.69)),
            (-self.wake * 0.05, color(self.body, 0.96)),
            (0., color(self.body, 1.)),
            (self.peak * 1.2, color(self.body, 0.34)),
            (self.peak * 3., color(self.body, 0.)),
        ]
    }
}

pub(super) fn draw(
    rect: Rect,
    frame: CometFrame,
    options: &CometTrailOptions,
    palette: &LuminousPalette,
) -> Result<Vec<Primitive>, Error> {
    let [phase, intensity, tail, body, core] = [
        frame.phase,
        frame.intensity,
        options.tail_fraction,
        options.body_fraction,
        options.core_fraction,
    ];
    if ![phase, intensity, tail, body, core]
        .into_iter()
        .all(f64::is_finite)
    {
        return Err(Error::InvalidGeometry);
    }
    let (_, _, _, _, radius) = validate_rounded_rect(rect, options.radius)?;
    let profile = options.preset.profile();
    let outline = Track::new(rect, radius, 1.)?;
    let rail = Track::new(rect, radius, profile.line)?;
    let length = rail.perimeter();
    let reach = length * tail.clamp(0.02, 0.5);
    // A white tip disappears against porcelain, leaving a gap at the peak.
    let tip = match palette.appearance {
        LuminousAppearance::ObsidianDark => palette.incandescent,
        LuminousAppearance::PorcelainLight => palette.indigo_tail,
    };
    let light = Light {
        tail: options.tail_color.unwrap_or(palette.indigo_tail),
        body: options.body_color.unwrap_or(palette.cyan),
        core: options.core_color.unwrap_or(tip),
        strength: intensity.clamp(0., 1.) as f32 * profile.power,
        reach,
        wake: (length * body.clamp(0.01, 0.5)).min(reach * 0.49),
        peak: (length * core.clamp(0.001, 0.1))
            .clamp(2., profile.core)
            .min(length * 0.04),
    };
    let mut out = Vec::with_capacity(16);
    out.push(Primitive::StrokePath(
        outline.path,
        StrokeStyle::new(outline.width),
        Brush::Solid(options.hairline_color.unwrap_or(palette.border_hairline)),
    ));
    if light.strength <= 0. {
        return Ok(out);
    }
    if options.mode == CometMode::LegacyPolarCompare {
        out.push(polar_sweep(&rail, phase, &light));
        return Ok(out);
    }
    let head = rail.position(phase);
    let other = (options.mode == CometMode::DualFiber).then(|| rail.position(phase + 0.5));
    let heads = [Some(head), other];
    // Nested strokes approximate a soft cross-section. Inset by half their
    // width so the entire light stays in the row even without a clip node.
    let depth = profile
        .depth
        .min(radius.max(2.))
        .min(rect.size().height().min(rect.size().width()) * 0.36);
    for (spread, gain) in [
        (1., 0.045),
        (0.8, 0.10),
        (0.62, 0.17),
        (0.46, 0.26),
        (0.32, 0.43),
    ] {
        let width = depth * spread;
        if width > profile.line {
            let lane = Track::new(rect, radius, width)?;
            let stops = light.glow(profile.bloom * gain);
            for position in heads.into_iter().flatten() {
                lane.emit(&mut out, position, &stops);
            }
        }
    }
    for position in heads.into_iter().flatten() {
        rail.emit(&mut out, position, &light.line());
    }
    Ok(out)
}

// Conic deliberately uses angular speed. Its leading light and tail belong
// to the same sweep, so an independent arc-length hotspot cannot drift away.
fn polar_sweep(rail: &Track, phase: f64, light: &Light) -> Primitive {
    let [l, t, r, b] = rail.rect.edges();
    let angle = phase.rem_euclid(1.) * TAU;
    let stops = [
        (0., light.tail, 0.),
        (0.78, light.tail, 0.38),
        (0.97, light.body, 0.9),
        (1., light.core, 1.),
    ]
    .map(|(position, ink, gain)| ColorStop {
        position,
        color: with_alpha(ink, gain * light.strength),
    });
    Primitive::Stroke(
        rail.rect,
        CornerRadii::uniform(rail.radius),
        rail.width,
        Brush::SweepGradient {
            center: Point::new((l + r) * 0.5, (t + b) * 0.5),
            start_angle: angle,
            end_angle: angle + TAU,
            stops: stops.into(),
        },
    )
}
