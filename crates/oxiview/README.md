# oxiview

**A GPU-accelerated, self-drawn Rust UI framework exclusively for native macOS, Windows, and Linux desktops — zero WebView, zero HTML/CSS, zero virtual-DOM diffing.**

This `0.0.1-alpha.1` pre-release snapshot covers `M-1` through `M10` (Rust `1.100.1` stable, Edition 2024):

- **Dual GPU + CPU Scene Engine**: `wgpu` + `vello_gpu` hardware presentation with an analytical SDF fast path, linear/radial/sweep gradients, layer blend modes, `LayerBlur` and `BackdropBlur`, `ImageFit` scaling, isolated repaint boundaries, external GPU textures (`gpu` feature), an underlay surface, and synchronized native child views (`oxiview::media` on macOS) — paired with a deterministic `vello_cpu` headless renderer.
- **Fine-Grained Signals on a Retained UI Tree**: Arena-backed `UiTree` with `Signal`, `Memo`, and `effect` bindings, incremental Taffy `Flex`/`Grid`/`Block` layout, pure-Rust typography and fuzzed Unicode/CJK inline IME editing, interruptible physics springs and FLIP layout motion, and multi-window desktop services.
- **Linear Precision & 20+ Official Controls**: Light and Dark `LinearPalette`, `Button`, `TextField`, `TextArea`, `NumberInput`, `Toggle`, `RadioGroup`, `Select`, `Slider`, `Segmented`, `Tabs`, `SplitPane`, `ScrollArea`, `TreeView`, 100,000-row `VirtualList` and `VirtualTable`, window-level overlays (`Dialog`, `DropdownMenu`, `ContextMenu`, `Tooltip`, `CommandPalette`, `ToastHost`), plus opt-in `extra` 2D surfaces (interactive canvas, charts, node graphs, diff viewers, and flamegraphs).
- **Pure Rust First, Optional `.oxi` Markup**: Ordinary Rust Builders, inline `view!` tags, or precompiled `.oxi` modules (`oxi_view!`, `oxi_module!`) backed by `oxiview-lsp`.

Native macOS 14+ (AppKit + Metal) and the deterministic cross-platform `HeadlessPlatform` ship today; native Windows (`M14`) and Linux (`M15`) backends are scheduled on the [roadmap](https://github.com/oxiview/oxiview/blob/main/docs/roadmap.md).

## Installation

```toml
[dependencies]
oxiview = "0.0.1-alpha.1"
# Optional features: "extra" (canvas/charts/graph/devtools), "gpu" (shared wgpu device & external textures)
```

Install the matching `.oxi` language server with:

```sh
cargo install --locked oxiview-lsp --version 0.0.1-alpha.1
```

## Quick Start

```rust
use std::time::Duration;
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, Size, TextField, WindowAttributes, node, run_view, signal, text};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let attrs = WindowAttributes {
        title: "Hello oxiview".into(),
        logical_size: Size::new(480.0, 260.0),
        resize_timeout: Duration::from_millis(250),
    };

    run_view(attrs, |_ctx, _tree| {
        let name = signal(String::from("Rustacean")).map_err(oxiview::ui_error)?;
        let palette = LinearPalette::light();
        let body = linear_text_style(TypeRole::BodyMd, palette.text_primary);
        let label = linear_text_style(TypeRole::LabelLg, palette.text_primary);

        let input = TextField::new("Rustacean")
            .with_placeholder("Workspace name")
            .bound_view("Workspace", body.clone(), name.clone());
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

## Documentation

- [Repository & Showcase Applications](https://github.com/oxiview/oxiview)
- [Architecture & Clean Architecture Rings](https://github.com/oxiview/oxiview/blob/main/docs/architecture.md)
- [Linear Precision UI Design Guide](https://github.com/oxiview/oxiview/blob/main/docs/conventions/ui-design.md)
- [`.oxi` Style Guide](https://github.com/oxiview/oxiview/blob/main/docs/conventions/oxi-style-guide.md)
- [Performance History](https://github.com/oxiview/oxiview/blob/main/docs/performance/history.md)
