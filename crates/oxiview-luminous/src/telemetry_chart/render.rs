//! Deterministic 100k-sample telemetry synthesis, LTTB decimation, quadratic spline
//! path building, and primitive generation for [`super::LuminousTelemetryChart`].

use crate::oklch::with_alpha;
use crate::palette::LuminousPalette;
use oxiview_base::{BezierPath, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_scene::{
    Brush, ColorStop, FillRule, Primitive, StrokeCap, StrokeDash, StrokeJoin, StrokeStyle,
};
use oxiview_widgets_extra::{DataPoint, decimate_lttb};
use std::f64::consts::TAU;

/// Default sample ring-buffer capacity (`100,000` points).
pub const DEFAULT_SAMPLE_COUNT: usize = 100_000;

/// 120 Hz frame-budget reference threshold in milliseconds.
pub const FRAME_BUDGET_MS: f64 = 8.33;

/// Upper vertical chart domain in milliseconds.
pub const MAX_Y_MS: f64 = 12.0;

/// Target LTTB point budget for the main telemetry canvas.
pub(super) const CHART_DECIMATE_POINTS: usize = 160;

/// Target LTTB point budget for the mini-waveform range scrubber.
pub(super) const SCRUBBER_DECIMATE_POINTS: usize = 120;

/// Operating telemetry workload profile for [`super::LuminousTelemetryChart`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TelemetryMode {
    /// Steady interactive 120 Hz stream (`~2.2..=4.6 ms` GPU).
    #[default]
    Live,
    /// Heavy shader/layout burst (`~4.5..=10.8 ms` GPU, crossing `8.33 ms`).
    Burst,
    /// Quiet near-idle profile (`~1.1..=1.9 ms` GPU).
    Calm,
}

/// One sampled telemetry frame pair (GPU frame time and scene encode time).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TelemetrySample {
    /// Zero-based frame index in the series.
    pub frame: usize,
    /// Primary GPU frame time in milliseconds.
    pub gpu_ms: f64,
    /// Secondary scene encode time in milliseconds.
    pub encode_ms: f64,
}

/// Floating `OpticalGlass` HUD readout values for the currently locked sample.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub struct TelemetryHudReadout {
    /// Highlighted frame number.
    pub frame: usize,
    /// Display refresh rate in Hz.
    pub refresh_hz: f64,
    /// Primary GPU frame time in milliseconds.
    pub gpu_ms: f64,
    /// Secondary scene encode time in milliseconds.
    pub encode_ms: f64,
}

impl Default for TelemetryHudReadout {
    fn default() -> Self {
        Self {
            frame: 0,
            refresh_hz: 120.0,
            gpu_ms: 2.40,
            encode_ms: 0.92,
        }
    }
}

/// Deterministically synthesizes `count` paired `(gpu_ms, encode_ms)` telemetry points.
#[must_use]
pub fn generate_telemetry_series(
    mode: TelemetryMode,
    count: usize,
) -> (Vec<DataPoint>, Vec<DataPoint>) {
    let mut gpu = Vec::with_capacity(count);
    let mut encode = Vec::with_capacity(count);
    for idx in 0..count {
        let x = idx as f64;
        let t = x * 0.0085;
        let slow = (t * 0.17).sin();
        let mid = (t * 0.73 + 0.6).sin();
        let fast = (t * 2.41 + 1.3).cos();
        let (g, e) = match mode {
            TelemetryMode::Live => {
                let g_val = 2.85 + 0.75 * slow + 0.55 * mid + 0.28 * fast;
                let e_val = 1.05 + 0.25 * slow + 0.18 * fast;
                (g_val, e_val)
            }
            TelemetryMode::Burst => {
                let wave = ((t * 0.31).sin()).max(0.0);
                let spike = wave * wave * wave * 5.8;
                let g_val = 4.2 + spike + 0.85 * mid + 0.45 * fast;
                let e_val = 1.9 + spike * 0.28 + 0.30 * mid;
                (g_val, e_val)
            }
            TelemetryMode::Calm => {
                let g_val = 1.42 + 0.22 * slow + 0.14 * mid + 0.06 * fast;
                let e_val = 0.54 + 0.09 * slow + 0.05 * fast;
                (g_val, e_val)
            }
        };
        gpu.push(DataPoint::new(x, g.clamp(0.2, MAX_Y_MS - 0.2)));
        encode.push(DataPoint::new(x, e.clamp(0.1, MAX_Y_MS - 0.4)));
    }
    (gpu, encode)
}

pub(super) fn wave_sample(
    mode: TelemetryMode,
    count: usize,
    index: usize,
    phase: f64,
) -> (f64, f64) {
    let t = index as f64 / count.max(1) as f64;
    let steady = 3.8 + (t * 14. + phase).sin() * 1.45 + (t * 27. - phase * 1.3).cos() * 0.72;
    let gpu = match mode {
        TelemetryMode::Live => steady,
        TelemetryMode::Burst => steady + (t * 22. + phase * 1.5).sin().max(0.).powi(4) * 3.1,
        TelemetryMode::Calm => 2.1 + (t * 8. + phase * 0.4).sin() * 0.45,
    }
    .clamp(0.8, 8.9);
    (gpu, 0.45 + gpu * 0.12)
}

pub(super) fn wave_series(
    mode: TelemetryMode,
    count: usize,
    phase: f64,
) -> (Vec<DataPoint>, Vec<DataPoint>) {
    (0..count)
        .map(|index| {
            let x = index as f64;
            let (gpu, encode) = wave_sample(mode, count, index, phase);
            (DataPoint::new(x, gpu), DataPoint::new(x, encode))
        })
        .unzip()
}

/// Slices `series` to the normalized `(scrub_start, scrub_width)` window and decimates via LTTB.
#[must_use]
pub fn decimate_window(
    series: &[DataPoint],
    scrub_start: f64,
    scrub_width: f64,
    threshold: usize,
) -> Vec<DataPoint> {
    if series.is_empty() {
        return Vec::new();
    }
    let len = series.len();
    let width = scrub_width.clamp(0.02, 1.0);
    let start = scrub_start.clamp(0.0, (1.0 - width).max(0.0));
    let start_idx = ((start * len as f64).floor() as usize).min(len.saturating_sub(1));
    let mut end_idx = (((start + width) * len as f64).ceil() as usize).min(len);
    if end_idx <= start_idx + 2 {
        end_idx = (start_idx + 2).min(len);
    }
    decimate_lttb(&series[start_idx..end_idx], threshold)
}

pub(super) const PLOT_INSET: f64 = 12.0;

pub(super) struct ChartRenderInput<'a> {
    pub size: Size,
    pub gpu: &'a [DataPoint],
    pub encode: &'a [DataPoint],
    pub cursor: Option<TelemetryHudReadout>,
    pub pulse_phase: f64,
    pub palette: LuminousPalette,
}

pub(super) fn render_chart(input: &ChartRenderInput<'_>) -> Vec<Primitive> {
    let w = input.size.width().max(1.0);
    let h = input.size.height().max(1.0);
    let pad_x = PLOT_INSET;
    let pad_y = 16.0;
    let plot_w = (w - pad_x * 2.0).max(1.0);
    let plot_h = (h - pad_y - 14.0).max(1.0);
    let baseline_y = pad_y + plot_h;

    let mut primitives = Vec::with_capacity(14);
    push_reference_lines(&mut primitives, pad_x, pad_y, plot_w, plot_h, input.palette);

    let gpu_pts = map_points(input.gpu, pad_x, pad_y, plot_w, plot_h);
    let enc_pts = map_points(input.encode, pad_x, pad_y, plot_w, plot_h);

    if let Some(area) = build_area_path(&gpu_pts, baseline_y) {
        let gradient = Brush::LinearGradient(
            Point::new(0.0, pad_y),
            Point::new(0.0, baseline_y),
            vec![
                ColorStop {
                    position: 0.0,
                    color: with_alpha(input.palette.iris, 0.34),
                },
                ColorStop {
                    position: 1.0,
                    color: with_alpha(input.palette.iris, 0.0),
                },
            ],
        );
        primitives.push(Primitive::FillPath(area, FillRule::NonZero, gradient));
    }

    if let Some(enc_path) = build_quadratic_spline(&enc_pts) {
        let style = StrokeStyle::round(1.4);
        primitives.push(Primitive::StrokePath(
            enc_path,
            style,
            Brush::Solid(input.palette.cyan),
        ));
    }

    if let Some(gpu_path) = build_quadratic_spline(&gpu_pts) {
        let style = StrokeStyle::round(2.3);
        primitives.push(Primitive::StrokePath(
            gpu_path,
            style,
            Brush::Solid(input.palette.iris),
        ));
    }

    draw_crosshair(&mut primitives, input, pad_y, baseline_y);
    primitives
}

fn push_reference_lines(
    primitives: &mut Vec<Primitive>,
    pad_x: f64,
    pad_y: f64,
    plot_w: f64,
    plot_h: f64,
    palette: LuminousPalette,
) {
    for ratio in [0.15, 0.43, 0.71, 1.0] {
        let y = pad_y + plot_h * ratio;
        primitives.push(Primitive::Fill(
            Rect::new(pad_x, y, pad_x + plot_w, y + 1.),
            CornerRadii::uniform(0.),
            Brush::Solid(palette.border_hairline),
        ));
    }
    let budget_y = pad_y + plot_h * (1.0 - (FRAME_BUDGET_MS / MAX_Y_MS).clamp(0.0, 1.0));
    if let Ok(budget_path) = BezierPath::new(vec![
        PathCommand::MoveTo(Point::new(pad_x, budget_y)),
        PathCommand::LineTo(Point::new(pad_x + plot_w, budget_y)),
    ]) {
        let dashed = StrokeStyle::new(1.0).with_dash(StrokeDash::binary(5.0, 4.0));
        primitives.push(Primitive::StrokePath(
            budget_path,
            dashed,
            Brush::Solid(with_alpha(palette.amber, 0.85)),
        ));
    }
}

fn draw_crosshair(
    primitives: &mut Vec<Primitive>,
    input: &ChartRenderInput<'_>,
    pad_y: f64,
    baseline_y: f64,
) {
    if let Some(cursor) = input.cursor {
        let (start, span) = domain(input.gpu);
        let x = PLOT_INSET
            + (cursor.frame as f64 - start) / span * (input.size.width() - 2.0 * PLOT_INSET);
        let y = baseline_y - cursor.gpu_ms / MAX_Y_MS * (baseline_y - pad_y);
        let lock_pt = Point::new(x, y);
        if let Ok(crosshair) = BezierPath::new(vec![
            PathCommand::MoveTo(Point::new(lock_pt.x(), pad_y)),
            PathCommand::LineTo(Point::new(lock_pt.x(), baseline_y)),
        ]) {
            let line_style = StrokeStyle {
                width: 1.0,
                cap: StrokeCap::Butt,
                join: StrokeJoin::Miter,
                miter_limit: 4.0,
                dash: Some(StrokeDash::binary(3.0, 3.0)),
                trim_start: 0.0,
                trim_end: 1.0,
                trim_offset: 0.0,
            };
            primitives.push(Primitive::StrokePath(
                crosshair,
                line_style,
                Brush::Solid(with_alpha(input.palette.border_strong, 0.9)),
            ));
        }
        let pulse = 0.5 + 0.5 * (input.pulse_phase * TAU).sin();
        let rings = [
            (12.0 + 4.0 * pulse, with_alpha(input.palette.cyan, 0.22)),
            (7.5 + 2.0 * pulse, with_alpha(input.palette.iris, 0.52)),
            (3.5, input.palette.incandescent),
        ];
        for (radius, color) in rings {
            let rect = Rect::from_origin_size(
                Point::new(lock_pt.x() - radius, lock_pt.y() - radius),
                Size::new(radius * 2.0, radius * 2.0),
            );
            primitives.push(Primitive::Fill(
                rect,
                CornerRadii::uniform(radius),
                Brush::Solid(color),
            ));
        }
    }
}

/// Builds primitives for the interactive [`super::RangeScrubber`] mini-waveform track.
pub(super) fn render_scrubber(
    size: Size,
    mini_series: &[DataPoint],
    scrub_start: f64,
    scrub_width: f64,
    palette: LuminousPalette,
) -> Vec<Primitive> {
    let w = size.width().max(1.0);
    let h = size.height().max(1.0);
    let pad_x = 6.0;
    let pad_y = 6.0;
    let plot_w = (w - pad_x * 2.0).max(1.0);
    let plot_h = (h - pad_y * 2.0).max(1.0);

    let mut primitives = Vec::with_capacity(5);
    let pts = map_points(mini_series, pad_x, pad_y, plot_w, plot_h);
    if let Some(wave) = build_quadratic_spline(&pts) {
        primitives.push(Primitive::StrokePath(
            wave,
            StrokeStyle::round(1.1),
            Brush::Solid(with_alpha(palette.iris, 0.55)),
        ));
    }

    let width = scrub_width.clamp(0.05, 1.0);
    let start = scrub_start.clamp(0.0, (1.0 - width).max(0.0));
    let win_x = start * w;
    let win_w = (width * w).max(12.0).min(w - win_x);
    let win_rect =
        Rect::from_origin_size(Point::new(win_x, 1.0), Size::new(win_w, (h - 2.0).max(1.0)));

    primitives.push(Primitive::Fill(
        win_rect,
        CornerRadii::uniform(0.0),
        Brush::Solid(with_alpha(palette.iris, 0.05)),
    ));
    for (x, color) in [
        (win_x, palette.iris),
        ((win_x + win_w - 2.).max(win_x), palette.cyan),
    ] {
        primitives.push(Primitive::Fill(
            Rect::new(x, 0., x + 2., h),
            CornerRadii::uniform(0.),
            Brush::Solid(color),
        ));
    }
    primitives
}

pub(super) fn domain(series: &[DataPoint]) -> (f64, f64) {
    let start = series.first().map_or(0.0, |p| p.x);
    let end = series.last().map_or(start, |p| p.x);
    (start, (end - start).max(1.0))
}

fn map_points(
    series: &[DataPoint],
    pad_x: f64,
    pad_y: f64,
    plot_w: f64,
    plot_h: f64,
) -> Vec<Point> {
    let (start, span) = domain(series);
    series
        .iter()
        .map(|p| {
            let x = pad_x + (p.x - start) / span * plot_w;
            let y = pad_y + plot_h * (1.0 - p.y / MAX_Y_MS);
            Point::new(x, y)
        })
        .collect()
}

fn build_quadratic_spline(points: &[Point]) -> Option<BezierPath> {
    if points.len() < 2 {
        return None;
    }
    let mut cmds = Vec::with_capacity(points.len() + 1);
    cmds.push(PathCommand::MoveTo(points[0]));
    for i in 1..points.len().saturating_sub(1) {
        let mid = Point::new(
            (points[i].x() + points[i + 1].x()) * 0.5,
            (points[i].y() + points[i + 1].y()) * 0.5,
        );
        cmds.push(PathCommand::QuadTo(points[i], mid));
    }
    if let Some(&last) = points.last() {
        cmds.push(PathCommand::LineTo(last));
    }
    BezierPath::new(cmds).ok()
}

fn build_area_path(points: &[Point], baseline_y: f64) -> Option<BezierPath> {
    if points.len() < 2 {
        return None;
    }
    let first = points[0];
    let last = *points.last()?;
    let mut cmds = Vec::with_capacity(points.len() + 4);
    cmds.push(PathCommand::MoveTo(Point::new(first.x(), baseline_y)));
    cmds.push(PathCommand::LineTo(first));
    for i in 1..points.len().saturating_sub(1) {
        let mid = Point::new(
            (points[i].x() + points[i + 1].x()) * 0.5,
            (points[i].y() + points[i + 1].y()) * 0.5,
        );
        cmds.push(PathCommand::QuadTo(points[i], mid));
    }
    cmds.push(PathCommand::LineTo(last));
    cmds.push(PathCommand::LineTo(Point::new(last.x(), baseline_y)));
    cmds.push(PathCommand::Close);
    BezierPath::new(cmds).ok()
}
