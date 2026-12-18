# oxiview

oxiview is a native desktop UI framework written in Rust. It draws a retained UI tree with a GPU renderer for native windows and a deterministic CPU renderer for headless applications. This `0.0.1-alpha.3` preview runs on macOS 14+ with AppKit and Metal. Headless applications run on macOS, Windows and Linux. Native Windows and Linux backends are planned.

The framework includes fine-grained reactive signals, keyed lists, incremental Flex and Grid layout, text editing with IME support, interruptible animation, multiple windows and native desktop services. The Linear Precision controls support light and dark appearances, keyboard navigation and Reduce Motion. Application views can use Rust Builders or optional precompiled `.oxi` files.

## Installation

Use Rust 1.100.1 stable and edition 2024.

```toml
[dependencies]
oxiview = "=0.0.1-alpha.3"
```

| Cargo feature | What it enables |
| --- | --- |
| `devtools` | The in-process Inspector, signal graph, frame profiling, Chrome trace export, event recording and headless replay |
| `hot-patch` | Rust view remounts with host state preservation through Subsecond and Dioxus CLI 0.7.10 |
| `extra` | Optional controls including the interactive canvas, charts, graphs, diff viewer and flamegraph |
| `gpu` | Shared GPU device access, external textures and independent surface rendering |

For example, enable `features = ["devtools", "hot-patch"]` on the dependency to run the [DevTools Lab workflow](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.3/examples/devtools-lab/README.md). The `extra-devtools` feature includes the standalone diff and flamegraph widgets. Enable `devtools` separately for the Inspector window.

Install the matching language server for `.oxi` files with `cargo install --locked oxiview-lsp --version 0.0.1-alpha.3`.

## A native window

This example runs on macOS. Editing the text field updates the greeting through a signal binding.

```rust
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, Size, TextField, WindowAttributes, node, run_view, signal, text};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let attrs = WindowAttributes {
        title: "Hello oxiview".into(),
        logical_size: Size::new(480.0, 260.0),
        resize_timeout: Duration::from_millis(250),
    };
    run_view(attrs, |_ctx, _tree| {
        let name = signal(String::from("Rustacean"))
            .map_err(|error| oxiview::window::Error::Application(error.to_string()))?;
        let palette = LinearPalette::light();
        let body = linear_text_style(TypeRole::BodyMd, palette.text_primary);
        let label = linear_text_style(TypeRole::LabelLg, palette.text_primary);
        let input = TextField::new("Rustacean")
            .with_placeholder("Workspace name")
            .bound_view("Workspace name", body.clone(), name);
        let greeting = text("", body)
            .bind_text(move || Ok(format!("Hello, {}!", name.get()?)));
        let reset = Button::default().primary_view("Reset", label, move || {
            let _ = name.set("Rustacean".into());
        });
        Ok(node()
            .style_patch(StylePatch::layout(
                LayoutPatch::column(Points(12.0)).padding(Edges::all(Points(24.0))),
            ))
            .children([input, greeting, reset]))
    })?;
    Ok(())
}
```

## Resources

- [Examples and source](https://github.com/oxiview/oxiview/tree/release/0.0.1-alpha.3/examples)
- [Release notes](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.3/CHANGELOG.md)
- [Architecture](https://github.com/oxiview/oxiview/blob/release/0.0.1-alpha.3/docs/architecture.md)
- [Roadmap](https://github.com/oxiview/oxiview/blob/main/docs/roadmap.md)
