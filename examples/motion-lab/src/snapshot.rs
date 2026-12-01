use crate::{
    Result,
    replay::{self, Scenario},
};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness};
use std::path::Path;

#[test]
fn m8_motion_midflight() -> Result<()> {
    let image = capture(Scenario::Midflight)?;
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness = SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?;
    harness.assert_snapshot("m8-motion-midflight", &image, &CompareOptions::default())?;
    Ok(())
}

fn capture(scenario: Scenario) -> Result<RgbaImage> {
    let image = replay::run(scenario)?
        .snapshot()?
        .image
        .ok_or("Missing mid-flight CPU frame")?;
    Ok(RgbaImage::new(
        image.width(),
        image.height(),
        image.pixels().to_vec(),
    )?)
}

#[test]
fn motion_lab_repaints_dark_while_motion_is_active() -> Result<()> {
    let image = capture(Scenario::MidflightDark)?;
    let expected = oxiview_style::linear::LinearPalette::dark()
        .canvas
        .to_srgb()
        .map(|channel| (channel * 255.).round() as u8);
    assert_eq!(&image.pixels()[..4], &expected);
    if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
        image.write_png(&Path::new(&path).join("motion-lab-dark.png"))?;
    }
    Ok(())
}
