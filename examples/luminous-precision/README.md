# Luminous Precision Native Showcase

1:1 native desktop showcase for the opt-in **Luminous Precision** optical design system and kinetic component pack (`oxiview-luminous`).

## Views

1. **Main Stage (`①`)**: Hero OKLCH 4-octave FBM Aurora light field (shared `wgpu` WGSL pass with deterministic CPU fallback), `BlurTextHeadline`, `RollingOdometer` telemetry strip, live OKLCH accent-hue slider (`175°..320°`), 3 primary Bento tiles (`LuminousTelemetryChart` + `RangeScrubber`, `SpringOscilloscope` + `DualSpeedSegmented` + `SquishSwitch`, `SignalPulseDag` + `2.5×` `OpticalLoupe`), category-filterable 8-case optical primitive matrix, `FlipMorphDialog` (`⤢`), floating `OpticalDock`, and `OpticalCommandPalette` (`⌘K`).
2. **3-Screen Desktop Workbench Gallery (`②`)**: Self-drawn native renditions of the Showcase Stage, 100k Telemetry & Graph Workbench, and Optical Glass `⌘K` & Tactile Control Matrix.
3. **Before / After Split Comparison (`③`)**: Interactive draggable split curtain (`5%..95%`) comparing baseline Linear Precision chrome against Luminous Precision side-by-side.

## Running

Window-free deterministic replay (no native window):

```sh
cargo run -p luminous-precision -- --headless
```

Offscreen `vello_cpu` PNG export (`1440 x 920`) into a directory:

```sh
cargo run -p luminous-precision -- --render target/xtask/luminous-precision-render
```

Interactive native desktop window (`1440 x 920` logical points):

```sh
cargo run --release -p luminous-precision
```
