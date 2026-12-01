//! Native log viewer executable.

#[expect(
    clippy::print_stderr,
    reason = "this demo reports diagnostics and results to the terminal"
)]
fn main() -> std::process::ExitCode {
    match log_viewer_oxi::run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("log-viewer-oxi: {error}");
            std::process::ExitCode::from(2)
        }
    }
}
