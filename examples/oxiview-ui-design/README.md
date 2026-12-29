# oxiview-ui-design

Standalone native reference application for the [Linear Precision](../../docs/conventions/ui-design.md) design paradigm, starter guide, component library, and desktop workflow patterns.

## Highlights

- **Design**: Introduction, **Get Started** (`Cargo.toml`, pure-Rust starter, `.oxi` build setup, headless CLI), Design Principles, Color & Contrast (27 semantic tokens), Typography & RichText, Elevation/Blur/Motion, and the 26-icon vector catalog.
- **Components**: Searchable 24-component overview plus interactive detail sandboxes with syntax-highlighted **Rust** and **`.oxi`** code examples, a **Full example** toggle (concise snippet vs. import-complete module), and clipboard copy. Playgrounds cover built-in editor clipboard shortcuts (`Cmd/Ctrl+C/X/V`) and macOS **Edit** menu commands, live **read-only** and **secure** (`•` password masking with `Reveal` / `Hide`) modes on `TextField`, multiline `TextArea` notes with read-only mode and single-step undo of `max_chars`-truncated pastes, radio groups and mixed checkboxes, numeric steppers, and the workspace tree.
- **2D Lab**: Eight interactive pages covering the hybrid 2D canvas, linked 100,000-point time-series charts, categorical/scatter/donut charts and sparklines, automatic Sugiyama pipeline DAGs, a typed node editor with embedded controls, unified/split code diffs, and a 2D profiler flamegraph.
- **3D & External Content** has four interactive pages. Orbit a depth-rendered mineral field and open its frosted inspector, compare frame policies against static cards, fly the independent game surface beneath a retained HUD, or scroll and control the short HEVC fixture. Each page includes a localized, copyable Rust excerpt.
- **Developer Tools**: Five bilingual interactive pages covering the read-only retained-tree **Inspector** and highlight overlay, labeled **Signal Graph** and trigger trace, **Performance & Trace Export** (`chrome_trace_json`), **Record & Replay** (`.oxirec.json` and `replay_headless`), and **Hot Patching** (`AppWindow::hot_hosted` / `dx serve --hotpatch`), each with copyable Rust snippets and zero-frame idle settlement on page exit.
- **Patterns**: Form Validation & Recovery (combining validated slugs, copyable read-only endpoints, and masked signing secrets), Filterable Data Explorer, and Modal & Context Workflows.
- **Bilingual UI**: Switch live between **EN** (default) and **中文** from the top-right header bar or `CommandPalette` (`⌘K` / `Ctrl+K`), alongside Light and Dark appearances.

## Commands

```sh
# Launch the interactive native desktop window (ask owner confirmation before opening on shared desktop)
cargo run -p oxiview-ui-design

# Exercise Metal 3D, underlay, AVKit, all five Developer Tools pages and idle exits on macOS (~8–11 s)
cargo run --release -p oxiview-ui-design -- --native-smoke

# Replay input, frame policies, transport, and page-exit idle checks without a window
cargo run -p oxiview-ui-design -- --headless

# Export representative 1280×840 review PNGs without opening a native window
cargo run -p oxiview-ui-design -- --render ~/.tmp/ui-review

# Export the entire website catalog at 2×, without opening a window
cargo run --release -p oxiview-ui-design -- --render ~/.tmp/ui-catalog --catalog
```

## Website catalog

From the repository root, run `sh website/scripts/linear.sh` with `cwebp`
available on your path to refresh the checked-in [catalog](../../website/content/linear.mjs)
and its lossless WebP images. Serving the website uses these files directly.

The exporter visits all 51 content pages, excluding the component index. It
uses the app's English and Chinese captions and copies the full Rust and
`.oxi` examples for each component. Each English screenshot shows the page
without the surrounding navigation. The viewport expands for long documents.
The replay opens transient controls such as dialogs and menus before capture.

## External content

The viewport uses the shared GPU device. The policy page counts frame turns, UI submissions and layout passes from page entry. Its half-second samples follow the active display clock. OnDemand stops updating the counters once input settles, and Reduce Motion suspends automatic rotation.

On macOS the game producer presents beneath the HUD on its own Metal surface. The video panel embeds the system player with application-owned playback controls. Leaving the page joins the producer or pauses the player and cancels its sampling deadline.

Window-free runs depth-render the same mesh in software, composite the underlay beneath the HUD, and display the HEVC fixture’s first frame inside a focusable, scroll-clipped placeholder. The PNG exports numbered 19–22 cover these four pages. On macOS the corresponding `zh-` files use the system CJK fonts.
