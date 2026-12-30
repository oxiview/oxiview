# oxiview

oxiview is a native desktop UI framework written in Rust. Version `0.0.1-beta.3` supports macOS 14+ with AppKit and Metal and a Windows x64 preview with Win32, DX12-first wgpu rendering and native CPU fallback. Headless applications run on macOS, Windows and Linux.

The Windows preview was tested on Windows Server 2025 over RDP. On systems without hardware acceleration, WARP can start slowly. Set `OXIVIEW_FORCE_CPU=1` to use the native CPU renderer for ordinary hosted windows. Hardware DX12, Vulkan, Windows 10/11 client editions and interactive IME candidate placement still need validation.

The framework includes fine-grained reactive signals, keyed lists, incremental Flex and Grid layout, text editing with IME support, interruptible animation, multiple windows and native desktop services. The Linear Precision controls support light and dark appearances, keyboard navigation and Reduce Motion. Application views can use Rust Builders or optional precompiled `.oxi` files.

## Gradient rendering in beta 3

Linear, radial and sweep gradients preserve their color on the GPU when only opacity changes. To fade a dark overlay over a photo, give every stop the same RGB values and vary alpha. No extra mask is needed.

## Backdrop blur in beta 2

Choose adaptive Gaussian or Dual Kawase filtering with `oxiview::style::BlurQuality`. The default remains Exact. Use `BackdropGroup` to sample a shared background when panes can blur the same source.

On an Apple M2 Pro with Metal at 1920 × 1200, Adaptive took **0.567 ms for one pane** and **3.260 ms for 16 overlapping panes** over a moving background. Each pane sampled the ones behind it. These offscreen P50 times include GPU completion and exclude presentation. See the [full glass benchmark](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/docs/performance/glass.md) for P95 timings, image comparisons and native frame rates.

## Installation

Use Rust 1.100.1 stable and edition 2024.

```toml
[dependencies]
oxiview = "=0.0.1-beta.3"
```

| Cargo feature | What it enables |
| --- | --- |
| `luminous` | Optical controls, comet borders, animated readouts and streaming telemetry via `oxiview::luminous` |
| `devtools` | The in-process Inspector, signal graph, frame profiling, Chrome trace export, event recording and headless replay |
| `hot-patch` | Rust view remounts with host state preservation through Subsecond and Dioxus CLI 0.7.10 |
| `extra` | Optional controls including the interactive canvas, charts, graphs, diff viewer and flamegraph |
| `renderer-wgpu` | Default renderer. On Windows, use `default-features = false` for CPU-only presentation |
| `gpu` | Enables `renderer-wgpu`. Shared GPU device access, external textures and independent surface rendering |

For example, enable `features = ["devtools", "hot-patch"]` on the dependency to run the [DevTools Lab workflow](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/examples/devtools-lab/README.md). The `extra-devtools` feature includes the standalone diff and flamegraph widgets. Enable `devtools` separately for the Inspector window.

Install the matching language server for `.oxi` files with `cargo install --locked oxiview-lsp --version 0.0.1-beta.3`.

## Luminous Precision and WebGPU

To use the optional controls, enable the feature on the facade.

```toml
[dependencies]
oxiview = { version = "=0.0.1-beta.3", features = ["luminous"] }
```

The [Luminous Precision example](https://github.com/oxiview/oxiview/tree/release/0.0.1-beta.3/examples/luminous-precision) uses a shared Rust view for the desktop and browser. The [Widget Gallery guide](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/examples/widget-gallery/README.md#webgpu-build) describes the separate WASM build and browser host. Browser presentation requires WebGPU and a secure context. Native windows on Linux are still planned.

## Windows distribution

Install the optional packaging CLI with `cargo install --locked oxiview-bundler --version 0.0.1-beta.3`. ZIP, MSI and MSIX exports can use a prebuilt application. For an interactive Setup.exe, use the matching [release workspace](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/Cargo.toml) or prebuilt setup and maintenance templates. The [packaging guide](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/crates/oxiview-bundler/README.md) covers signing, previews, installation scopes, recovery and updates. The UI runtime has no dependency on these tools.

## A native window

This example uses the default native backend on macOS and Windows. Editing the text field updates the greeting through a signal binding.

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

- [Examples and source](https://github.com/oxiview/oxiview/tree/release/0.0.1-beta.3/examples)
- [Release notes](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/CHANGELOG.md)
- [Architecture](https://github.com/oxiview/oxiview/blob/release/0.0.1-beta.3/docs/architecture.md)
- [Roadmap](https://github.com/oxiview/oxiview/blob/main/docs/roadmap.md)
