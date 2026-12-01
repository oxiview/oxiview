//! Native Markdown editor executable.

#[expect(
    clippy::print_stderr,
    reason = "the CLI reports launch failures to the terminal"
)]
fn main() -> std::process::ExitCode {
    match markdown_editor_oxi::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("markdown-editor-oxi: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
