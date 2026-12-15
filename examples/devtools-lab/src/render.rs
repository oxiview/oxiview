//! Window-free CPU PNG export for DevTools Lab task-board and Inspector review views.

use crate::{
    Result,
    host::{WINDOW_SIZE, build_managed_window},
};
use oxiview::{
    ManagedWindow, Size, UiTree, WindowHost,
    desktop::{PhysicalSize, WindowId},
    devtools::inspector::{InspectorSnapshot, InspectorTab, InspectorView},
    headless::{PixelSize, render_headless_scene},
    input::InspectOptions,
    reactive::{graph_snapshot, signal},
    style::AppearanceMode,
    window::{Application, FrameKind, FrameTiming},
};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::Path,
    time::Duration,
};

const INSPECTOR_SIZE: Size = Size::new(960.0, 640.0);
const FRAME_STEP: Duration = Duration::from_millis(16);

struct StaticHost;

impl WindowHost for StaticHost {}

/// Renders CPU review PNGs of the task board (Light/Dark) and Inspector views into `dir`.
#[expect(
    clippy::print_stdout,
    reason = "render CLI prints exported PNG paths to stdout"
)]
pub(crate) fn export_pngs(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;

    let mut board = build_managed_window(None)?;
    let (ui_snapshot, reactive_graph) = {
        let tree = board.tree_mut();
        tree.flush_updates(WINDOW_SIZE, |_, _, _| {})?;
        tree.layout(WINDOW_SIZE)?;
        let ui = tree.inspect(InspectOptions::default());
        let graph = graph_snapshot().ok();
        (ui, graph)
    };

    for (mode, file_name) in [
        (AppearanceMode::Light, "board-light.png"),
        (AppearanceMode::Dark, "board-dark.png"),
    ] {
        board.tree_mut().set_appearance_mode(mode)?;
        board.tree_mut().flush_updates(WINDOW_SIZE, |_, _, _| {})?;
        let path = dir.join(file_name);
        rasterize_window(&mut board, WINDOW_SIZE, &path)?;
        println!("{}", path.display());
    }

    let mut snapshot = InspectorSnapshot::empty(WindowId::new(1));
    snapshot.ui = ui_snapshot;
    if let Some(graph) = reactive_graph {
        snapshot.graph = graph;
    }

    for (tab, mode, file_name) in [
        (
            InspectorTab::Elements,
            AppearanceMode::Light,
            "inspector-elements-light.png",
        ),
        (
            InspectorTab::Elements,
            AppearanceMode::Dark,
            "inspector-elements-dark.png",
        ),
        (
            InspectorTab::Signals,
            AppearanceMode::Light,
            "inspector-signals-light.png",
        ),
    ] {
        let mut inspector = build_inspector_window(snapshot.clone(), tab, mode)?;
        let path = dir.join(file_name);
        rasterize_window(&mut inspector, INSPECTOR_SIZE, &path)?;
        println!("{}", path.display());
    }

    Ok(())
}

fn build_inspector_window(
    snapshot: InspectorSnapshot,
    tab: InspectorTab,
    mode: AppearanceMode,
) -> Result<ManagedWindow<StaticHost>> {
    let mut tree = UiTree::new()?;
    let snap_sig = signal(snapshot)?;
    let tab_sig = signal(tab)?;
    let view = InspectorView::new(snap_sig).active_tab(tab_sig).view();
    let root = tree.root();
    tree.mount(root, view)?;
    tree.set_appearance_mode(mode)?;
    tree.flush_updates(INSPECTOR_SIZE, |_, _, _| {})?;
    Ok(ManagedWindow::new(tree, INSPECTOR_SIZE, StaticHost))
}

fn rasterize_window<H: WindowHost>(
    window: &mut ManagedWindow<H>,
    size: Size,
    path: &Path,
) -> Result<()> {
    let width = size.width().round() as u32;
    let height = size.height().round() as u32;
    let timing = FrameTiming {
        predicted_presentation_timestamp: FRAME_STEP,
        refresh_interval: FRAME_STEP,
        kind: FrameKind::Vsync,
    };
    let scene = window.paint(timing, PhysicalSize { width, height }, 1.0)?;
    let image = render_headless_scene(&scene, PixelSize { width, height })?;

    let output = BufWriter::new(File::create(path)?);
    let mut encoder = png::Encoder::new(output, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(image.pixels())?;
    writer.finish()?;
    Ok(())
}
