//! Feature navigation and live workload metrics.
use super::*;
use oxiview::extra::{Sparkline, SparklineKind};
use oxiview::{Size, effect};

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let mut metrics = wall(10.);
    for (i, (name, unit, base, kind)) in [
        (l.tr("Frame time", "帧耗时"), "ms", 6.4, SparklineKind::Line),
        (
            l.tr("Throughput", "吞吐量"),
            "Hz",
            120.,
            SparklineKind::Area,
        ),
        (l.tr("Memory", "内存"), "MB", 86., SparklineKind::Columns),
        (l.tr("Draw calls", "绘制调用"), "", 42., SparklineKind::Line),
    ]
    .into_iter()
    .enumerate()
    {
        let values = state(Vec::new())?;
        let tick = s.tick;
        effect(move || {
            let t = (tick.get()? % 10000) as f64;
            values.set(
                (0..32)
                    .map(|n| base * (1. + 0.08 * (t + f64::from(n) * 0.73 + i as f64).sin()))
                    .collect(),
            )
        })
        .map_err(err)?;
        metrics = metrics.child(
            panel()
                .w(154.)
                .child(note(name))
                .child(live(move || {
                    values.with(|v| format!("{:.1} {unit}", v.last().copied().unwrap_or(base)))
                }))
                .child(
                    Sparkline::reactive(values)
                        .kind(kind)
                        .label(name)
                        .size(Size::new(104., 32.))
                        .color_slot(i)
                        .appearance(s.appearance_mode)
                        .view(),
                ),
        );
    }
    let mut links = wall(10.);
    for i in 1..8 {
        let route = Page::Extension(i);
        let name = l.page_title(route);
        let model = s.clone();
        links = links.child(action(
            panel()
                .w(270.)
                .child(row(0.).child(badge(
                    [
                        "",
                        "extra-canvas",
                        "extra-charts",
                        "extra-charts",
                        "extra-graph",
                        "extra-graph",
                        "extra-devtools",
                        "extra-devtools",
                    ][i],
                )))
                .child(heading(name)),
            name,
            move || model.go(route),
        ));
    }
    let features = note(l.tr(
        "Enable the full suite with extra, or choose the individual Cargo features above.",
        "启用 extra 使用整套扩展，或按上方标注选择单项 Cargo 特性。",
    ));
    Ok(col(16.)
        .child(metrics)
        .child(links)
        .child(features)
        .child(code(s, l, STARTER)))
}

const STARTER: &str = r#"# Cargo.toml
oxiview = { workspace = true, features = ["extra"] }

// Rust
use oxiview::{signal, extra::{InteractiveCanvas, Viewport2D}};
let camera = signal(Viewport2D::default())?;
let canvas = InteractiveCanvas::new(camera).view();"#;
