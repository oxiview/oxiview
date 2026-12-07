//! Deterministic integration coverage using the font-isolated CPU window.

use crate::{
    Result,
    replay::{self, Journey},
};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness};
use std::path::Path;

fn compare(journey: Journey, name: &str) -> Result<()> {
    let pixels = replay::capture(journey)?;
    let image = RgbaImage::new(pixels.width(), pixels.height(), pixels.pixels().to_vec())?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &root.join("../..").canonicalize()?,
        root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot(name, &image, &CompareOptions::default())?;
    Ok(())
}
#[test]
fn m10_windowed_3d_viewport() -> Result<()> {
    compare(Journey::Viewport, "m10-windowed-3d-viewport")
}
#[test]
fn m10_game_underlay_hud() -> Result<()> {
    compare(Journey::Game, "m10-game-underlay-hud")
}
#[test]
fn mode_transitions_and_idle() -> Result<()> {
    replay::run()
}
