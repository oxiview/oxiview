# oxiview

**English** | [简体中文](README_ZH.md)

**A GPU-accelerated, self-drawn Rust UI framework for native desktops.**

Desktop applications draw directly without a WebView. The `website/` catalog, Widget Gallery and Luminous Precision also offer opt-in WebGPU builds.

> The **1.0 release goal** is a single Rust codebase for native **macOS, Windows and Linux** apps. Milestones through `M10` are complete, including the macOS and headless backends, GPU and CPU rendering, reactive views, controls, motion, multi-window services and compositing. Windows x64 is in native validation (`M14`). Native Linux windows are planned for `M15` on the [roadmap](docs/roadmap.md).

![oxiview Linear Precision UI showcase](docs/assets/ui-showcase.png)

Explore the interactive **Linear Precision** design system, 24 live component sandboxes, bilingual (`EN` / `中文`) UI switching, Light and Dark appearances, and copyable Rust / `.oxi` snippets:

```sh
cargo run --release -p oxiview-ui-design
cargo run --release -p oxiview-ui-design -- --headless
```

[Linear Precision design guide](docs/conventions/ui-design.md) · [Design & Component Studio](examples/oxiview-ui-design/README.md) · [Architecture](docs/architecture.md) · [Roadmap](docs/roadmap.md)

## Why oxiview?

- **100% Self-Drawn Native Pixels**: `oxiview` requests only a window surface from the operating system. Every glyph, Bezier path, gradient, blur filter, control, and overlay is laid out and painted in Rust through a unified `Scene` contract — no browser engine, DOM, or system widget wrappers.
- **Near-Zero Idle CPU & True 120 Hz Pacing**: Strict **on-demand rendering** produces frames only when state, input, or active motion requires them — achieving **0.008% idle CPU** (`0` submitted frames and `0` display-link wakeups at rest), **119.6 FPS** continuous presentation on 120 Hz Retina displays, and **4.31 ms P95** windowed input-to-submission latency.
- **Fine-Grained Signals on a Retained UI Tree**: Components execute once at mount time. `Signal`, `Memo`, and `effect` bindings push targeted style, text, transform, and structural updates directly to arena-backed `UiTree` nodes without virtual-DOM diffing or full-tree re-execution.
- **Pure Rust First, Optional `.oxi` Markup**: Build views with ordinary Rust Builders, inline `view!` tags, or precompiled `.oxi` modules backed by compile-time `@role` theme token checks, a dedicated formatter, standalone `oxiview-lsp`, and the [Neovim / LazyVim plugin](editors/oxi.nvim/README.md).
- **Deterministic Window-Free Verification**: Every application, keyboard shortcut, CJK IME preedit session, and spring animation runs identically on the `HeadlessPlatform` + `vello_cpu` backend under virtual clocks — powering pixel snapshots, CPU/GPU parity tests, and automated WCAG/APCA contrast and missing-glyph audits without opening a desktop window.

## What Ships Today

### Rendering, Typography & Motion

- **Dual GPU + CPU Scene Engine**: Hardware presentation via `wgpu` + `vello_gpu` with an analytical **SDF fast path** for rounded rectangles, hairline borders, and box shadows; linear, radial, and sweep gradients; layer blend modes; dashed and arc-length trimmed strokes; offscreen `LayerBlur` and rounded `BackdropBlur` frosted surfaces; and `ImageFit` scaling, rounded clipping, and alpha-mask tinting — paired with a deterministic `vello_cpu` software renderer. ([Renderer & glyph atlas](docs/adr/0038-vello-gpu-and-glyph-atlas.md))
- **Hybrid Desktop Typography**: `parley` + `harfrust` + `skrifa` + `swash` text pipeline combining a display-scale hinted small-glyph atlas with GPU vector outlines for display type, stem darkening, OpenType `tnum` tabular figures, COLRv1 color glyphs, CJK and bidirectional script shaping, engine-level ellipsis truncation and multi-line clamping, inline child views (`rich_text_inlines`), and selectable read-only `Text` / `RichText` with clipboard copy.
- **Interruptible Physics Motion & FLIP**: Velocity-preserving springs that retarget smoothly mid-flight, cubic-bezier curves, parallel/sequential/staggered `Timeline`s, declarative theme state transitions, shared `layout_id` handoffs with automatic **FLIP** layout motion, retained transform and opacity updates without re-layout, and automatic OS Reduce Motion compliance. ([Motion in the retained tree](docs/adr/0050-sample-motion-in-the-retained-tree.md))

### Linear Precision & 20+ Official Controls

- **House Style & Theme Engine**: Native Light and Dark `LinearPalette` (27 contrast-audited semantic roles, 12 optical type roles on a 4-point grid, 26 vector icons plus an SVG path parser), orthogonal state variants (hover, pressed, keyboard focus ring, selected, disabled, busy, and group propagation), and live `theme.toml` hot reload.
- **General & Data Display**: `Button` (primary, secondary, destructive, and loading spinner), `Icon`, `FilterChip`, `keycap`, `Progress`, `ImageView`, and selectable `Text` / `RichText`.
- **Data Entry & Inline IME**: `TextField` built on a fuzzed Unicode editing core (grapheme boundaries, inline CJK IME preedit and candidate geometry, undo/redo), `Toggle` (Switch and Checkbox), `Select`, and `Slider`. ([Committed text & preedit](docs/adr/0042-publish-committed-editor-text.md))
- **Layout, Scrolling & Virtualized Collections**: Incremental Taffy `Flex`, `Grid`, and `Block` layout; resizable `SplitPane` with pointer capture and keyboard nudging; self-managed `ScrollArea` and `Scrollbar`; animated `Segmented` and `Tabs`; plus `VirtualList` and `VirtualTable` scaling to **100,000+ rows** at ~119 FPS (`0.83 ms/s` Apple hitch time) with inline row expansion, column sorting/resizing, and rectangular TSV selection copy. ([Reactive controls & scroll areas](docs/adr/0057-typed-semantics-reactive-controls-and-scroll-area.md))
- **Window-Level Overlays & Productivity**: `CommandPalette` (`⌘K` / `Ctrl+K`), `Dialog` (scrim and modal focus trap), `DropdownMenu`, `ContextMenu`, `Tooltip` (same-pass viewport flip and shift), and `ToastHost` / `ToastQueue`. ([Overlay plane & modal focus](docs/adr/0056-window-overlay-plane-and-modal-focus-stack.md))

### Multi-Window Runtime & Clean Architecture

- **Multi-Window & Native Desktop Capabilities**: Applications build against the unified `oxiview` facade (`ManagedWindow` and `WindowHost`), running windows on dedicated window threads (default) or in shared-thread mode (`Rc` state sharing). Includes per-window native menus, open/save file panels and window sheets, shared text/PNG clipboard, drag and drop, custom title bars, native window materials, and layered `Keymap` + `Action` dispatch. ([Public facade](docs/adr/0055-public-facade-and-managed-window-host.md))
- **Strict Architectural & Safety Gates**: Concentric Clean Architecture rings enforced by [`xtask/layers.toml`](xtask/layers.toml) ([ADR-0060](docs/adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)) keep pure-domain crates (`base`, `reactive`, `scene`, `layout`, `style`, `core`, `widgets`) free of ambient OS clocks, I/O, and thread spawning. Library code forbids `unwrap`, `expect`, and `panic!`, and restricts `unsafe` to platform and GPU adapter boundaries ([safety conventions](docs/conventions/unsafe-panic-errors.md)).

## Quick Start

Mount a reactive native window in pure Rust through the `oxiview` facade — binding a `Signal<String>` directly to a `TextField`, a live `Text` node, and a `Button` without re-running the component closure:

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
        let name = signal(String::from("Rustacean"))
            .map_err(|error| oxiview::window::Error::Application(error.to_string()))?;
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

When declarative tag topology reads cleaner, optional `view!`, `oxi_view!`, and `.oxi` modules lower directly to the exact same Rust Builders ([`.oxi` style guide](docs/conventions/oxi-style-guide.md)):

```rust
use oxiview::{Signal, View, show, view};

pub fn inspector_card(header: View, expanded: Signal<bool>, details: fn() -> View) -> View {
    view! {
        <Node theme_type="elevated">
            {header}
            {show(move || expanded.get(), move || Ok(details()))}
        </Node>
    }
}
```

## Showcase Applications

Every showcase runs both interactively on macOS (Metal GPU) and window-free via `--headless` (deterministic CPU rendering and input replay):

| Application | What it demonstrates | Documentation |
| --- | --- | --- |
| `oxiview-ui-design` | Flagship bilingual (`EN` / `中文`), Light & Dark Linear Precision studio, 24 interactive component playgrounds, workflow patterns, and Rust / `.oxi` code snippets | [Guide](examples/oxiview-ui-design/README.md) |
| `desktop-workbench` | Multi-window workspace (dedicated vs. shared window threads), native menus, file panels, text/PNG clipboard, drag & drop, title bars, and window materials | [Guide](examples/desktop-workbench/README.md) · [M9](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record) |
| `log-viewer-oxi` | **Oxiview Logs** — 100,000-row virtualized list and sortable/resizable table, inline expansion, rectangular TSV copy, CJK IME filtering, and live file `Follow` | [Guide](examples/log-viewer-oxi/README.md) · [M7](docs/plans/m7-widgets-and-scrolling.md#acceptance-record) |
| `markdown-editor-oxi` | Two-pane multilingual Markdown editor with inline CJK IME, undo/redo, find & replace, and self-drawn preview of tables, images, Mermaid diagrams, and LaTeX math | [Guide](examples/markdown-editor-oxi/README.md) · [M6](docs/plans/m6-text-editing-and-markdown.md#acceptance-record) |
| `motion-lab` | Interruptible physics springs, mid-flight velocity handoff, easing curves, staggered timelines, retained transforms, and Reduce Motion verification | [Guide](examples/motion-lab/README.md) · [M8](docs/plans/m8-interruptible-animation.md#acceptance-record) |
| `widget-gallery` | Compact Linear Precision reference for reactive form validation, busy states, Light/Dark switching, and keyboard-operated virtual lists | [Guide](examples/widget-gallery/README.md) |
| `snake` / `snake-oxi` / `snake-m5-oxi` | Reactive game in pure Rust Builders and precompiled `.oxi` modules, layered `Keymap` focus contexts, persistent shortcut recording, and `--debug-overlay` diagnostics | [Snake](examples/snake/README.md) · [.oxi](examples/snake-oxi/README.md) · [M5](examples/snake-m5-oxi/README.md) · [M3](docs/plans/m3-reactivity-and-components.md#acceptance-record) · [M4](docs/plans/m4-text-and-snake.md#acceptance-record) · [M5 plan](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record) |
| `animation-fps` / `window` | 120 Hz Metal presentation & FIFO pacing benchmark, pointer-to-display latency probe, and incremental Flex/Grid/pointer-capture Layout Lab | [FPS probe](examples/animation-fps/README.md) · [Window lab](examples/window/README.md) · [M1](docs/plans/m1-first-window.md) · [M2](docs/plans/m2-node-tree-and-layout.md#execution-record) |

```sh
# Interactive native desktop showcases (macOS 14+ with Metal)
cargo run --release -p oxiview-ui-design
cargo run --release -p desktop-workbench
cargo run --release -p log-viewer-oxi
cargo run --release -p markdown-editor-oxi
cargo run --release -p motion-lab

# Deterministic window-free headless replays (any host)
cargo run --release -p oxiview-ui-design -- --headless
cargo run --release -p desktop-workbench -- --headless
cargo run --release -p log-viewer-oxi -- --headless --json
cargo run --release -p markdown-editor-oxi -- --headless --json
```

## Measured Performance

### Adaptive glass on Metal

At 1920 × 1200, **one pane took 0.567 ms and two took 0.750 ms** on an Apple M2 Pro. Each 480 × 240 pt pane blurred the moving background and every pane beneath it (σ = 16 pt, 2× scale).

| Overlapping panes | oxiview Adaptive P50 | Skia Ganesh P50 | Reduction vs Skia |
| ---: | ---: | ---: | ---: |
| 1 | 0.567 ms | 0.691 ms | 18.0% |
| 2 | 0.750 ms | 0.920 ms | 18.5% |
| 4 | 0.972 ms | 1.493 ms | 34.9% |
| 8 | 1.488 ms | 2.550 ms | 41.6% |
| 16 | 3.260 ms | 6.065 ms | 46.3% |

These offscreen times include GPU completion and exclude display presentation. Each result is the median of six 80-frame runs on the same machine. Adaptive uses approximate filtering and analytic edge coverage for eligible solid backgrounds. Exact remains the default. [Full report, P95 and image checks](docs/performance/glass.md)

### Archived desktop measurements

<!-- oxiview-perf:start -->

**Test system** · Apple M2 Pro (Mac14,10) · 32 GiB · macOS 27.2 · Rust 1.97.0 · 120 Hz Retina (2×)

**M7 log viewer · 2026-11-23 `32f6c6d`\***

| 100,000-row native scroll | Displayed / expected slots | Measurement |
| --- | ---: | ---: |
| Untraced 1 | 1192 / 1200 | 119.2 FPS |
| Untraced 2 | 1160 / 1200 | 116.0 FPS |
| Untraced 3 | 1186 / 1200 | 118.6 FPS |
| Apple trace 1 | 751 / 1200 | 0.83 ms/s (lower bound) |
| Apple trace 2 | 1162 / 1200 | 0.83 ms/s (lower bound) |

### Window latency, idle CPU and offscreen rendering

The macOS probe starts timing just before each synthetic AppKit pointer event is posted. It measures 120 events per round and reports the median of three round P95s. Submission ends when the presenter returns. Display latency ends at Metal’s actual presentation timestamp. The 1280 × 840 offscreen test includes scene encoding, GPU completion and RGBA readback.

| Metric | Recorded baseline `9078375`\* | M1 acceptance `4c324e1`\* | Full retest after pacing fix `82a8325`\* |
| --- | ---: | ---: | ---: |
| Windowed input to submission, P95 | 4.573 ms | 4.620 ms | 4.3136 ms |
| Windowed input to display, P95 | 30.262 ms | 27.304 ms | 27.1255 ms |
| Idle process CPU (observation length) | 0.02458% (5 s) | 0.00937% (30 s) | 0.00820% (30 s) |
| Idle frames submitted / presented / display-link events | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| Offscreen GPU, 1 sparse rounded rectangle | 4.130 ms | 2.511 ms | 2.267 ms |
| Offscreen GPU, 128 sparse rounded rectangles | 2.842 ms | 2.742 ms | 2.487 ms |
| Offscreen GPU, 1,000 sparse rounded rectangles | 7.465 ms | 4.394 ms | 4.272 ms |

### Continuous animation and input latency

The release build rendered 128 moving objects and the metrics panel at 2× scale after a 1 s warm-up. Displayed FPS counts Metal-confirmed presentations. Repeated runs are summarized by their median.

| Run | Mode and physical pixels | Samples | Displayed FPS | Display gap P95 | Longer observation |
| --- | --- | ---: | ---: | ---: | ---: |
| Before pacing fix `82a8325`\* | Windowed · 1920 × 1200 | 1 × 5 s | 119.6 | 8.34 ms | — |
| Full retest after pacing fix `82a8325`\* | Windowed · 1920 × 1200 | 3 × 5 s | 119.6 | 8.34 ms | 119.35 FPS (1 × 20 s) |
| Before pacing fix `82a8325`\* | Fullscreen FIFO · 3456 × 2168 | 1 × 5 s | 53.6 | 33.33 ms | — |
| Full retest after pacing fix `82a8325`\* | Fullscreen FIFO · 3456 × 2168 | 3 × 5 s | 119.6 | 8.34 ms | 119.95 FPS (1 × 20 s) |

Fullscreen pointer probes for Before pacing fix `82a8325`\* measured capture-to-display P95 at 50.2 ms and 50.4 ms. Metal presented 112 of 112 input markers.

Fullscreen pointer probes for Full retest after pacing fix `82a8325`\* measured capture-to-display P95 at 40.0 ms and 42.4 ms. Metal presented 111 of 111 input markers. A separate sustained-input run measured input-to-submit P95 at 10.67 ms.

An asterisk marks a measurement taken with local changes on top of the displayed Git HEAD. The archive identifies the commits that subsequently landed the measured changes.

<!-- oxiview-perf:end -->

[Full performance history](docs/performance/history.md) · [Measurement protocol](docs/conventions/testing-performance.md) · [FIFO drawable readiness](docs/adr/0036-fifo-drawable-readiness.md) · [M1 latency gates](docs/adr/0026-m1-native-latency-gates.md)

Reproduce the continuous 120 Hz presentation measurements on the same display:

```sh
cargo run --release -p animation-fps -- --objects 128 --measure 5 --json
cargo run --release -p animation-fps -- --objects 128 --measure 5 --fullscreen --json
```

## Platform Status & Roadmap to 1.0

`oxiview`'s **1.0 target** is a complete, self-drawn **Rust UI framework across native macOS, Windows, and Linux desktop platforms** — sharing one pure-domain core, widget suite, styling system, and `wgpu` / `vello` rendering pipeline while binding directly to each OS's native windowing, IME, accessibility, and GPU presentation APIs.

| Platform / Backend | Status | Native Stack & Coverage |
| --- | --- | --- |
| **macOS** (`14+`) | **Complete through `M10`** | AppKit + Metal (`wgpu`), 120 Hz display-link pacing, multi-window, inline IME, menus, file panels/sheets, clipboard, drag & drop, window materials, compositing layers, external GPU textures and native child views |
| **Headless** (macOS / Windows / Linux) | **Complete through `M10`** | `HeadlessPlatform` + `vello_cpu`, virtual clocks, deterministic input/IME replay, pixel snapshots, contrast and glyph audits, compositing replay |
| **Windows x64** | **In progress (`M14`)** | Win32 with DX12-first presentation, native CPU fallback, Per-Monitor V2 and IMM32. Run `cargo run -p window-lab` on Windows 10 or 11. Set `OXIVIEW_FORCE_CPU=1` to exercise GDI. Native validation, TSF and accessibility remain open. |
| **Linux** | **Scheduled (`M15`)** | Wayland-first + X11 compatibility, Vulkan (`wgpu`), IME, accessibility; packaging in `M13` (`x86_64-unknown-linux-musl` Clippy enforced today) |

Upcoming milestones toward **1.0** ([full roadmap](docs/roadmap.md)):

- **M11 — Developer Tools**: Live node inspector, reactive `Signal` dependency graph, hot patching, and event recording/replay.
- **M12 — Accessibility**: Native screen-reader and assistive integration via AccessKit over the typed `NodeSemantics` contract already published by official controls.
- **Design System Completion**: Remaining Linear Precision guide pages and standard and extension component waves, accepted with macOS screen-reader checks after M12. ([Delivery plan](docs/plans/native-design-system-and-component-libraries.md))
- **M7 Native Scrolling Follow-up**: Stable 120 FPS and average Apple hitch time ≤ 1.2 ms/s on the native 100,000-row list, closed before M14. ([Follow-up](docs/plans/m7-widgets-and-scrolling.md#native-scrolling-follow-up))
- **M14 — Windows Native Port**: Win32 + Direct3D 12 backend with complete accessibility. ([Cross-target gates](docs/adr/0058-local-cross-target-gates-and-parallel-verification.md))
- **M15 — Linux Native Port**: Wayland-first backend with complete accessibility and the full platform matrix.
- **M13 — Distribution**: Application packaging, code signing, automatic updates, and full desktop lifecycle hooks for macOS, Windows, and Linux after both ports. ([Distribution after ports](docs/adr/0069-distribution-after-native-ports.md))

## Development & Verification

The workspace is pinned to **Rust stable `1.100.1`** (Edition 2024). Run all local engineering gates from the repository root:

```sh
cargo xtask verify
```

`doctor` verifies `rustc 1.100.1`, the Linux (`x86_64-unknown-linux-musl`) and Windows (`x86_64-pc-windows-msvc`) standard library targets, and `cargo-deny`, printing install hints without modifying your machine. `verify` then runs formatting (`fmt --check`), architectural and `.oxi` style checks (`style`), host Clippy (`lint`), cross-target Linux and Windows Clippy (`targets`), parallel tests including pixel snapshots and contrast/glyph audits (`test`), dependency direction and advisory checks (`deps`), and documentation and bilingual README parity checks (`docs`). `cargo xtask verify --full` additionally runs native windowed latency and idle CPU baseline comparisons.

[Glossary](GLOSSARY.md) · [ADR index](docs/adr/README.md) · [Rust style guide](docs/conventions/style-guide.md)

Licensed under MIT OR Apache-2.0. Copyright The oxiview Authors.
