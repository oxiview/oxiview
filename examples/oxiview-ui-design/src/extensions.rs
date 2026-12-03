//! Bounded native surfaces and shared controls for the 2D Lab.
mod canvas_lab;
mod charts_lab;
mod dag_lab;
mod devtools_lab;
mod node_editor_lab;
mod overview;
mod timeseries;

use crate::{app::Studio, catalog::Page, highlight, i18n::Locale, ui::*};
use oxiview::style::{LayoutPatch, Length, Overflow, StylePatch};
use oxiview::{SegmentOption, Segmented, Signal, View};

pub(crate) fn page(s: &Studio, i: usize, l: Locale) -> Ui {
    let (summary, body) = match i {
        0 => (
            l.tr(
                "Native 2D extensions for the retained view tree.",
                "为保留模式视图树构建的原生二维扩展。",
            ),
            overview::page(s, l)?,
        ),
        1 => (
            l.tr(
                "Scroll to zoom, drag to pan, or hold Shift to select a region.",
                "滚动缩放，拖动画布平移，按住 Shift 框选区域。",
            ),
            canvas_lab::page(s, l)?,
        ),
        2 => (
            l.tr(
                "Inspect frame time and memory at the same sample.",
                "在同一采样点检查帧耗时和内存。",
            ),
            timeseries::page(s, l)?,
        ),
        3 => (
            l.tr(
                "Compare workloads, brush a cluster, or inspect a slice.",
                "比较工作负载，框选点簇或点击扇区。",
            ),
            charts_lab::page(s, l)?,
        ),
        4 => (
            l.tr(
                "Select a pipeline stage to trace its dependencies.",
                "选择流水线阶段以追踪依赖关系。",
            ),
            dag_lab::page(s, l)?,
        ),
        5 => (
            l.tr(
                "Drag a header to move a node. Connect an output to a compatible input.",
                "拖动标题移动节点，将输出端连接到兼容的输入端。",
            ),
            node_editor_lab::page(s, l)?,
        ),
        6 => (
            l.tr(
                "Compare revisions and expand the surrounding context.",
                "对比版本并展开上下文。",
            ),
            devtools_lab::diff(l)?,
        ),
        _ => (
            l.tr(
                "Inspect the inclusive and exclusive cost of a 120 Hz frame.",
                "检查 120 Hz 帧内各阶段的总耗时和自身耗时。",
            ),
            devtools_lab::flame(s, l)?,
        ),
    };
    Ok(col(16.)
        .child(title(l.page_title(Page::Extension(i)), summary))
        .child(body))
}

fn host(view: View, height: f64) -> View {
    col(0.)
        .h(height)
        .border()
        .theme_type("panel")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                position: Some(oxiview::style::Position::Relative),
                ..Default::default()
            },
            overflow: Some(Overflow::Clip),
            ..Default::default()
        })
        .child(view.grow())
}
fn choice<T: Clone + PartialEq + 'static, const N: usize>(
    name: &str,
    value: Signal<T>,
    options: [(T, &str); N],
    width: f64,
) -> Ui {
    Ok(Segmented::from_options(
        value,
        options
            .into_iter()
            .map(|(v, n)| SegmentOption::new(v, n))
            .collect(),
    )
    .selection_view(name, font(TypeRole::LabelSm))?
    .w(width))
}
fn code(s: &Studio, l: Locale, source: &'static str) -> View {
    let studio = s.clone();
    let theme = s.appearance;
    panel()
        .child(wall(8.).child(badge("Rust / Cargo")).child(button(
            l.tr("Copy Code", "复制代码"),
            move || {
                studio.copy(source, l.tr("Code copied", "代码已复制"));
            },
        )))
        .child(changing(
            move || theme.get(),
            move |mode| Ok(highlight::code_block(source, "Code", mode == 1)),
        ))
}

fn routing(curve: Signal<oxiview::extra::EdgeCurve>, l: Locale) -> Ui {
    choice(
        l.tr("Edge curve", "连线"),
        curve,
        [
            (oxiview::extra::EdgeCurve::Bezier, l.tr("Bezier", "贝塞尔")),
            (
                oxiview::extra::EdgeCurve::Orthogonal,
                l.tr("Orthogonal", "正交"),
            ),
        ],
        208.,
    )
}
