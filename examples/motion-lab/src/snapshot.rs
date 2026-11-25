use crate::{
    Result,
    replay::{self, Scenario},
};
use oxiview_testing::{CompareConfig, RgbaImage, SnapshotHarness};
use std::path::Path;

#[test]
fn m8_motion_midflight() -> Result<()> {
    let output = replay::run(Scenario::Midflight)?;
    let image = output
        .snapshot()?
        .image
        .ok_or("Missing mid-flight CPU frame")?;
    let image = RgbaImage::new(image.width(), image.height(), image.pixels().to_vec())?;
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness = SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?;
    harness.assert_snapshot("m8-motion-midflight", &image, &CompareConfig::default())?;
    Ok(())
}
