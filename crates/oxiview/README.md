# oxiview

A self-drawn Rust UI framework for native desktop applications. This experimental
snapshot includes retained nodes, typed styles, reactive components, font rendering,
and optional precompiled `.oxi` sources. The native window backend currently targets
macOS 14+ with Metal. Headless applications and CPU rendering are also available.

```toml
[dependencies]
oxiview = { version = "=0.0.0-pre-alpha-2fa768d", features = ["unstable-desktop"] }
```

```rust
use oxiview::{core::View, style::Style, view};

fn panel() -> View {
    view! { <Node style={Style::default()} /> }
}
```

The `unstable-desktop` feature opts in to the experimental API. A named `.oxi`
module can be imported with `oxiview::oxi_module!("src/ui.oxi");`. Embed a bare
view fragment with `oxiview::oxi_view!("src/panel.oxi")`. Both are compiled into
ordinary Rust Builder calls. Install the matching editor server with
`cargo install --locked oxiview-lsp --version 0.0.0-pre-alpha-2fa768d`.

The framework sources in this snapshot are based on Git commit
`2fa768d8fe577984741c2256004828bd167bbfe0`.
[Project repository](https://github.com/oxiview/oxiview)
