//! Shared rounded-border geometry, optical profiles and frame timing.

mod clock;
mod optics;

pub use clock::{CometClock, CometFrame};

use crate::error::Error;
use crate::palette::LuminousPalette;
use oxiview_base::{BezierPath, Color, CornerRadii, PathCommand, Point, Rect};
use oxiview_core::{AnimationStatus, UiError, View, node};
use oxiview_scene::Primitive;
use oxiview_style::{Edges, LayoutStyle, Length, Overflow, Position, Style};
use std::f64::consts::FRAC_PI_2;

/// Cubic Bézier control-point factor for a quarter-circle arc (`4/3 * tan(pi/8)`).
const QUARTER_CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// Initial position of a quiet border before its clock starts.
pub const REDUCED_MOTION_PHASE: f64 = 0.08;

/// Builds a clockwise rounded-rectangle [`BezierPath`] starting at `(x0 + r, y0)`.
///
/// The corner radius is clamped to half the shorter edge.
///
/// # Errors
/// Returns [`Error::InvalidGeometry`] if `rect` or `radius` is non-finite or has non-positive size.
pub fn rounded_rect_path(rect: Rect, radius: f64) -> Result<BezierPath, Error> {
    let (x0, y0, x1, y1, r) = validate_rounded_rect(rect, radius)?;
    let k = r * QUARTER_CIRCLE_KAPPA;
    let mut cmds = Vec::with_capacity(11);
    cmds.push(PathCommand::MoveTo(Point::new(x0 + r, y0)));
    cmds.push(PathCommand::LineTo(Point::new(x1 - r, y0)));
    if r > 0.0 {
        cmds.push(PathCommand::CubicTo(
            Point::new(x1 - r + k, y0),
            Point::new(x1, y0 + r - k),
            Point::new(x1, y0 + r),
        ));
    }
    cmds.push(PathCommand::LineTo(Point::new(x1, y1 - r)));
    if r > 0.0 {
        cmds.push(PathCommand::CubicTo(
            Point::new(x1, y1 - r + k),
            Point::new(x1 - r + k, y1),
            Point::new(x1 - r, y1),
        ));
    }
    cmds.push(PathCommand::LineTo(Point::new(x0 + r, y1)));
    if r > 0.0 {
        cmds.push(PathCommand::CubicTo(
            Point::new(x0 + r - k, y1),
            Point::new(x0, y1 - r + k),
            Point::new(x0, y1 - r),
        ));
    }
    cmds.push(PathCommand::LineTo(Point::new(x0, y0 + r)));
    if r > 0.0 {
        cmds.push(PathCommand::CubicTo(
            Point::new(x0, y0 + r - k),
            Point::new(x0 + r - k, y0),
            Point::new(x0 + r, y0),
        ));
    }
    cmds.push(PathCommand::Close);
    BezierPath::new(cmds).map_err(Error::from)
}

/// Evaluates the exact analytical constant-arc-length point along a clockwise
/// rounded-rectangle perimeter starting at `(x0 + r, y0)`.
///
/// `phase` wraps modulo `1.0`. Non-finite inputs return the rectangle's top-left origin.
#[must_use]
pub fn point_on_rounded_rect(rect: Rect, radius: f64, phase: f64) -> Point {
    let Ok((x0, y0, x1, y1, r)) = validate_rounded_rect(rect, radius) else {
        return Point::new(0.0, 0.0);
    };
    let wrapped = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    let sx = ((x1 - x0) - 2.0 * r).max(0.0);
    let sy = ((y1 - y0) - 2.0 * r).max(0.0);
    let arc = FRAC_PI_2 * r;
    let perimeter = 2.0 * sx + 2.0 * sy + 4.0 * arc;
    if perimeter <= 0.0 {
        return Point::new(x0, y0);
    }
    let mut d = wrapped * perimeter;
    if d <= sx {
        return Point::new(x0 + r + d, y0);
    }
    d -= sx;
    if d <= arc && r > 0.0 {
        let theta = d / r;
        return Point::new(x1 - r + r * theta.sin(), y0 + r - r * theta.cos());
    }
    d -= arc;
    if d <= sy {
        return Point::new(x1, y0 + r + d);
    }
    d -= sy;
    if d <= arc && r > 0.0 {
        let theta = d / r;
        return Point::new(x1 - r + r * theta.cos(), y1 - r + r * theta.sin());
    }
    d -= arc;
    if d <= sx {
        return Point::new(x1 - r - d, y1);
    }
    d -= sx;
    if d <= arc && r > 0.0 {
        let theta = d / r;
        return Point::new(x0 + r - r * theta.sin(), y1 - r + r * theta.cos());
    }
    d -= arc;
    if d <= sy {
        return Point::new(x0, y1 - r - d);
    }
    d -= sy;
    if r > 0.0 {
        let theta = (d / r).clamp(0.0, FRAC_PI_2);
        return Point::new(x0 + r - r * theta.cos(), y0 + r - r * theta.sin());
    }
    Point::new(x0 + r, y0)
}

/// Operating mode for [`CometBorderTrail`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CometMode {
    /// Continuous single focal orbit.
    #[default]
    SingleComet,
    /// Two antipodal comets separated by `0.5` arc fraction.
    DualFiber,
    /// Single damped orbit (`680..=760 ms`) that settles to `0.0 FPS`.
    OneShot,
    /// Educational center-origin polar sweep comparison mode (for `BorderTrailLab` only).
    LegacyPolarCompare,
}

/// Brightness and footprint of a traveling edge reflection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CometPreset {
    /// A small glint for command rows and ordinary controls.
    #[default]
    Subtle,
    /// A more pronounced cyan wake for interactive cards.
    Standard,
    /// A wider, brighter accent for demonstrations.
    Showcase,
}

/// Configuration options for [`CometBorderTrail`] and [`comet_primitives`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct CometTrailOptions {
    /// Visual profile, independent of playback mode.
    pub preset: CometPreset,
    /// Operating mode.
    pub mode: CometMode,
    /// Fraction of total perimeter covered by the tapered indigo tail (`default 0.175`).
    pub tail_fraction: f64,
    /// Fraction of total perimeter covered by the chromatic cyan body (`default 0.074`).
    pub body_fraction: f64,
    /// Fraction used for the focal highlight, bounded in points by the preset.
    pub core_fraction: f64,
    /// Orbit period in milliseconds (`default 4600`).
    pub period_ms: u64,
    /// Corner radius in logical points (`default 14.0`).
    pub radius: f64,
    /// Optional override for the quiet base hairline color.
    pub hairline_color: Option<Color>,
    /// Optional override for the indigo tail color.
    pub tail_color: Option<Color>,
    /// Optional override for the cyan body color.
    pub body_color: Option<Color>,
    /// Optional override for the incandescent core color.
    pub core_color: Option<Color>,
}

impl Default for CometTrailOptions {
    fn default() -> Self {
        Self {
            preset: CometPreset::default(),
            mode: CometMode::SingleComet,
            tail_fraction: 0.175,
            body_fraction: 0.074,
            core_fraction: 0.006,
            period_ms: 4600,
            radius: 14.0,
            hairline_color: None,
            tail_color: None,
            body_color: None,
            core_color: None,
        }
    }
}

impl CometTrailOptions {
    /// Changes the optical profile without retiming the orbit.
    pub const fn preset(mut self, preset: CometPreset) -> Self {
        self.preset = preset;
        self
    }

    /// Selects the operating mode. OneShot starts with a 760 ms duration.
    /// Set [`Self::period_ms`] afterwards to use a different duration.
    pub const fn mode(mut self, mode: CometMode) -> Self {
        if matches!(mode, CometMode::OneShot) {
            self.period_ms = 760;
        }
        self.mode = mode;
        self
    }

    /// Sets the indigo tail arc fraction (clamped to `0.02..=0.5`).
    pub const fn tail_fraction(mut self, fraction: f64) -> Self {
        self.tail_fraction = fraction;
        self
    }

    /// Sets the orbit duration in milliseconds.
    pub const fn period_ms(mut self, period_ms: u64) -> Self {
        self.period_ms = period_ms;
        self
    }

    /// Sets the rounded-rectangle corner radius in logical points.
    pub const fn radius(mut self, radius: f64) -> Self {
        self.radius = radius;
        self
    }

    /// Overrides the tail, body, and core colors.
    pub const fn with_colors(mut self, tail: Color, body: Color, core: Color) -> Self {
        self.tail_color = Some(tail);
        self.body_color = Some(body);
        self.core_color = Some(core);
        self
    }
}

/// Draws a full-strength sample at an explicit phase. For animated controls use
/// [`CometBorderTrail::primitives`] with a [`CometClock`] to include pulse fading.
///
/// # Errors
/// Returns [`Error::InvalidGeometry`] for non-finite input or invalid bounds.
pub fn comet_primitives(
    rect: Rect,
    phase: f64,
    options: &CometTrailOptions,
    palette: &LuminousPalette,
) -> Result<Vec<Primitive>, Error> {
    CometBorderTrail::primitives(
        rect,
        CometFrame {
            phase,
            intensity: 1.,
            active: false,
        },
        options,
        palette,
    )
}

/// A retained border with a tapered reflection that follows its rounded corners.
#[must_use]
pub struct CometBorderTrail {
    palette: LuminousPalette,
    options: CometTrailOptions,
    padding: f64,
    active: bool,
    child: View,
}

impl CometBorderTrail {
    /// Wraps `child` in an `obsidian_core` surface bordered by a constant-arc-length comet.
    pub fn new(palette: LuminousPalette, child: View) -> Self {
        Self {
            palette,
            options: CometTrailOptions::default(),
            padding: 18.0,
            active: true,
            child,
        }
    }

    /// Sets the comet trail options.
    pub const fn options(mut self, options: CometTrailOptions) -> Self {
        self.options = options;
        self
    }

    /// Sets uniform inner padding in logical points.
    pub const fn padding(mut self, padding: f64) -> Self {
        self.padding = padding;
        self
    }

    /// Controls whether the comet orbits continuously or rests statically.
    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Draws the same border into an existing content layer, including both heads
    /// in dual mode. All lighting stays inside the supplied rectangle.
    ///
    /// # Errors
    /// Returns [`Error::InvalidGeometry`] for non-finite input or invalid bounds.
    pub fn primitives(
        rect: Rect,
        frame: CometFrame,
        options: &CometTrailOptions,
        palette: &LuminousPalette,
    ) -> Result<Vec<Primitive>, Error> {
        optics::draw(rect, frame, options, palette)
    }

    /// Builds a retained surface with one frame driver for all optical passes.
    pub fn view(self) -> View {
        let palette = self.palette;
        let options = self.options;
        let active = self.active;
        let mut clock = CometClock::default();
        let overlay = node()
            .style(Style {
                hit_test: false,
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges::all(Length::Points(0.0)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_layout_change(|tree, id, _| tree.wake_animation_driver(id))
            .on_animation_frame(move |tree, id, at| {
                let size = tree.bounds(id)?.size();
                if size.width() <= 0. || size.height() <= 0. {
                    return Ok(AnimationStatus::Settled);
                }
                let rect = Rect::from_origin_size(Point::default(), size);
                let frame = clock.sample(at, &options, active && !tree.reduced_motion());
                let paint = Self::primitives(rect, frame, &options, &palette)
                    .map_err(|err| UiError::View(err.to_string()))?;
                tree.set_content(id, paint)?;
                Ok(if frame.active {
                    AnimationStatus::Active
                } else {
                    AnimationStatus::Settled
                })
            });
        node()
            .style(Style {
                background: palette.obsidian_core,
                border_radii: CornerRadii::uniform(options.radius),
                overflow: Overflow::Clip,
                layout: LayoutStyle {
                    position: Position::Relative,
                    padding: Edges::all(Length::Points(self.padding)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(self.child)
            .child(overlay)
    }
}

fn validate_rounded_rect(rect: Rect, radius: f64) -> Result<(f64, f64, f64, f64, f64), Error> {
    let [x0, y0, x1, y1] = rect.edges();
    if !x0.is_finite()
        || !y0.is_finite()
        || !x1.is_finite()
        || !y1.is_finite()
        || !radius.is_finite()
        || radius < 0.0
    {
        return Err(Error::InvalidGeometry);
    }
    let w = x1 - x0;
    let h = y1 - y0;
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return Err(Error::InvalidGeometry);
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    Ok((x0, y0, x1, y1, r))
}
