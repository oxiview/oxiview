//! Category comparison, scatter brushing and composition.
use super::*;
use oxiview::extra::*;

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let categories = [
        l.tr("Layout", "布局"),
        l.tr("Glyphs", "字形"),
        l.tr("Encode", "编码"),
        l.tr("Present", "呈现"),
    ];
    let mode = state(BarMode::Grouped)?;
    let selected = state(None::<usize>)?;
    let appearance = s.appearance_mode;
    let bar = BarChart::new(
        categories.map(str::to_owned).to_vec(),
        vec![
            BarSeries::new("cpu", "CPU", vec![2.4, 3.6, 2.1, 1.1]),
            BarSeries::new("gpu", "GPU", vec![1.2, 1.6, 0.8, 1.4]),
        ],
    )
    .label(l.tr("Stage durations", "阶段耗时"))
    .reactive_mode(mode)
    .selected_category(selected)
    .appearance(appearance);
    let pie = state(false)?;
    let slice = state(None::<usize>)?;
    let shares = [36., 29., 22., 13.];
    let donut = changing(
        move || pie.get(),
        move |solid| {
            Ok(host(
                DonutChart::new(
                    categories
                        .iter()
                        .zip(shares)
                        .enumerate()
                        .map(|(i, (n, v))| DonutSlice::new(i.to_string(), *n, v))
                        .collect(),
                )
                .center_title("100%")
                .selected_slice(slice)
                .appearance(appearance)
                .inner_radius_ratio(if solid { 0. } else { 0.62 })
                .view(),
                254.,
            ))
        },
    );
    Ok(col(12.)
        .child(
            wall(12.)
                .child(choice(
                    l.tr("Bar mode", "柱图模式"),
                    mode,
                    [
                        (BarMode::Grouped, l.tr("Grouped", "分组")),
                        (BarMode::Stacked, l.tr("Stacked", "堆叠")),
                    ],
                    190.,
                )?)
                .child(live(move || {
                    Ok(selected
                        .get()?
                        .map_or(l.tr("Select a stage", "选择阶段"), |i| categories[i])
                        .into())
                })),
        )
        .child(host(bar.view(), 244.))
        .child(
            wall(12.)
                .child(
                    chart_column()
                        .child(heading(l.tr("Batch latency", "批次延迟")))
                        .child(host(
                            ScatterChart::new(clusters(l)).appearance(appearance).view(),
                            280.,
                        )),
                )
                .child(
                    chart_column()
                        .child(choice(
                            l.tr("Slice style", "扇区样式"),
                            pie,
                            [(false, l.tr("Donut", "环图")), (true, l.tr("Pie", "饼图"))],
                            156.,
                        )?)
                        .child(donut)
                        .child(live(move || {
                            Ok(slice.get()?.map_or_else(
                                || l.tr("Select a slice", "选择扇区").into(),
                                |i| format!("{}  {}%", categories[i], shares[i]),
                            ))
                        })),
                ),
        ))
}

fn clusters(l: Locale) -> Vec<ScatterSeries> {
    (0..3)
        .map(|i| {
            let pts = (0..40)
                .map(|j| {
                    let x = f64::from(i * 28 + j % 14);
                    ScatterPoint::new(
                        x,
                        4. + f64::from(i) * 2. + (f64::from(j) * 1.33).cos() + 0.04 * x,
                    )
                })
                .collect();
            ScatterSeries::new(
                i.to_string(),
                format!("{} {}", l.tr("Batch", "批次"), i + 1),
                pts,
            )
        })
        .collect()
}

fn chart_column() -> View {
    col(8.).grow().style_patch(patch(LayoutPatch {
        flex_basis: Some(px(318.)),
        ..Default::default()
    }))
}
