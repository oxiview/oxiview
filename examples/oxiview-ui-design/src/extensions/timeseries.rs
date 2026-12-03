//! Synchronized inspection of deterministic frame and memory streams.
use super::*;
use oxiview::effect;
use oxiview::extra::*;

fn samples(start: usize, end: usize, period: usize, memory: bool) -> Vec<DataPoint> {
    (start..end)
        .map(|i| {
            let x = i as f64;
            let phase = x * 240. / period as f64;
            let wave = (phase * 0.071).sin() + 0.32 * (phase * 0.127).cos();
            let y = if memory {
                82. + 4. * wave + phase % 56. * 0.04
            } else {
                6.4 + 1.1 * wave + if phase % 59. < 1. { 2.8 } else { 0. }
            };
            DataPoint::new(x, (y * 100.).round() / 100.)
        })
        .collect()
}

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let scale = state(240_usize)?;
    let curve = state(CurveInterpolation::Linear)?;
    let cursor: ChartCrosshair = state(None)?;
    let zoom = state(None)?;
    let hidden = state(Default::default())?;
    let frames = state(Vec::new())?;
    let memory = state(Vec::new())?;
    let frame_name = l.tr("Frame time (ms)", "帧耗时 (ms)");
    let mem_name = l.tr("Memory (MB)", "内存 (MB)");
    effect(move || {
        let n = scale.get()?;
        frames.set(vec![ChartSeries::new(
            "frame",
            frame_name,
            samples(0, n, n, false),
        )])?;
        memory.set(vec![
            ChartSeries::new("memory", mem_name, samples(0, n, n, true))
                .area_fill(true)
                .color_slot(1),
        ])?;
        zoom.set(None)
    })
    .map_err(err)?;
    let controls = toolbar(l, scale, curve, frames, memory, zoom)?;
    let appearance = s.appearance_mode;
    let plots = changing(
        move || curve.get(),
        move |interpolation| {
            let chart = |source| {
                LineChart::reactive(source)
                    .appearance(appearance)
                    .crosshair_x(cursor)
                    .zoom_domain(zoom)
                    .hidden_series(hidden)
                    .show_legend(false)
                    .interpolation(interpolation)
                    .max_points(560)
            };
            Ok(col(10.)
                .child(heading(frame_name))
                .child(host(
                    chart(frames)
                        .label(frame_name)
                        .reference_lines(vec![ReferenceLine::horizontal(8.33, "8.33 ms @ 120 Hz")])
                        .view(),
                    246.,
                ))
                .child(heading(mem_name))
                .child(host(chart(memory).label(mem_name).view(), 224.)))
        },
    );
    let count = live(move || {
        frames.with(|v| {
            format!(
                "{} {}",
                v.first().map_or(0, |s| s.points.len()),
                l.tr("samples", "个样本")
            )
        })
    });
    let legend = ChartLegend::new(
        vec![
            LegendItem::new("frame", frame_name, 0),
            LegendItem::new("memory", mem_name, 1),
        ],
        hidden,
    )
    .appearance(appearance)
    .view();
    Ok(col(10.)
        .child(controls)
        .child(count)
        .child(legend)
        .child(plots)
        .child(code(s, l, EXAMPLE)))
}

const EXAMPLE: &str = r#"use oxiview::extra::LineChart;
let chart = LineChart::reactive(streams)
    .crosshair_x(cursor).zoom_domain(domain)
    .max_points(560).appearance(appearance).view();"#;

fn toolbar(
    l: Locale,
    scale: Signal<usize>,
    curve: Signal<CurveInterpolation>,
    frames: Signal<Vec<ChartSeries>>,
    memory: Signal<Vec<ChartSeries>>,
    zoom: Signal<Option<(f64, f64)>>,
) -> Ui {
    Ok(wall(8.)
        .child(choice(
            l.tr("Samples", "样本"),
            scale,
            [
                (240, l.tr("240 pts", "240 点")),
                (100_000, l.tr("100,000 pts (LTTB)", "100,000 点 (LTTB)")),
            ],
            312.,
        )?)
        .child(choice(
            l.tr("Curve", "曲线"),
            curve,
            [
                (CurveInterpolation::Linear, l.tr("Linear", "直线")),
                (
                    CurveInterpolation::MonotoneCubic,
                    l.tr("Monotone cubic", "单调三次"),
                ),
            ],
            240.,
        )?)
        .child(button(l.tr("Append Burst", "追加样本"), move || {
            let Ok(period) = scale.get() else { return };
            for (series, mem) in [(frames, false), (memory, true)] {
                let _ = series.update(|items| {
                    if let Some(v) = items.first_mut() {
                        let n = v.points.len();
                        v.points.extend(samples(n, n + 120, period, mem));
                    }
                });
            }
        }))
        .child(button(l.tr("Reset Zoom", "重置缩放"), move || {
            let _ = zoom.set(None);
        })))
}
