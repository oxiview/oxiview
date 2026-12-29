//! Native launcher and window-free review commands for the design portal.
use oxiview_ui_design::{Result, exercise, native_smoke, render, render_catalog};
use std::path::Path;
const USAGE: &str = "Usage: oxiview-ui-design [--headless | --native-smoke | --render <directory> [--catalog] | --help]";
#[expect(clippy::print_stdout, reason = "the CLI prints its requested usage")]
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => oxiview_ui_design::native(),
        (Some(a), None, None) if a == "--headless" => exercise(),
        (Some(a), None, None) if a == "--native-smoke" => native_smoke(),
        (Some(a), Some(path), None) if a == "--render" => render(Path::new(&path)),
        (Some(a), Some(path), Some(flag))
            if a == "--render" && flag == "--catalog" && args.next().is_none() =>
        {
            render_catalog(Path::new(&path))
        }
        (Some(a), None, None) if a == "--help" || a == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
