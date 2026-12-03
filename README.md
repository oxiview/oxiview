# oxiview

**English** | [简体中文](README_ZH.md)

A self-drawn Rust UI framework exclusively for native macOS, Windows, and Linux platforms.

Official controls and application chrome follow Linear Precision, the native light and dark house style. Run `cargo run -p widget-gallery` to try both appearances, validate an input and operate a virtual list by keyboard. [UI design principles](docs/conventions/ui-design.md) · [Widget Gallery](examples/widget-gallery/README.md)

Applications use the public `oxiview` facade in `crates/oxiview`. `ManagedWindow` handles viewport scaling, input, and frame scheduling for retained views, and `WindowHost` provides hooks for custom window logic. Official controls publish typed `NodeSemantics` and support both direct `Signal` bindings and imperative updates in `UiTree`. The self-managed `ScrollArea` measures content and synchronizes its scrollbars. The window-level `Overlay` plane keeps anchored surfaces within the viewport by flipping or shifting them and traps keyboard focus in the active modal. [Public facade](docs/adr/0055-public-facade-and-managed-window-host.md) · [Overlays](docs/adr/0056-window-overlay-plane-and-modal-focus-stack.md) · [Reactive controls](docs/adr/0057-typed-semantics-reactive-controls-and-scroll-area.md)

Milestones M-1 through M9, including M3+1, are complete.

- **M1** delivered the first native macOS window, a deterministic headless backend, on-demand scheduling on a dedicated window thread, and GPU presentation with an SDF fast path for rounded rectangles. Native visual review, fresh-clone verification, and the local performance baseline comparison passed. [M1 execution record](docs/plans/m1-first-window.md)
- **M2** exercised the retained node tree, incremental Flex/Grid/Block layout, stacking, rounded clipping, and pointer capture in Layout Lab. The demo passed native review and all eight tree and layout benchmarks passed against their recorded baselines. [M2 execution record](docs/plans/m2-node-tree-and-layout.md#execution-record)
- **M3** introduced `Signal`, function components, and optional JSX-like `view!` expressions in Rust source files. Snake passed native review and all four reactive and component benchmarks passed against their baselines. [Snake game](examples/snake/README.md) · [M3 acceptance record](docs/plans/m3-reactivity-and-components.md#acceptance-record)
- **M4** added text rendering with small glyphs cached at the display scale and large outlines rendered through Vello GPU. The owner confirmed text clarity in the native Snake window. [M4 acceptance record](docs/plans/m4-text-and-snake.md#acceptance-record)
- **M5** added keyboard focus, `Action` dispatch through layered `Keymap` bindings, and themes. The Snake fork passed native review for keyboard navigation, persistent rebinding, and live appearance changes. Three focus-ring snapshots and three performance workloads have accepted baselines. [M5 acceptance record](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record)
- **M6** added text editing and inline IME. The Markdown editor passed native macOS review for Chinese input, candidate positioning, undo, and opening and saving files. The release replay covers editing and preview behavior. [M6 acceptance record](docs/plans/m6-text-editing-and-markdown.md#acceptance-record)
- **M7** delivered widgets and virtualized scrolling in Oxiview Logs. [M7 acceptance record](docs/plans/m7-widgets-and-scrolling.md#acceptance-record)
- **M8** delivered interruptible animation, timelines, and retained transform and opacity updates in Motion Lab. [M8 acceptance record](docs/plans/m8-interruptible-animation.md#acceptance-record)
- **M9** delivered multiple windows and desktop services in the workbench, including menus, file panels, the clipboard, and drag and drop. [M9 acceptance record](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record)

The toolchain is pinned to Rust stable 1.100.1 with edition 2024.

## Motion Lab

Drag the spring puck, change its destination during flight, or compare four easing curves and three timeline arrangements. The same retained view runs interactively on macOS and under a virtual clock in the headless replay. [Motion Lab controls](examples/motion-lab/README.md) · [M8 acceptance record](docs/plans/m8-interruptible-animation.md#acceptance-record)

```sh
cargo run --release -p motion-lab
cargo run --release -p motion-lab -- --headless
```

## Desktop workbench

Open two native project windows, attach files, paste an image or switch window materials. The same workbench runs with one thread per window or a shared window thread. Its headless replay exercises both placements. [Workbench controls](examples/desktop-workbench/README.md) · [M9 acceptance record](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record)

```sh
cargo run --release -p desktop-workbench
cargo run --release -p desktop-workbench -- --headless
```

## Log viewer

M7 delivered Oxiview Logs. Open a local log or explore 100,000 sample records. The list expands messages inline. The table supports column sorting and resizing, cell navigation and copying rectangular selections. Follow keeps the latest matching record visible until the reader scrolls back. [Log viewer and keyboard controls](examples/log-viewer-oxi/README.md) · [Delivery and scrolling follow-up](docs/plans/m7-widgets-and-scrolling.md#acceptance-record)

```sh
cargo run --release -p log-viewer-oxi
cargo run --release -p log-viewer-oxi -- --headless --json
```

## Markdown editor

Run the native two-pane editor on macOS, or exercise the same application through its release headless replay.

```sh
cargo run --release -p markdown-editor-oxi
cargo run --release -p markdown-editor-oxi -- --headless --json
```

Open a Markdown file, edit multilingual source with inline IME, and preview tables, local images, Mermaid diagrams and LaTeX. [Editor and keyboard controls](examples/markdown-editor-oxi/README.md) · [M6 plan](docs/plans/m6-text-editing-and-markdown.md)

## Snake

Run Snake on macOS 14+ with a visible display session and Metal GPU.

```sh
cargo run --release -p snake
```

Run `cargo run --release -p snake-oxi` for the same game with Rust logic and
precompiled `.oxi` views and styles. [Snake in .oxi](examples/snake-oxi/README.md)

Run `cargo run --release -p snake-m5-oxi` for the M5 fork. Use Tab to reach its inline Settings, switch appearance, or record a game shortcut that persists across launches. The board and settings resolve the arrow keys in their own focus contexts. [Snake M5 demo](examples/snake-m5-oxi/README.md)

The [Neovim and LazyVim plugin](editors/oxi.nvim/README.md) enables `.oxi`
highlighting, live syntax diagnostics and navigation between views and Rust.

Add `-- --debug-overlay` to show application FPS, display cadence, CPU timings,
scene/layout counts and viewport scale in the top-right corner. At Classic
pace the snake initially advances every 125 ms, so about 8 application FPS
is expected during steady play. The overlay is off by default and stops
refreshing after one final idle update.

Enter starts a new game, Space pauses/resumes, and arrows or WASD steer. Mouse
controls, selectable pace, score, session best, and recent runs are included.
Ready/paused/finished games schedule no periodic ticks. Losing activation pauses
the game; returning waits for explicit resume.

For real-font images and deterministic acceptance without a visible window:

```sh
cargo run --release -p snake -- --headless --json
```

Artifacts and the pass/fail manifest are written to `target/xtask/snake/`.
`./examples/snake/package-macos.sh` builds a directly openable local application
bundle there. The [M3 acceptance record](docs/plans/m3-reactivity-and-components.md#acceptance-record)
covers reactive components. The [M4 acceptance record](docs/plans/m4-text-and-snake.md#acceptance-record) covers text and rendering.

## Performance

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

[Full performance history](docs/performance/history.md) · [Measurement and update procedure](docs/conventions/testing-performance.md)

### Reproduce the animation measurements

Run `cargo run --release -p animation-fps` for the live panel. For a repeatable
comparison, run these commands separately on the same display.

```sh
cargo run --release -p animation-fps -- --objects 128 --measure 5 --json
cargo run --release -p animation-fps -- --objects 128 --measure 5 --fullscreen --json
```

The demo reports submissions and actual displayed frames separately. Compare
`displayed_fps` and `display_gap_p95_ms` alongside the physical pixel
dimensions. See the [measurement guide](examples/animation-fps/README.md) and
the [native frame pacing results](docs/adr/0036-fifo-drawable-readiness.md).

## Layout Lab

Run the M2 Layout Lab on macOS 14+ with a visible display session and Metal GPU.

```sh
cargo run --release -p window -- --layout-demo
```

Use **ADD / REMOVE** to change the live tree, **WRAP / RESIZE** to change Flex
layout, **LAYER** to change stacking, and **RESET** to restore positions and
dimensions. Hover over the tiles; click a flow tile to change its width or a
Grid tile to change its opacity. Drag the orange tile across its clip or outside
the window, then release. Resize the window to inspect responsive layout.
This older example retains its bitmap diagnostic captions. Snake exercises the
new real-font text path.

For deterministic interaction checks and CPU-rendered preview images:

```sh
cargo run --release -p window -- --layout-demo --headless
```

This checks creation/removal, stale IDs, reflow, Grid placement, capture dragging,
stacking, and unchanged-input redraw suppression. The three preview images are
written to `target/xtask/m2-preview/{initial,interacted,resized}.png`. The
application integration suite renders dedicated CPU snapshot fixtures at 1×,
1.5× and 2×. Layout Lab can also record pointer delivery during the
[native capture review](examples/window/README.md#native-capture-review).

## M1 window diagnostics

On macOS 14+ with a visible display session and Metal GPU, run the pointer-following demo.

```sh
cargo run --release -p window -- --debug-overlay
```

Move the pointer, resize the window, and use Ctrl+Cmd+F to toggle fullscreen.
The overlay shows paint-to-submit and oldest-input-to-submit latency against one
refresh interval. Continuous-input bars can exceed that line; the M1 baseline
uses a separate phase-swept workload. Actual pixel latency is checked against a
human-recorded baseline, not an absolute one-frame bound. See
[the accepted latency gates](docs/adr/0026-m1-native-latency-gates.md).

For a CPU-rendered demo image without a native window:

```sh
cargo run --release -p window -- --headless
```

The image is written to `target/xtask/window.png`.

## Verification

Run the standard local checks from the repository root.

```sh
cargo xtask verify
```

`doctor` checks for stable `rustc` 1.100.1, the required Linux and Windows target libraries in `rustlib` (`x86_64-unknown-linux-musl` and `x86_64-pc-windows-msvc`), and `cargo-deny`. It prints installation commands for missing requirements and leaves installation to the developer.

Once `doctor` passes, `verify` runs the formatting check (`fmt --check`), workspace style checks (`style`), host Clippy (`lint`), Linux and Windows cross-target Clippy (`targets`), parallel workspace tests including pixel snapshots (`test`), dependency direction and advisory checks (`deps`), and documentation checks including bilingual README parity (`docs`). It aggregates failures across these checks. The Windows and Linux native ports are scheduled for M14 and M15, respectively. [ADR-0058](docs/adr/0058-local-cross-target-gates-and-parallel-verification.md) · [Roadmap](docs/roadmap.md)

The individual commands are `cargo xtask fmt [--check]`, `cargo xtask style`, `cargo xtask lint`, `cargo xtask targets`, `cargo xtask test`, `cargo xtask deps`, and `cargo xtask doctor`. The global `--json` option restricts stdout to the JSON report. Each run overwrites `target/xtask/report.json` and saves subprocess logs in the same directory. Each check reports `name`, `status` (`pass`, `fail`, or `error`), `duration_ms`, `failure_summary`, and `artifacts` (paths relative to the repository root). Exit code `0` indicates success, `1` indicates failed checks, and `2` indicates missing requirements, invalid arguments, or xtask errors.

`cargo xtask verify --full` also measures native windowed latency and idle CPU
and compares this machine's performance baselines. It requires a visible macOS
session; keep the mouse still during the idle check. Missing baselines fail and
may be recorded only after human confirmation. See
[the performance protocol](docs/conventions/testing-performance.md).

Framework terminology is defined in the [glossary](GLOSSARY.md).

Licensed under MIT OR Apache-2.0. Copyright The oxiview Authors.
