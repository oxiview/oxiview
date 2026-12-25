//! Native launcher and window-free verification commands for the Luminous Precision showcase.

use luminous_precision::{Result, exercise, render};
use std::path::Path;

const USAGE: &str = "Usage: luminous-precision [--headless | --render <directory> | --help]";

#[expect(clippy::print_stdout, reason = "the CLI prints its requested usage")]
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => luminous_precision::native(),
        (Some(arg), None, None) if arg == "--headless" => exercise(),
        (Some(arg), Some(path), None) if arg == "--render" => render(Path::new(&path)),
        (Some(arg), None, None) if arg == "--help" || arg == "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
