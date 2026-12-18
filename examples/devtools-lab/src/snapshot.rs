//! CPU pixel snapshot of the initial DevTools Lab task board.

use crate::{Result, host::WINDOW_SIZE, model::BoardState, view::build_board_view};
use oxiview::{
    UiTree,
    headless::{PixelSize, render_headless_scene},
    style::AppearanceMode,
};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness};
use std::path::Path;

#[test]
fn m11_devtools_lab_board() -> Result<()> {
    let mut tree = UiTree::new()?;
    let state = BoardState::new()?;
    let root = tree.root();
    tree.mount(root, build_board_view(state))?;
    tree.set_appearance_mode(AppearanceMode::Light)?;
    tree.flush_updates(WINDOW_SIZE, |_, _, _| {})?;

    let frame = tree.paint(WINDOW_SIZE, 1.0)?;
    let width = WINDOW_SIZE.width().round() as u32;
    let height = WINDOW_SIZE.height().round() as u32;
    let rendered = render_headless_scene(&frame, PixelSize { width, height })?;
    let image = RgbaImage::new(
        rendered.width(),
        rendered.height(),
        rendered.pixels().to_vec(),
    )?;

    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot("m11-devtools-lab-board", &image, &CompareOptions::default())?;
    Ok(())
}
