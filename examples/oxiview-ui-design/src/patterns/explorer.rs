//! Searchable event table and synchronized record inspector for a native render trace.
use crate::{app::Studio, i18n::Locale, ui::*};
use oxiview::style::StylePatch;
use oxiview::{
    Color, FilterChip, Icon, IconName, IconTone, ScrollArea, Signal, SplitPane, TextField, View,
    node,
};

type Bilingual = (&'static str, &'static str);

const LEVELS: [&str; 4] = ["TRACE", "INFO", "WARN", "ERROR"];
const EVENTS: [(&str, Bilingual, usize, Bilingual); 12] = [
    (
        "window.frame",
        ("Window scheduler", "窗口帧调度器"),
        1,
        (
            "Presented the next frame at the predicted display timestamp.",
            "已在预测显示上屏时间戳完成下一帧渲染与提交。",
        ),
    ),
    (
        "layout.compute",
        ("Layout engine", "布局引擎"),
        0,
        (
            "Resolved fractional grid tracks for the active viewport.",
            "已完成当前活动视口的分段弹性与网格轨道求解。",
        ),
    ),
    (
        "render.acquire",
        ("GPU presenter", "GPU 呈现器"),
        2,
        (
            "Retried the surface acquisition after a drawable became unavailable.",
            "交换链纹理暂时不可用，已自动触发表面重配与重试。",
        ),
    ),
    (
        "text.shape",
        ("Text system", "文本排版引擎"),
        0,
        (
            "Shaped a paragraph using the registered interface family.",
            "已使用注册界面字体族完成多语言段落塑形与缓存。",
        ),
    ),
    (
        "platform.clipboard",
        ("Desktop services", "原生桌面服务"),
        3,
        (
            "The clipboard provider rejected a write while it was busy.",
            "系统剪贴板正忙，本次异步写入请求返回冲突错误。",
        ),
    ),
    (
        "ui.dispatch",
        ("Input router", "事件命中路由"),
        0,
        (
            "Delivered a primary pointer event to the focused control.",
            "已将主指针事件精确派发至命中控件并触发 Action。",
        ),
    ),
    (
        "scene.encode",
        ("Scene encoder", "场景图编码器"),
        1,
        (
            "Encoded the dirty subtree and reused the remaining layers.",
            "仅增量更新脏子树节点，其余保留图层零拷贝复用。",
        ),
    ),
    (
        "reactive.flush",
        ("Signal runtime", "响应式运行时"),
        0,
        (
            "Applied pending view bindings in dependency order.",
            "已按拓扑依赖顺序批量冲刷待定响应式视图绑定。",
        ),
    ),
    (
        "app.theme_reload",
        ("Theme loader", "主题编译器"),
        1,
        (
            "Installed a new theme revision on the window thread.",
            "已在窗口线程原子切换新编译的主题样式版本。",
        ),
    ),
    (
        "layout.scroll_settle",
        ("Viewport", "滚动视口"),
        2,
        (
            "Clamped the scroll offset after the content extent changed.",
            "内容高度收缩后已自动钳制滚动偏移并同步滚动条。",
        ),
    ),
    (
        "render.rasterize",
        ("CPU renderer", "CPU 光栅渲染器"),
        1,
        (
            "Completed the frame using the retained glyph cache.",
            "已复用保留态字形图集完成确定性离屏帧光栅化。",
        ),
    ),
    (
        "window.present",
        ("GPU presenter", "GPU 呈现器"),
        3,
        (
            "Presentation failed after the surface was disconnected.",
            "目标显示器断开连接导致当前帧表面呈现中止。",
        ),
    ),
];

fn ink(level: usize, p: LinearPalette) -> Color {
    [p.text_muted, p.accent, p.warning_border, p.error][level]
}
fn stamp(i: usize) -> String {
    format!("09:41:{:02}.{:03}", i * 3, (i * 71 + 142) % 1000)
}

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let query = state(String::new())?;
    let enabled = [state(true)?, state(true)?, state(true)?, state(true)?];
    let selected = state(Some(0usize))?;
    let ratio = state(0.57)?;
    let search = TextField::default()
        .with_placeholder(l.tr(
            "Search events, sources or messages...",
            "搜索事件名、子系统来源或日志详情...",
        ))
        .with_leading(|| {
            Icon::new(IconName::Search)
                .size(15.)
                .tone(IconTone::Muted)
                .view()
        })
        .bound_view("Search events", font(TypeRole::BodyMd), query);
    let mode = s.appearance;
    let chips = changing(
        move || mode.get(),
        move |dark| {
            let p = LinearPalette::for_dark(dark == 1);
            Ok(
                row(8.).children(LEVELS.iter().enumerate().map(|(i, &name)| {
                    FilterChip::default().bound_view(
                        name,
                        font(TypeRole::LabelSm),
                        Some(ink(i, p)),
                        enabled[i],
                    )
                })),
            )
        },
    );
    let table = event_stream(query, enabled, selected, mode, l);
    let inspector_pane = changing(
        move || Ok((selected.get()?, mode.get()?)),
        move |(i, dark)| Ok(inspector(i, dark == 1, l)),
    );
    let split = SplitPane::horizontal(ratio, table, inspector_pane)
        .default_ratio(0.57)
        .min_first(240.)
        .min_second(185.)
        .view()
        .h(434.);
    let intro = title(
        l.tr("Filterable Data Explorer", "可筛选数据浏览器"),
        l.tr(
            "Filter a captured desktop session and select an event to inspect its source and payload.",
            "组合文本检索与多选级别胶囊过滤诊断轨迹，选中任意行同步检视子系统来源与负载。",
        ),
    );
    let controls = panel().child(search).child(chips);
    Ok(col(18.)
        .child(intro)
        .child(controls)
        .child(col(0.).border().theme_type("panel").child(split)))
}

fn event_stream(
    query: Signal<String>,
    enabled: [Signal<bool>; 4],
    selected: Signal<Option<usize>>,
    mode: Signal<usize>,
    l: Locale,
) -> View {
    changing(
        move || {
            let q = query.get()?.to_lowercase();
            let mut levels = [false; 4];
            for (i, signal) in enabled.iter().enumerate() {
                levels[i] = signal.get()?;
            }
            Ok(EVENTS
                .iter()
                .enumerate()
                .filter_map(
                    |(i, &(name, (src_en, src_zh), level, (body_en, body_zh)))| {
                        (levels[level]
                            && [name, src_en, src_zh, LEVELS[level], body_en, body_zh]
                                .iter()
                                .any(|s| s.to_lowercase().contains(q.trim())))
                        .then_some(i)
                    },
                )
                .collect::<Vec<_>>())
        },
        move |visible| {
            if !selected
                .get()
                .map_err(err)?
                .is_some_and(|i| visible.contains(&i))
            {
                selected.set(visible.first().copied()).map_err(err)?;
            }
            let mut data = col(2.).child(
                row(8.)
                    .pad(8., 10.)
                    .child(
                        label(l.tr("EVENT STREAM", "实时事件流"), TypeRole::CaptionXs)
                            .theme_type("muted")
                            .grow(),
                    )
                    .child(badge(&visible.len().to_string())),
            );
            for i in visible {
                data = data.child(event_row(i, selected, mode));
            }
            ScrollArea::default().vertical("Event stream", data)
        },
    )
    .grow()
}

fn event_row(i: usize, selected: Signal<Option<usize>>, mode: Signal<usize>) -> View {
    let (name, _, level, _) = EVENTS[i];
    let face = changing(
        move || Ok((selected.get()? == Some(i), mode.get()?)),
        move |(active, dark)| {
            Ok(row(8.)
                .pad(0., 8.)
                .h(30.)
                .theme_type(if active { "active" } else { "nav" })
                .child(node().w(5.).h(5.).style_patch(StylePatch {
                    background: Some(ink(level, LinearPalette::for_dark(dark == 1))),
                    border_radii: Some(oxiview::CornerRadii::uniform(3.)),
                    ..Default::default()
                }))
                .child(centered_label(LEVELS[level], TypeRole::CaptionXs).w(38.))
                .child(centered_label(name, TypeRole::BodySm).ellipsis().grow())
                .child(centered_label(&stamp(i), TypeRole::TabularSm).theme_type("secondary")))
        },
    );
    action(face.theme_type("nav"), name, move || {
        let _ = selected.set(Some(i));
    })
}

fn inspector(i: Option<usize>, dark: bool, l: Locale) -> View {
    let Some(i) = i else {
        return note(l.tr(
            "No events match the current filters.",
            "当前筛选条件下暂无匹配事件。",
        ))
        .pad(16., 16.);
    };
    let (name, (src_en, src_zh), level, (body_en, body_zh)) = EVENTS[i];
    let payload = format!("window_id = 1\nsequence  = {:04}", i + 1);
    col(14.)
        .pad(20., 18.)
        .child(
            label(
                l.tr("EVENT INSPECTOR", "事件详情检查器"),
                TypeRole::CaptionXs,
            )
            .theme_type("muted"),
        )
        .child(heading(name))
        .child(
            row(8.)
                .child(badge(LEVELS[level]))
                .child(centered_label(&stamp(i), TypeRole::TabularSm)),
        )
        .child(node().h(1.).theme_type("line"))
        .child(label(l.tr("Source", "所属子系统"), TypeRole::TitleSm))
        .child(note(l.tr(src_en, src_zh)))
        .child(label(l.tr("Message", "事件说明"), TypeRole::TitleSm))
        .child(note(l.tr(body_en, body_zh)))
        .child(label(l.tr("Payload", "结构化负载"), TypeRole::TitleSm))
        .child(crate::highlight::code_block(
            &payload,
            "Event payload",
            dark,
        ))
}
