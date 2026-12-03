# oxiview-ui-design

Standalone native reference application for the [Linear Precision](../../docs/conventions/ui-design.md) design paradigm, starter guide, component library, and desktop workflow patterns.

## Highlights

- **Design**: Introduction, **Get Started** (`Cargo.toml`, pure-Rust starter, `.oxi` build setup, headless CLI), Design Principles, Color & Contrast (27 semantic tokens), Typography & RichText, Elevation/Blur/Motion, and the 26-icon vector catalog.
- **Components**: Searchable 24-component overview plus interactive detail sandboxes with syntax-highlighted **Rust** and **`.oxi`** code examples, a **Full example** toggle (concise snippet vs. import-complete module), and clipboard copy. New playgrounds cover radio groups and mixed checkboxes, multiline notes, numeric steppers and the workspace tree.
- **2D Lab**: Eight interactive pages covering the hybrid 2D canvas, linked 100,000-point time-series charts, categorical/scatter/donut charts and sparklines, automatic Sugiyama pipeline DAGs, a typed node editor with embedded controls, unified/split code diffs, and a 2D profiler flamegraph.
- **Patterns**: Form Validation & Recovery, Filterable Data Explorer, and Modal & Context Workflows.
- **Bilingual UI**: Switch live between **EN** (default) and **中文** from the top-right header bar or `CommandPalette` (`⌘K` / `Ctrl+K`), alongside Light and Dark appearances.

## Commands

```sh
# Launch the interactive native desktop window (ask owner confirmation before opening on shared desktop)
cargo run -p oxiview-ui-design

# Run deterministic window-free input, spinner, full-code and navigation replay
cargo run -p oxiview-ui-design -- --headless

# Export representative 1280×840 review PNGs without opening a native window
cargo run -p oxiview-ui-design -- --render ~/.tmp/ui-review
```
