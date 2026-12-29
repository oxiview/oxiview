//! Desktop entry point for Widget Gallery.

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    widget_gallery::run()
}
