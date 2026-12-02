//! Offscreen Linear Precision proofs, audited on every workspace test run.
#[path = "golden_matrix/buttons.rs"]
mod buttons;
#[path = "golden_matrix/canvas.rs"]
mod canvas;
#[path = "golden_matrix/controls.rs"]
mod controls;
#[path = "golden_matrix/overlays.rs"]
mod overlays;

use canvas::{Canvas, Result};
use oxiview::style::AppearanceMode;
use std::{fs, path::Path};

#[test]
fn light_widget_golden_matrix() -> Result {
    proof(AppearanceMode::Light, "light")
}

#[test]
fn dark_widget_golden_matrix() -> Result {
    proof(AppearanceMode::Dark, "dark")
}

fn proof(mode: AppearanceMode, name: &str) -> Result {
    let mut sheet = Canvas::new(mode, 1256, 1060)?;
    sheet.caption(28, 13, 580, &format!("Standard controls / {mode:?}"))?;
    buttons::mount(&mut sheet)?;
    controls::toggles(&mut sheet)?;
    controls::fields(&mut sheet)?;
    controls::choices(&mut sheet)?;
    controls::icons_and_panes(&mut sheet)?;
    controls::meters(&mut sheet)?;
    overlays::mount(&mut sheet)?;
    let pixels = sheet.render()?;
    controls::audit(&sheet, &pixels)?;
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-review");
    fs::create_dir_all(&output)?;
    oxiview_testing::RgbaImage::new(pixels.width(), pixels.height(), pixels.pixels().to_vec())?
        .write_png(&output.join(format!("widget-golden-matrix-{name}.png")))?;
    Ok(())
}
