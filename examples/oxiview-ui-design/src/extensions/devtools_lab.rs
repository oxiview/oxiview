//! Patch inspection and hierarchical timing for a native window turn.
use super::*;
use oxiview::TextField;
use oxiview::extra::*;

fn patch_document(theme: bool) -> DiffDocument {
    let (file, old, new) = if theme {
        let old = "[rules.card]\nbackground = \"@base\"\nborder_radii = 6\n\n[rules.header]\nbackground = \"@elevated\"\n\n[rules.field]\nborder_color = \"@border_subtle\"";
        (
            "theme.toml",
            old,
            old.replace("@base", "@elevated")
                .replace("@border_subtle", "@focus_ring"),
        )
    } else {
        let old = "fn render(frame: Frame) {\n    layout(frame);\n    let clip = viewport();\n    encode(clip);\n    flush();\n    submit();\n    present();\n    trace(frame);\n}";
        (
            "pipeline.rs",
            old,
            old.replace("layout(frame)", "layout_dirty(frame)")
                .replace("trace(frame)", "record_frame(frame)"),
        )
    };
    DiffDocument::from_texts_with_context(file, old, file, &new, 1)
}
pub(super) fn diff(l: Locale) -> Ui {
    let preset = state(false)?;
    let mode = state(DiffLayoutMode::Unified)?;
    let selector = choice(
        l.tr("Patch", "补丁"),
        preset,
        [
            (false, l.tr("Renderer Pipeline Patch", "渲染流水线补丁")),
            (true, l.tr("Theme Token Update", "主题更新")),
        ],
        398.,
    )?;
    let body = changing(
        move || preset.get(),
        move |theme| {
            let doc = patch_document(theme);
            let count = doc.hunk_count();
            let hunk = state(0usize)?;
            let toolbar = wall(8.)
                .child(choice(
                    l.tr("Diff layout", "差异布局"),
                    mode,
                    [
                        (DiffLayoutMode::Unified, l.tr("Unified", "统一")),
                        (DiffLayoutMode::Split, l.tr("Split", "并排")),
                    ],
                    168.,
                )?)
                .child(button(l.tr("Prev Hunk", "上一处"), move || {
                    let _ = hunk.update(|i| *i = i.saturating_sub(1));
                }))
                .child(button(l.tr("Next Hunk", "下一处"), move || {
                    let _ = hunk.update(|i| *i = (*i + 1).min(count.saturating_sub(1)));
                }))
                .child(live(move || Ok(format!("{} / {count}", hunk.get()? + 1))));
            Ok(col(10.).child(toolbar).child(host(
                DiffView::new(doc)
                    .mode(mode)
                    .active_hunk(hunk)
                    .show_header(false)
                    .collapsible_folds(true)
                    .view(),
                384.,
            )))
        },
    );
    Ok(col(8.).child(wall(8.).child(selector)).child(body))
}
pub(super) fn flame(s: &Studio, l: Locale) -> Ui {
    let query = state(String::new())?;
    let focus = state(None)?;
    let direction = state(FlameLayout::IcicleTopDown)?;
    let spans = [
        ("frame", "window.turn", 0, 0., 8120.),
        ("input", "input.dispatch", 1, 0., 740.),
        ("layout", "layout", 1, 740., 2180.),
        ("style", "layout.style", 2, 740., 870.),
        ("taffy", "layout.taffy", 2, 1610., 1310.),
        ("render", "render", 1, 2920., 4640.),
        ("glyph", "render.glyph", 2, 2920., 1920.),
        ("shape", "glyph.shape", 3, 2920., 1280.),
        ("encode", "render.encode", 2, 4840., 2720.),
        ("present", "present", 1, 7560., 560.),
    ]
    .map(|(id, name, depth, start_us, duration_us)| FlameSpan {
        id: id.into(),
        label: name.into(),
        category: id.into(),
        depth,
        start_us,
        duration_us,
        self_us: None,
        detail: None,
    });
    let trace = FlameTrace::new(spans.to_vec()).map_err(err)?;
    let toolbar = wall(8.)
        .child(
            TextField::default()
                .with_placeholder("render / layout / glyph")
                .bound_view(
                    l.tr("Search spans", "搜索区间"),
                    font(TypeRole::BodySm),
                    query,
                )
                .w(192.),
        )
        .child(choice(
            l.tr("Stack direction", "堆栈方向"),
            direction,
            [
                (FlameLayout::IcicleTopDown, l.tr("Icicle", "冰柱")),
                (FlameLayout::FlameBottomUp, l.tr("Flame", "火焰")),
            ],
            160.,
        )?)
        .child(button(l.tr("Reset Zoom", "重置缩放"), move || {
            let _ = focus.set(None);
        }));
    Ok(col(10.).child(toolbar).child(host(
        Flamegraph::new(trace)
            .appearance(s.appearance_mode)
            .focused_span(focus)
            .layout_direction(direction)
            .search_query(query)
            .show_toolbar(false)
            .row_height(40.)
            .view(),
        344.,
    )))
}
