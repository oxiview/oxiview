//! Constant-arc-length rounded-rectangle geometry and 4-pass [`CometBorderTrail`].

use crate::error::Error;
use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{Affine, BezierPath, Color, CornerRadii, PathCommand, Point, Rect};
use oxiview_core::{AnimationStatus, NodeId, UiError, UiTree, View, node};
use oxiview_scene::{Brush, ColorStop, Primitive, StrokeStyle};
use oxiview_style::{
    BackgroundGradient, Edges, GradientStop, LayoutStyle, Length, Overflow, Position, Style,
};
use std::{
    cell::Cell,
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
    time::Duration,
};

/// Cubic Bézier control-point factor for a quarter-circle arc (`4/3 * tan(pi/8)`).
const QUARTER_CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// Frozen corner-catchlight phase used when system Reduce Motion is active.
pub const REDUCED_MOTION_PHASE: f64 = 0.08;

/// Diameter of the coupled localized edge halation orb in logical points.
pub(crate) const HALATION_DIAMETER: f64 = 54.0;

/// Gaussian blur sigma of the coupled localized edge halation orb in logical points.
const HALATION_BLUR_SIGMA: f64 = 8.0;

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
    /// Continuous single focal orbit (`3600..=4200 ms`).
    #[default]
    SingleComet,
    /// Two antipodal comets separated by `0.5` arc fraction.
    DualFiber,
    /// Single damped orbit (`680..=760 ms`) that settles to `0.0 FPS`.
    OneShot,
    /// Educational center-origin polar sweep comparison mode (for `BorderTrailLab` only).
    LegacyPolarCompare,
}

/// Configuration options for [`CometBorderTrail`] and [`comet_primitives`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct CometTrailOptions {
    /// Operating mode.
    pub mode: CometMode,
    /// Fraction of total perimeter covered by the exponential indigo tail (`default 0.175`).
    pub tail_fraction: f64,
    /// Fraction of total perimeter covered by the chromatic cyan body (`default 0.074`).
    pub body_fraction: f64,
    /// Fraction of total perimeter covered by the white-hot core (`default 0.018`).
    pub core_fraction: f64,
    /// Orbit period in milliseconds (`default 3800`).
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
            mode: CometMode::SingleComet,
            tail_fraction: 0.175,
            body_fraction: 0.074,
            core_fraction: 0.018,
            period_ms: 3800,
            radius: 14.0,
            hairline_color: None,
            tail_color: None,
            body_color: None,
            core_color: None,
        }
    }
}

impl CometTrailOptions {
    /// Selects the comet operating mode.
    pub const fn mode(mut self, mode: CometMode) -> Self {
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

/// Generates the 4-pass constant-arc-length comet stroke primitives for `rect` at `phase`.
///
/// # Errors
/// Returns [`Error::InvalidGeometry`] for invalid bounds, radius, phase or non-finite arc fractions.
pub fn comet_primitives(
    rect: Rect,
    phase: f64,
    options: &CometTrailOptions,
    palette: &LuminousPalette,
) -> Result<Vec<Primitive>, Error> {
    validate_rounded_rect(rect, options.radius)?;
    if ![
        phase,
        options.tail_fraction,
        options.body_fraction,
        options.core_fraction,
    ]
    .into_iter()
    .all(f64::is_finite)
    {
        return Err(Error::InvalidGeometry);
    }
    let [rx0, ry0, _, _] = rect.edges();
    let rsize = rect.size();
    let inset_rect = Rect::from_origin_size(
        Point::new(rx0 + 0.5, ry0 + 0.5),
        oxiview_base::Size::new(
            (rsize.width() - 1.0).max(1.0),
            (rsize.height() - 1.0).max(1.0),
        ),
    );
    let r = (options.radius - 0.5).max(0.0);
    let hairline = options.hairline_color.unwrap_or(palette.border_hairline);
    let tail_color = options.tail_color.unwrap_or(palette.indigo_tail);
    let body_color = options.body_color.unwrap_or(palette.cyan);
    let core_color = options.core_color.unwrap_or(palette.incandescent);

    if options.mode == CometMode::LegacyPolarCompare {
        return Ok(legacy_strokes(
            inset_rect,
            r,
            phase,
            [hairline, tail_color, body_color, core_color],
        ));
    }

    let path = rounded_rect_path(inset_rect, r)?;
    let tail_span = options.tail_fraction.clamp(0.02, 0.5);
    let body_span = options.body_fraction.clamp(0.01, tail_span);
    let core_span = options.core_fraction.clamp(0.005, body_span);

    let heads: &[f64] = match options.mode {
        CometMode::DualFiber => &[phase, phase + 0.5],
        CometMode::SingleComet | CometMode::OneShot | CometMode::LegacyPolarCompare => &[phase],
    };

    let mut primitives = Vec::with_capacity(1 + heads.len() * 13);
    primitives.push(Primitive::StrokePath(
        path.clone(),
        StrokeStyle::new(1.0),
        Brush::Solid(hairline),
    ));

    for &head in heads {
        // Short tangent gradients follow corners without projecting the whole tail
        // onto a single chord. Arc trims keep the speed uniform through the seam.
        for (span, width, color, peak, pieces) in [
            (tail_span, 1.2, tail_color, 0.44, 8),
            (body_span, 1.4, body_color, 0.90, 4),
        ] {
            let step = span / f64::from(pieces);
            for i in 0..pieces {
                let start = head - span + f64::from(i) * step;
                let alpha =
                    |t: f64| (peak * ((3.0 * t).exp() - 1.0) / (3.0_f64.exp() - 1.0)) as f32;
                let stops = [0.0, 1.0].map(|position| ColorStop {
                    position,
                    color: with_alpha(color, alpha((f64::from(i) + position) / f64::from(pieces))),
                });
                primitives.push(Primitive::StrokePath(
                    path.clone(),
                    StrokeStyle::new(width)
                        .with_trim(0.0, step)
                        .with_trim_offset(start.rem_euclid(1.0)),
                    Brush::LinearGradient(
                        point_on_rounded_rect(inset_rect, r, start),
                        point_on_rounded_rect(inset_rect, r, start + step),
                        stops.into(),
                    ),
                ));
            }
        }
        primitives.push(Primitive::StrokePath(
            path.clone(),
            StrokeStyle::round(1.65)
                .with_trim(0.0, core_span)
                .with_trim_offset((head - core_span).rem_euclid(1.0)),
            Brush::Solid(core_color),
        ));
    }

    Ok(primitives)
}

fn legacy_strokes(
    inset_rect: Rect,
    r: f64,
    phase: f64,
    [hairline, tail_color, body_color, core_color]: [Color; 4],
) -> Vec<Primitive> {
    let angle = phase.rem_euclid(1.0) * TAU;
    let [ix0, iy0, ix1, iy1] = inset_rect.edges();
    let center = Point::new((ix0 + ix1) * 0.5, (iy0 + iy1) * 0.5);
    let sweep = Brush::SweepGradient {
        center,
        start_angle: angle,
        end_angle: angle + TAU,
        stops: vec![
            ColorStop {
                position: 0.0,
                color: with_alpha(tail_color, 0.0),
            },
            ColorStop {
                position: 0.78,
                color: with_alpha(tail_color, 0.44),
            },
            ColorStop {
                position: 0.94,
                color: with_alpha(body_color, 0.90),
            },
            ColorStop {
                position: 1.0,
                color: core_color,
            },
        ],
    };
    vec![
        Primitive::Stroke(
            inset_rect,
            CornerRadii::uniform(r),
            1.0,
            Brush::Solid(hairline),
        ),
        Primitive::Stroke(inset_rect, CornerRadii::uniform(r), 1.4, sweep),
    ]
}

/// Retained view wrapper emitting the 4-pass constant-arc-length comet border
/// and coupled `54pt` `LayerBlur(8.0)` edge halation orb.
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

    /// Builds the retained [`View`] driven by `UiTree`'s frame-clock animation driver.
    pub fn view(self) -> View {
        let palette = self.palette;
        let options = self.options;
        let active = self.active;
        let halation_node: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
        let stroke_node: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));

        let halation_ref = Rc::clone(&halation_node);
        let halation_orb = node()
            .style(halation_style(
                palette,
                Point::new(-HALATION_DIAMETER, -HALATION_DIAMETER),
            ))
            .on_mount(move |id| halation_ref.set(Some(id)));

        let stroke_ref = Rc::clone(&stroke_node);
        let stroke_layer = node()
            .style(overlay_fill_style())
            .on_mount(move |id| stroke_ref.set(Some(id)));

        let mut start_time: Option<Duration> = None;
        let root_style = Style {
            background: palette.obsidian_core,
            border_radii: CornerRadii::uniform(options.radius),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                padding: Edges::all(Length::Points(self.padding)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };

        let driver = CometDriver {
            active,
            options,
            palette,
            stroke_node,
            halation_node,
        };
        node()
            .style(root_style)
            .on_layout_change(|tree, id, _| tree.wake_animation_driver(id))
            .child(halation_orb)
            .child(self.child)
            .child(stroke_layer)
            .on_animation_frame(move |tree, id, at| driver.step(tree, id, at, &mut start_time))
    }
}

struct CometDriver {
    active: bool,
    options: CometTrailOptions,
    palette: LuminousPalette,
    stroke_node: Rc<Cell<Option<NodeId>>>,
    halation_node: Rc<Cell<Option<NodeId>>>,
}

impl CometDriver {
    fn step(
        &self,
        tree: &mut UiTree,
        root: NodeId,
        at: Duration,
        start_time: &mut Option<Duration>,
    ) -> Result<AnimationStatus, UiError> {
        let bounds = tree.bounds(root)?;
        let local_rect = Rect::from_origin_size(Point::new(0.0, 0.0), bounds.size());
        let reduced = tree.reduced_motion();
        let period_secs = (self.options.period_ms.max(1) as f64) / 1000.0;

        let (phase, status) = if reduced || !self.active {
            (REDUCED_MOTION_PHASE, AnimationStatus::Settled)
        } else {
            let origin = *start_time.get_or_insert(at);
            let elapsed = at.saturating_sub(origin).as_secs_f64();
            let raw = elapsed / period_secs;
            if self.options.mode == CometMode::OneShot && raw >= 1.0 {
                (0.0, AnimationStatus::Settled)
            } else {
                (raw.rem_euclid(1.0), AnimationStatus::Active)
            }
        };

        if local_rect.size().width() > 1.0 && local_rect.size().height() > 1.0 {
            if let Some(stroke_node) = self.stroke_node.get()
                && tree.contains(stroke_node)
                && let Ok(primitives) =
                    comet_primitives(local_rect, phase, &self.options, &self.palette)
            {
                tree.set_content(stroke_node, primitives)?;
            }
            if let Some(orb_node) = self.halation_node.get()
                && tree.contains(orb_node)
            {
                let head = point_on_rounded_rect(local_rect, self.options.radius, phase);
                place_halation(tree, orb_node, head)?;
            }
        }
        Ok(status)
    }
}

fn overlay_fill_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

// The glow moves on every display opportunity. Keep it out of layout so that
// its siblings retain their measured geometry and cached scene revisions.
pub(crate) fn place_halation(tree: &mut UiTree, id: NodeId, head: Point) -> Result<(), UiError> {
    let half = HALATION_DIAMETER * 0.5;
    let shift = Affine::new([1., 0., 0., 1., head.x() - half, head.y() - half]);
    tree.set_composite(id, shift, 1.)
}

pub(crate) fn halation_style(palette: LuminousPalette, origin: Point) -> Style {
    let half = HALATION_DIAMETER * 0.5;
    let center = Point::new(half, half);
    Style {
        hit_test: false,
        blur: HALATION_BLUR_SIGMA,
        transform: Affine::new([1., 0., 0., 1., origin.x(), origin.y()]),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        background_gradient: Some(BackgroundGradient::Radial {
            start_center: center,
            start_radius: 0.0,
            end_center: center,
            end_radius: half,
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: with_alpha(palette.cyan, 0.34),
                },
                GradientStop {
                    position: 0.48,
                    color: with_alpha(palette.iris, 0.16),
                },
                GradientStop {
                    position: 1.0,
                    color: with_alpha(palette.iris, 0.0),
                },
            ],
        }),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(HALATION_DIAMETER),
            height: Length::Points(HALATION_DIAMETER),
            inset: Edges {
                left: Length::Points(0.),
                top: Length::Points(0.),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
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
