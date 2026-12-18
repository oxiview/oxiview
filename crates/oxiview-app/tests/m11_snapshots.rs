//! CPU pixel snapshots of the M11 highlight overlay and Inspector panes.

#![cfg(feature = "devtools")]

use oxiview_base::{CornerRadii, PixelSize, Size};
use oxiview_core::{
    InspectHighlight, InspectOptions, NodeId, NodeSemantics, SemanticRole, TextStyle, UiTree,
    linear_text_style, node, text,
};
use oxiview_devtools::inspector::{InspectorSnapshot, InspectorTab, InspectorView};
use oxiview_platform::WindowId;
use oxiview_reactive::{
    Scope, effect, flush, graph_snapshot, memo, set_trigger_trace, signal, take_trigger_trace,
};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_style::{
    Alignment, AppearanceMode, ContentAlignment, Display, Edges, FlexDirection, LayoutPatch,
    Length, StylePatch,
    linear::{LinearPalette, TypeRole},
};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness};
use std::{cell::RefCell, path::Path, rc::Rc};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const HIGHLIGHT_SIZE: Size = Size::new(480.0, 300.0);
const INSPECTOR_SIZE: Size = Size::new(960.0, 640.0);

fn render_cpu(tree: &mut UiTree, size: Size) -> Result<RgbaImage> {
    tree.flush_updates(size, |_, _, _| {})?;
    let frame = tree.paint(size, 1.0)?;
    let pixels = PixelSize {
        width: size.width().round() as u32,
        height: size.height().round() as u32,
    };
    let rendered = CpuRenderer.render(&frame.scene, frame.root, pixels)?;
    Ok(RgbaImage::new(
        rendered.width(),
        rendered.height(),
        rendered.pixels().to_vec(),
    )?)
}

fn assert_snapshot(name: &str, image: &RgbaImage) -> Result {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot(name, image, &CompareOptions::default())?;
    Ok(())
}

fn mount_toolbar(tree: &mut UiTree, shell: NodeId, palette: LinearPalette) -> Result {
    let toolbar = tree.mount(
        shell,
        node()
            .debug_name("Toolbar")
            .semantics(NodeSemantics::new(SemanticRole::Toolbar, "Header Toolbar"))
            .style_patch(StylePatch {
                background: Some(palette.elevated),
                border_color: Some(palette.border_subtle),
                layout: LayoutPatch {
                    display: Some(Display::Flex),
                    flex_direction: Some(FlexDirection::Row),
                    align_items: Some(Alignment::Center),
                    justify_content: Some(ContentAlignment::SpaceBetween),
                    height: Some(Length::Points(44.0)),
                    padding: Some(Edges::symmetric(Length::Points(16.0), Length::Points(0.0))),
                    border_width: Some(Edges {
                        top: 0.0,
                        right: 0.0,
                        bottom: 1.0,
                        left: 0.0,
                    }),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    tree.mount(
        toolbar,
        text(
            "Release Readiness",
            linear_text_style(TypeRole::TitleSm, palette.text_primary),
        )
        .debug_name("Title"),
    )?;
    tree.mount(
        toolbar,
        text(
            "3 active tasks",
            linear_text_style(TypeRole::CaptionXs, palette.text_secondary),
        )
        .debug_name("HeaderMeta"),
    )?;
    Ok(())
}

fn mount_primary_card(
    tree: &mut UiTree,
    content: NodeId,
    palette: LinearPalette,
) -> Result<NodeId> {
    let card = tree.mount(
        content,
        node()
            .debug_name("PrimaryCard")
            .semantics(NodeSemantics::new(SemanticRole::Group, "Primary Card"))
            .style_patch(StylePatch {
                background: Some(palette.elevated),
                border_color: Some(palette.border_subtle),
                border_radii: Some(CornerRadii::uniform(8.0)),
                layout: LayoutPatch {
                    display: Some(Display::Flex),
                    flex_direction: Some(FlexDirection::Column),
                    width: Some(Length::Points(280.0)),
                    margin: Some(Edges::all(Length::Points(16.0))),
                    padding: Some(Edges::all(Length::Points(14.0))),
                    border_width: Some(Edges::all(2.0)),
                    row_gap: Some(Length::Points(8.0)),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;
    tree.mount(
        card,
        text(
            "Inspector Highlight Target",
            linear_text_style(TypeRole::TitleSm, palette.text_primary),
        )
        .debug_name("CardTitle"),
    )?;
    tree.mount(
        card,
        text(
            "Margin, border, padding, and content bands render over the committed box.",
            TextStyle {
                font_size: 13.0,
                color: palette.text_secondary,
                ..TextStyle::default()
            },
        )
        .debug_name("CardBody"),
    )?;
    let pill = tree.mount(
        card,
        node().debug_name("StatusBadge").style_patch(StylePatch {
            background: Some(palette.accent_container),
            border_color: Some(palette.accent),
            border_radii: Some(CornerRadii::uniform(4.0)),
            layout: LayoutPatch {
                display: Some(Display::Flex),
                align_self: Some(Some(Alignment::Start)),
                padding: Some(Edges::symmetric(Length::Points(8.0), Length::Points(3.0))),
                border_width: Some(Edges::all(1.0)),
                ..Default::default()
            },
            ..Default::default()
        }),
    )?;
    tree.mount(
        pill,
        text(
            "Inspecting",
            linear_text_style(TypeRole::CaptionXs, palette.accent),
        )
        .debug_name("StatusText"),
    )?;
    Ok(card)
}

fn build_sample_target_tree() -> Result<(UiTree, NodeId)> {
    let mut tree = UiTree::new()?;
    let palette = LinearPalette::light();
    let root = tree.root();

    let shell = tree.mount(
        root,
        node()
            .debug_name("AppShell")
            .semantics(NodeSemantics::new(SemanticRole::Region, "Workspace Shell"))
            .style_patch(StylePatch {
                background: Some(palette.canvas),
                layout: LayoutPatch {
                    display: Some(Display::Flex),
                    flex_direction: Some(FlexDirection::Column),
                    width: Some(Length::Points(HIGHLIGHT_SIZE.width())),
                    height: Some(Length::Points(HIGHLIGHT_SIZE.height())),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )?;

    mount_toolbar(&mut tree, shell, palette)?;

    let content = tree.mount(
        shell,
        node().debug_name("ContentArea").style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(Display::Flex),
                flex_direction: Some(FlexDirection::Column),
                padding: Some(Edges::all(Length::Points(16.0))),
                flex_grow: Some(1.0),
                ..Default::default()
            },
            ..Default::default()
        }),
    )?;
    let card = mount_primary_card(&mut tree, content, palette)?;

    tree.flush_updates(HIGHLIGHT_SIZE, |_, _, _| {})?;
    tree.layout(HIGHLIGHT_SIZE)?;
    Ok((tree, card))
}

fn build_inspector_snapshot() -> Result<InspectorSnapshot> {
    let (target, card) = build_sample_target_tree()?;
    let ui = target.inspect(InspectOptions::default());

    let mut snapshot = InspectorSnapshot::empty(WindowId::new(1));
    snapshot.ui = ui;
    snapshot.selected_node = Some(card);
    Ok(snapshot)
}

fn build_signals_snapshot() -> Result<InspectorSnapshot> {
    let scope = Scope::new()?;
    let mut snapshot = build_inspector_snapshot()?;

    set_trigger_trace(Some(64))?;
    let (graph, trace) = scope.run(|| {
        let tasks = signal(vec!["Ship Inspector", "Verify Snapshots", "Export Trace"])?;
        tasks.set_label("tasks")?;
        let filter_query = signal(String::from("Inspector"))?;
        filter_query.set_label("filter_query")?;
        let completed = signal(1_usize)?;
        completed.set_label("completed")?;

        let filtered_count = memo(move || {
            let list = tasks.get()?;
            let query = filter_query.get()?;
            Ok(list.iter().filter(|item| item.contains(&query)).count())
        })?;
        filtered_count.set_label("filtered_count")?;

        let summary_ratio = memo(move || {
            let total = tasks.get()?.len().max(1);
            let done = completed.get()?;
            Ok((done * 100) / total)
        })?;
        summary_ratio.set_label("summary_ratio")?;

        let summary_sink = Rc::new(RefCell::new(String::new()));
        let sink_clone = Rc::clone(&summary_sink);
        let summary_effect = effect(move || {
            let matches = filtered_count.get()?;
            let pct = summary_ratio.get()?;
            *sink_clone.borrow_mut() = format!("{matches} matching · {pct}%");
            Ok(())
        })?;
        summary_effect.set_label("board_summary_effect")?;

        completed.set(2)?;
        filter_query.set(String::from("Trace"))?;
        flush()?;

        Ok((graph_snapshot()?, take_trigger_trace()?))
    })?;
    set_trigger_trace(None)?;
    drop(scope);

    snapshot.graph = graph;
    snapshot.trigger_trace = trace;
    snapshot.trigger_trace_capacity = Some(64);
    Ok(snapshot)
}

fn render_inspector(
    snapshot: InspectorSnapshot,
    tab: InspectorTab,
    mode: AppearanceMode,
) -> Result<RgbaImage> {
    let mut tree = UiTree::new()?;
    let snap_sig = signal(snapshot)?;
    let tab_sig = signal(tab)?;
    let appearance_sig = signal(mode)?;
    let view = InspectorView::new(snap_sig)
        .active_tab(tab_sig)
        .appearance(appearance_sig)
        .view();
    let root = tree.root();
    tree.mount(root, view)?;
    tree.set_appearance_mode(mode)?;
    render_cpu(&mut tree, INSPECTOR_SIZE)
}

#[test]
fn m11_inspector_highlight() -> Result {
    let (mut tree, card) = build_sample_target_tree()?;
    tree.set_inspector_highlight(Some(InspectHighlight::new(card)));
    let image = render_cpu(&mut tree, HIGHLIGHT_SIZE)?;
    assert_snapshot("m11-inspector-highlight", &image)
}

#[test]
fn m11_inspector_elements_light() -> Result {
    let snapshot = build_inspector_snapshot()?;
    let image = render_inspector(snapshot, InspectorTab::Elements, AppearanceMode::Light)?;
    assert_snapshot("m11-inspector-elements-light", &image)
}

#[test]
fn m11_inspector_elements_dark() -> Result {
    let snapshot = build_inspector_snapshot()?;
    let image = render_inspector(snapshot, InspectorTab::Elements, AppearanceMode::Dark)?;
    assert_snapshot("m11-inspector-elements-dark", &image)
}

#[test]
fn m11_inspector_signals() -> Result {
    let snapshot = build_signals_snapshot()?;
    let image = render_inspector(snapshot, InspectorTab::Signals, AppearanceMode::Light)?;
    assert_snapshot("m11-inspector-signals", &image)
}
