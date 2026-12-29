//! The overview and telemetry screens share a synthetic trace. Decimation only affects paint.
//! Cursor values, the plotted marker and the mini-map use the original frame indices.

use super::{
    LuminousLanguage, LuminousPalette, StudioState, column, dot, label, mono, row, spacer,
    to_ui_err,
};
use oxiview::desktop::PointerButton;
use oxiview::extra::{DataPoint, decimate_lttb};
use oxiview::input::{NodeSemantics, PointerEventKind, SemanticRole};
use oxiview::luminous::with_alpha;
use oxiview::style::{
    BoxShadow, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position, Style,
};
use oxiview::window::{
    BezierPath, Brush, ColorStop, FillRule, PathCommand, Primitive, StrokeStyle,
};
use oxiview::{
    AnimationStatus, Color, CornerRadii, Point, PointerCursor, Rect, Signal, Size, UiError, View,
    effect, node, signal,
};
use std::{rc::Rc, time::Duration};

const HZ: usize = 120;
const MINUTE: usize = 60 * HZ;
const N: usize = 15 * MINUTE;

#[derive(Clone, Copy, PartialEq)]
struct Cursor {
    frame: usize,
    data: [f64; 3],
}

#[derive(Clone, Copy, PartialEq)]
struct Span {
    start: usize,
    len: usize,
}
impl Span {
    fn frame(self, t: f64) -> usize {
        self.start + (t.clamp(0., 1.) * (self.len - 1) as f64).round() as usize
    }

    fn centered(ratio: f64, len: usize) -> Self {
        let start = ((ratio * N as f64) as usize)
            .saturating_sub(len / 2)
            .min(N - len);
        Self { start, len }
    }
}

fn readings(frame: usize, phase: f64) -> [f64; 3] {
    let u = frame as f64 / N as f64;
    let h = (u * 11.4 - 0.47 + phase).sin();
    let gpu = 5.0
        + 1.22 * h
        + (u * 37.0 - phase * 1.4).sin() * 0.37
        + (u * 72.4 + phase * 0.5).cos() * 0.18;
    [
        gpu,
        1.86 + 0.14 * h + (u * 30. + phase).sin() * 0.085,
        1.06 + (u * 16. - phase).cos() * 0.08,
    ]
}

pub(super) fn plot(
    state: &StudioState,
    p: LuminousPalette,
    window: Option<Signal<usize>>,
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let compact = window.is_none();
    let span =
        signal(Span::centered(0.5, if compact { 52_000 } else { 54_000 })).map_err(to_ui_err)?;
    let pointer = signal(None::<f64>).map_err(to_ui_err)?;
    let elapsed = signal(0.0_f64).map_err(to_ui_err)?;
    let size = signal(Size::new(0., 0.)).map_err(to_ui_err)?;
    let cursor = track_cursor(span, elapsed, pointer)?;
    // Pick a shared set of frame IDs only when the time range changes. Live
    // playback resamples those IDs, the HUD and the overview at one phase.
    let values: Vec<DataPoint> = (0..N)
        .map(|i| DataPoint::new(i as f64, readings(i, 0.)[0]))
        .collect();
    let mini = decimate_lttb(&values, 120);
    let points = oxiview::memo(move || {
        let range = span.get()?;
        Ok(Rc::new(decimate_lttb(
            &values[range.start..range.start + range.len],
            100,
        )))
    })
    .map_err(to_ui_err)?;
    let canvas =
        node()
            .style(Style {
                background: p.well,
                border_radii: CornerRadii::uniform(8.),
                overflow: Overflow::Clip,
                cursor: Some(PointerCursor::Crosshair),
                layout: LayoutStyle {
                    position: Position::Relative,
                    width: Length::Percent(1.),
                    height: Length::Points(if compact { 204. } else { 220. }),
                    ..Default::default()
                },
                ..Default::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Gallery frame timeline", "画廊帧时间线"),
            ))
            .on_layout_change(move |_, _, r| {
                size.set_if_changed(r.size()).map(|_| ()).map_err(to_ui_err)
            })
            .on_pointer(move |event, tree, _| {
                let Ok(bounds) = tree.bounds(event.current_target) else {
                    return;
                };
                let next = match event.kind {
                    PointerEventKind::Move | PointerEventKind::Enter => Some(
                        (event.local_position.x() / bounds.size().width().max(1.)).clamp(0., 1.),
                    ),
                    PointerEventKind::Leave | PointerEventKind::Cancel => None,
                    _ => return,
                };
                let _ = pointer.set_if_changed(next);
            })
            .bind_content(move || {
                Ok(paths(
                    p,
                    size.get()?,
                    points.get()?.as_slice(),
                    span.get()?,
                    compact,
                    elapsed.get()?,
                ))
            })
            .child(node().style(overlay()).bind_content(move || {
                Ok(marker(p, size.get()?, span.get()?, cursor.get()?, compact))
            }))
            .child(hud(p, size, span, cursor, compact, lang));
    let canvas = state.chart_playback.track(playback(
        canvas,
        state.chart_playback.enabled,
        elapsed,
        window,
    ));
    Ok(match window {
        Some(index) => ranged_chart(
            canvas.child(budget(p, lang)),
            index,
            span,
            scrubber(p, span, mini, elapsed, size, lang),
        ),
        None => canvas,
    })
}

fn ranged_chart(canvas: View, window: Signal<usize>, span: Signal<Span>, overview: View) -> View {
    column(12.)
        .child(canvas)
        .child(overview)
        .on_binding(move |_, _| {
            effect(move || {
                let len = window_samples(window.get()?);
                span.set_if_changed(Span::centered(0.5, len))?;
                Ok(())
            })
            .map(|_| ())
            .map_err(to_ui_err)
        })
}

fn window_samples(index: usize) -> usize {
    match index {
        0 => MINUTE,
        1 => 5 * MINUTE,
        2 => N,
        _ => N / 2,
    }
}

fn track_cursor(
    span: Signal<Span>,
    elapsed: Signal<f64>,
    pointer: Signal<Option<f64>>,
) -> Result<oxiview::Memo<Cursor>, UiError> {
    oxiview::memo(move || {
        let span = span.get()?;
        let seconds = elapsed.get()?;
        let scan = (0.62 + seconds * HZ as f64 / span.len as f64).fract();
        let frame = span.frame(pointer.get()?.unwrap_or(scan));
        Ok(Cursor {
            frame,
            data: readings(frame, seconds),
        })
    })
    .map_err(to_ui_err)
}

fn playback(
    canvas: View,
    live: Signal<bool>,
    elapsed: Signal<f64>,
    window: Option<Signal<usize>>,
) -> View {
    let mut last = None::<Duration>;
    canvas
        .on_binding(move |id, sender| {
            effect(move || {
                let _ = live.get()?;
                if let Some(index) = window {
                    let _ = index.get()?;
                }
                sender
                    .wake_animation_driver(id)
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(to_ui_err)
        })
        .on_animation_frame(move |tree, _, now| {
            let playing = live.get().map_err(to_ui_err)?
                && !tree.reduced_motion()
                && window.is_none_or(|w| w.get().ok() == Some(3));
            if !playing {
                last = None;
                return Ok(AnimationStatus::Settled);
            }
            let dt = last
                .replace(now)
                .map_or(0., |at| now.saturating_sub(at).as_secs_f64());
            elapsed
                .set_if_changed(elapsed.get().map_err(to_ui_err)? + dt.min(0.1))
                .map_err(to_ui_err)?;
            Ok(AnimationStatus::Active)
        })
}

fn overlay() -> Style {
    Style {
        hit_test: false,
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn paths(
    p: LuminousPalette,
    size: Size,
    pts: &[DataPoint],
    span: Span,
    compact: bool,
    phase: f64,
) -> Vec<Primitive> {
    let w = size.width();
    let h = size.height();
    if w < 1. || h < 1. {
        return Vec::new();
    }
    let mut out = Vec::new();
    for ratio in [0.2, 0.45, 0.67, 0.85] {
        out.push(fill(
            0.,
            h * ratio,
            w,
            1.,
            0.,
            with_alpha(p.text_secondary, 0.11),
        ));
    }
    if !compact {
        let y = h * (1. - 8.33 / 12.);
        let mut commands = Vec::new();
        for i in 0..(w / 10.).ceil() as usize {
            let x = i as f64 * 10.;
            commands.extend([
                PathCommand::MoveTo(Point::new(x, y)),
                PathCommand::LineTo(Point::new(x + 5., y)),
            ]);
        }
        stroke(&mut out, commands, p.rose, 1.);
    }
    for (index, (color, width)) in [
        (p.iris, 2.),
        (p.cyan, 1.5),
        (with_alpha(p.text_primary, 0.58), 1.1),
    ]
    .into_iter()
    .enumerate()
    .take(if compact { 1 } else { 3 })
    {
        let line: Vec<_> = pts
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let frame = s.x as usize;
                let x = (s.x - span.start as f64) / (span.len - 1) as f64 * w;
                let y = h * (1. - readings(frame, phase)[index] / 12.);
                if i == 0 {
                    PathCommand::MoveTo(Point::new(x, y))
                } else {
                    PathCommand::LineTo(Point::new(x, y))
                }
            })
            .collect();
        if index < 2 {
            let mut area = line.clone();
            area.extend([
                PathCommand::LineTo(Point::new(w, h)),
                PathCommand::LineTo(Point::new(0., h)),
                PathCommand::Close,
            ]);
            if let Ok(path) = BezierPath::new(area) {
                let gradient = Brush::LinearGradient(
                    Point::new(0., h * 0.32),
                    Point::new(0., h),
                    vec![
                        ColorStop {
                            position: 0.,
                            color: with_alpha(color, 0.3),
                        },
                        ColorStop {
                            position: 1.,
                            color: with_alpha(color, 0.),
                        },
                    ],
                );
                out.push(Primitive::FillPath(path, FillRule::NonZero, gradient));
            }
        }
        stroke(&mut out, line, color, width);
    }
    out
}

fn marker(
    p: LuminousPalette,
    size: Size,
    span: Span,
    cursor: Cursor,
    compact: bool,
) -> Vec<Primitive> {
    let x = cursor.frame.saturating_sub(span.start) as f64 / (span.len - 1) as f64 * size.width();
    let y = size.height() * (1. - cursor.data[0] / 12.);
    let mut out = Vec::new();
    if !compact {
        out.push(fill(
            x,
            0.,
            1.,
            size.height(),
            0.,
            with_alpha(p.text_primary, 0.25),
        ));
    }
    for (r, color) in [
        (11., with_alpha(p.iris, 0.18)),
        (6., p.iris),
        (4.5, p.well),
        (2.6, p.text_primary),
    ] {
        out.push(fill(x - r, y - r, r * 2., r * 2., r, color));
    }
    out
}

fn hud(
    p: LuminousPalette,
    size: Signal<Size>,
    span: Signal<Span>,
    cursor: oxiview::Memo<Cursor>,
    compact: bool,
    lang: LuminousLanguage,
) -> View {
    let panel = node().bind_style(move || {
        let span = span.get()?;
        let x = cursor.get()?.frame.saturating_sub(span.start) as f64 / (span.len - 1) as f64
            * size.get()?.width();
        let width = if compact { 174. } else { 348. };
        let right = (size.get()?.width() - width - 10.).max(10.);
        Ok(Style {
            hit_test: false,
            background: p.glass_fill,
            backdrop_blur: 20.,
            border_color: p.border_strong,
            border_radii: CornerRadii::uniform(8.),
            box_shadow: vec![BoxShadow {
                offset_y: 1.,
                inset: true,
                ..BoxShadow::new(p.catchlight)
            }],
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: Length::Points(if compact {
                        right
                    } else {
                        (x - width * 0.5).clamp(10., right)
                    }),
                    top: Length::Points(if compact { 12. } else { 18. }),
                    right: Length::Auto,
                    bottom: Length::Auto,
                },
                width: Length::Points(width),
                flex_direction: FlexDirection::Column,
                border_width: Edges::all(1.),
                padding: Edges::symmetric(Length::Points(12.), Length::Points(8.)),
                row_gap: Length::Points(6.),
                ..Default::default()
            },
            ..Default::default()
        })
    });
    if compact {
        return panel
            .child(mono(
                lang.text("ACTIVE LOCK-ON", "当前锁定帧"),
                p.text_secondary,
            ))
            .child(label("", 13., 600, p.text_primary).bind_text(move || {
                Ok(format!(
                    "{:.2} ms  ·  {}",
                    cursor.get()?.data[0],
                    lang.text("GPU frame", "GPU 帧")
                ))
            }));
    }
    let mut metrics = row(6.);
    for (i, (name, ink)) in [
        ("GPU", p.iris),
        (lang.text("Layout", "布局"), p.cyan),
        (lang.text("Scene", "场景"), p.text_secondary),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            metrics = metrics.child(spacer());
        }
        metrics = metrics.child(dot(ink)).child(
            mono("", p.text_primary)
                .bind_text(move || Ok(format!("{name} {:.2} ms", cursor.get()?.data[i]))),
        );
    }
    panel
        .child(
            row(8.)
                .child(mono("", p.text_primary).bind_text(move || {
                    Ok(format!(
                        "{} #{}",
                        lang.text("Frame", "帧"),
                        cursor.get()?.frame
                    ))
                }))
                .child(spacer())
                .child(mono("120.0 Hz", p.cyan)),
        )
        .child(metrics)
}

fn budget(p: LuminousPalette, lang: LuminousLanguage) -> View {
    node()
        .style(Style {
            hit_test: false,
            background: p.error_bg,
            border_color: p.rose,
            border_radii: CornerRadii::uniform(4.),
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: Length::Points(12.),
                    top: Length::Points(55.),
                    right: Length::Auto,
                    bottom: Length::Auto,
                },
                padding: Edges::symmetric(Length::Points(8.), Length::Points(3.)),
                border_width: Edges::all(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(mono(
            lang.text("8.33 ms  ·  120 Hz Budget", "8.33 ms  ·  120 Hz 帧预算"),
            p.rose,
        ))
}

fn scrubber(
    p: LuminousPalette,
    span: Signal<Span>,
    data: Vec<DataPoint>,
    elapsed: Signal<f64>,
    size: Signal<Size>,
    lang: LuminousLanguage,
) -> View {
    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Slider,
            lang.text("Gallery time range", "画廊时间范围"),
        ))
        .style(Style {
            background: p.well,
            border_radii: CornerRadii::uniform(6.),
            overflow: Overflow::Clip,
            cursor: Some(PointerCursor::Grab),
            layout: LayoutStyle {
                position: Position::Relative,
                height: Length::Points(30.),
                ..Default::default()
            },
            ..Default::default()
        })
        .bind_content(move || {
            let w = size.get()?.width();
            let time = elapsed.get()?;
            let mut waveform = Vec::new();
            let line = data
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let pt = Point::new(
                        w * s.x / (N - 1) as f64,
                        25. - readings(s.x as usize, time)[0] * 2.0,
                    );
                    if i == 0 {
                        PathCommand::MoveTo(pt)
                    } else {
                        PathCommand::LineTo(pt)
                    }
                })
                .collect();
            stroke(&mut waveform, line, with_alpha(p.iris, 0.6), 1.);
            Ok(waveform)
        })
        .on_pointer(move |ev, tree, cmd| {
            let id = ev.current_target;
            match ev.kind {
                PointerEventKind::Down if ev.button == Some(PointerButton::Primary) => {
                    cmd.capture(id);
                }
                PointerEventKind::Move if tree.capture_holder() == Some(id) => {}
                PointerEventKind::Up
                    if ev.button == Some(PointerButton::Primary)
                        && tree.capture_holder() == Some(id) =>
                {
                    cmd.release_capture(id);
                    return;
                }
                _ => return,
            }
            if let Ok(bounds) = tree.bounds(id)
                && let Ok(window) = span.get()
            {
                let x = ev.local_position.x() / bounds.size().width().max(1.);
                let _ = span.set_if_changed(Span::centered(x, window.len));
            }
        })
        .child(node().bind_style(move || {
            let window = span.get()?;
            Ok(Style {
                hit_test: false,
                background: with_alpha(p.iris, 0.11),
                border_color: p.text_primary,
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        left: Length::Percent(window.start as f64 / N as f64),
                        right: Length::Auto,
                        top: Length::Points(3.),
                        bottom: Length::Points(3.),
                    },
                    width: Length::Percent(window.len as f64 / N as f64),
                    border_width: Edges::symmetric(2., 0.),
                    ..Default::default()
                },
                ..Default::default()
            })
        }))
}

pub(super) fn fill(x: f64, y: f64, w: f64, h: f64, r: f64, color: Color) -> Primitive {
    Primitive::Fill(
        Rect::from_origin_size(Point::new(x, y), Size::new(w, h)),
        CornerRadii::uniform(r),
        Brush::Solid(color),
    )
}

pub(super) fn stroke(
    out: &mut Vec<Primitive>,
    commands: Vec<PathCommand>,
    color: Color,
    width: f64,
) {
    if let Ok(path) = BezierPath::new(commands) {
        out.push(Primitive::StrokePath(
            path,
            StrokeStyle::round(width),
            Brush::Solid(color),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_windows_cover_the_full_120_hz_domain() {
        for (index, minutes) in [1, 5, 15].into_iter().enumerate() {
            let span = Span::centered(0.5, window_samples(index));
            assert_eq!(span.frame(1.) - span.frame(0.) + 1, minutes * 60 * 120);
        }
        let all = Span::centered(1., window_samples(2));
        assert_eq!((all.start, all.frame(1.)), (0, 107_999));
    }

    #[test]
    fn live_trace_and_cursor_share_the_same_clock() {
        let span = signal(Span::centered(0.5, N)).unwrap();
        let elapsed = signal(0.).unwrap();
        let pointer = signal(Some(0.5)).unwrap();
        let cursor = track_cursor(span, elapsed, pointer).unwrap();
        let start = cursor.get().unwrap();
        elapsed.set(1.).unwrap();
        let next = cursor.get().unwrap();
        assert_eq!(next.frame, start.frame);
        assert_ne!(next.data, start.data);
        assert_eq!(next.data, readings(next.frame, 1.));
    }
}
