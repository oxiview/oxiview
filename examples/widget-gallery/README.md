# Widget Gallery

A Linear Precision reference for the oxiview Button, Toggle, Segmented,
TextField and Scrollbar. The 120 sample records use a retained `VirtualList`
that mounts the visible rows and a small buffer.

Run from the repository root.

```sh
cargo run -p widget-gallery
cargo run -p widget-gallery -- --headless
cargo run -p widget-gallery -- --render examples/widget-gallery/.artifacts
cargo test -p widget-gallery
```

The first command opens the macOS window. The other commands work without a
display and use the repository's Noto Sans font fixture. The render command
writes `light.png` and `dark.png` from the same mounted tree.

The macOS window renders on demand through the standard Metal surface. Run
`cargo run -p widget-gallery --features native-smoke -- --native-smoke` to open
the window and check its presentation in the debug build. Before and after an
AppKit move and resize, the probe posts an AppKit pointer event over **Reset
name** and checks that Metal displays the drawable submitted for that input.
It also measures process CPU over two idle seconds and checks for zero frame
events, submissions and drawable callbacks. The window closes within 12 seconds.

Use Tab or Shift–Tab to move between controls. Select Light or Dark with the
arrow keys when the appearance control has focus. Correct the sample workspace
name or use **Reset name**. **Apply name** starts an in-memory operation, and
**Finish** completes it. **Show row numbers** updates the list. Scroll the
records with the wheel or trackpad, drag the scrollbar thumb, or focus the
scrollbar and use the arrows, Page Up, Page Down, Home or End.

The form and records stack in narrow windows. In a short window, scroll outside
the records to move through the page, or use Tab to bring a control into view.

## WebGPU build

The opt-in [browser target](../../docs/plans/wasm-webgpu.md) uses the same
Rust view and retained controls. A single canvas displays the Scene. A
transparent textarea connects the focused editor to the system input method.

Use Rust 1.100.1 with the `wasm32-unknown-unknown` standard library, Node.js
with ES modules, and the `wasm-bindgen` CLI matching Cargo.lock (0.2.130).
Set `WASM_BINDGEN` to an executable path or use the matching CLI under
`~/.local/share/oxiview/wasm-bindgen-cli-0.2.130/bin/` or on PATH. The runner
installs nothing. Set `CHROME` to a Chrome executable if it is outside the
standard macOS application path or unavailable as `google-chrome` elsewhere.

```sh
cargo xtask web build --release
cargo xtask web verify
```

Serve the contents of `target/xtask/web/dist/` from any static HTTPS directory
or a loopback HTTP origin. Map `.wasm` to `application/wasm` and keep the relative
paths intact. A local preview can use
`python3 -m http.server 8000 --bind 127.0.0.1 --directory target/xtask/web`
and [the dist subdirectory](http://127.0.0.1:8000/dist/). Hardware WebGPU is
required. The two bundled font fixtures carry their licenses. The CJK subset
covers the editing exercise only.

Verification and smoke runs enable `web-probes` and export a separate
`target/xtask/web/probe-dist/`. They preserve the ordinary `dist/` output,
which omits the diagnostic fixtures and scripts.

The window-free release check uses an isolated Chrome profile, a fresh loopback
path, disabled HTTP caching and the normal application event loop. It writes
`target/xtask/web/target-tree.txt` and `target/xtask/web/report.json`. Rust
recomputes timing and pixel checks from the recorded samples. The replay
simulates IME events and clipboard responses without using the system clipboard.
Only the separate `cargo xtask web smoke --release` command asks for a trusted
Chinese IME composition. Follow the [owner confirmation rule](../../AGENTS.md)
before starting that foreground exercise. When prompted in the window title,
enter 中文 once using the system IME and inspect candidate placement.
