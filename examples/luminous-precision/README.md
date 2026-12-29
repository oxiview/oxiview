# Luminous Precision showcase

A native Rust workbench for the opt-in [Luminous Precision](../../docs/conventions/luminous-precision.md) components. It uses a shared GPU device for the Aurora field and a CPU fallback for offscreen previews. The charts, pass costs and rolling metrics use simulated data. The 120 Hz label describes the sample timeline.

## WebGPU preview

From the repository root, use the [browser prerequisites](../widget-gallery/README.md#webgpu-build)
and run the following commands.

```sh
cargo xtask web build --release --app luminous-precision
python3 -m http.server 8001 --bind 127.0.0.1 --directory target/xtask/web/luminous-precision/dist
```

Open [the local showcase](http://127.0.0.1:8001/) in a browser with hardware
WebGPU and WebAssembly SIMD enabled. The release builder enables the SIMD
path for Vello unless you supply custom target flags. Rebuild and refresh after changes. The output directory is
self-contained and can also be served over HTTPS. It uses the same Rust host,
layout, editor, interactions and Aurora WGSL as the desktop showcase.
The browser fetches the three [bundled typefaces](fonts/README.md) alongside
the WebAssembly module. Keep the font files and `art/` directory together with
the exported loader. The Chinese subset covers the shipped labels and uses
monochrome symbols. Arbitrary new Chinese text may need additional glyphs.

The default `cargo xtask web build --release` and `cargo xtask web verify`
still target Widget Gallery. They leave this preview in its own directory.

## Views and input

The three pages are **Main Stage**, **Motion Gallery** and **Clear Glass Studio**.
The showcase starts in English. Select **中文** in the top bar to use Simplified
Chinese, or **English** to switch back. You can also open the command palette
with **Cmd K** on macOS or **Ctrl K** elsewhere and choose **Switch to Chinese**
or **切换为英文**. Search accepts command names in either language.

| Location or key | Action |
| --- | --- |
| Main Stage | Drag the hue slider, scrub the chart and switch between Live, Burst and Calm. Drag graph nodes or hold Shift over the graph to magnify it. Expand a card to inspect it and activate the code sample to open the interactive preview. |
| 1 | Open the Bento stage in Motion Gallery. |
| 2 | Open the telemetry workbench and shader graph in Motion Gallery. |
| 3 | Open the controls matrix and its local command search in Motion Gallery. |
| 4 | Open Clear Glass Studio. Change glass and focus modes, pan the scenery or select a shot. The same workbench appears as case 09 on Main Stage. |
| M, B, I | Jump to the matrix, switch between Comet and Conic in case 01 or change the status island. |
| A, R, P, T | Start the tour, replay entrance motion, emit a pulse in the signal graph or switch theme. |

In Motion Gallery, select **Live demo** to interact with the controls or
**Original artwork** to view the supplied PNG. The browser fetches only the
selected original when requested and reuses its decoded pixels for the session.
Text embedded in the artwork stays in its original language. The Before/After page and its **C** shortcut
have been removed.

Single-key navigation yields to text editors. In the controls matrix, press
**Escape** to close the local search before using a number key to navigate.
In either search, the arrow keys change the selected command immediately,
**Enter** runs it and **Escape** dismisses the overlay. Add Shift to Cmd or
Ctrl and press **L** for appearance or **P** for playback. The motion override
supplements the system Reduce Motion setting.

The [bundled typefaces](fonts/README.md) cover the shipped English and Chinese
labels. Additional characters entered on desktop may use system fonts. The
native light field uses WGSL. The header shows measured submission rates on
desktop and a simulated stream indicator for the offline preview. There is no
external project link.

## Border Trail Lab

Press **M** to jump to case **01** on Main Stage. Watch the highlight turn
the corners of the capsule and card. The glow follows the border along
several inset paths. Ordinary controls use **Subtle** by default. The lab
starts with **Standard**. Choose **Showcase** for a wider, brighter trail.

- **Comet** follows the perimeter at constant speed. **Twin fibers** adds a
  second highlight half a turn away. **Conic** demonstrates how a rotating
  gradient changes speed along a long edge.
- **Tail** adjusts the trail length from 7% to 28% of the perimeter in
  Comet, Twin fibers and Pulse. **Cycle** adjusts continuous playback from
  1.6 to 6.5 seconds per lap. The default is 4.6 seconds. Adjusting either
  slider preserves the current position.
- **Pulse** runs one 760 ms lap and fades to the plain border. Select
  **Fire pulse** to replay it, even mid-lap or while live playback is paused.
  Reduce Motion keeps the border still.

## Hover tilt

On Main Stage, scroll to case **08**. Move the pointer near a corner of the small **TILT** (**倾斜**) card. The card springs back on exit. The sample beside it moves individual depth planes. Ordinary cards track light only. Use `ProximityRimCard::tilt(true)` to opt a sample into tilt.

## Window-free checks

```sh
cargo test -p oxiview-luminous -p luminous-precision
cargo run --release -p luminous-precision -- --headless
cargo run --release -p luminous-precision -- --render target/xtask/luminous-precision-render
```

The replay exercises pointer drags, keyboard input, layout, overlays and idle
demand. The integration tests compare the actual WGSL pass against the CPU
field on an available GPU.

`--render` writes 13 review images at 1440 × 920 without updating snapshot
baselines. Frame 06 now shows Main Stage in Chinese. The export set no longer
includes `06-before-after-split.png` or `14-compare-controls.png`.

| PNG | What to review |
| --- | --- |
| `01-main-stage-dark.png`, `02-main-stage-light.png` | Main Stage in both themes after the entrance motion settles |
| `03-command-palette-comet.png`, `04-primitives-matrix.png` | Command palette and optical effects |
| `05-telemetry-workbench.png` | Motion Gallery screen 2 |
| `06-main-stage-zh.png` | Simplified Chinese labels and layout |
| `07-clear-glass-frosted-off.png`, `08-clear-glass-liquid-on.png` | Frosted and clear glass at the same pointer position |
| `09-hover-tilt.png` | The small tilt sample in case 08 |
| `10-telemetry-inspector.png`, `11-signal-flow.png` | Expanded telemetry card and full-width signal graph |
| `12-gallery-stage.png`, `13-gallery-controls.png` | Motion Gallery screens 1 and 3 |

## Frame timing

The FPS capsule counts submitted frames. Display cadence, power policy and
GPU load can limit this rate. The 120 Hz chart is simulated. The live
preview progressively generates the glass images, keeping a lower-resolution
preview until each full-resolution surface is ready. The offline exports
generate complete images synchronously. See the [large-window measurements](../../docs/plans/luminous-precision-review.md#large-window-performance-follow-up-on-2026-12-29).

## Native review

After confirming desktop readiness under the [repository rules](../../AGENTS.md), launch the workbench with `cargo run --release -p luminous-precision`. Set `OXIVIEW_FRAME_STATS=1` for diagnostic submission rates printed to stderr. The sample window spans at least two seconds and can include pauses. Submission counts do not confirm scanout or input latency.

## Case 09 scroll regression

Run the following checks with an available GPU. Neither opens a window.

```sh
cargo test --release -p luminous-precision --lib scrolling_glass -- --nocapture
cargo test --release -p luminous-precision --lib glass_performance -- --ignored --nocapture
```

The test warms the embedded Clear Glass Studio, then sends 24 wheel events
in both directions on a 2880 × 1840 offscreen target. Each step must move the
viewport. The toolbar must avoid isolated opacity groups. The entire filtered
studio must hit on each aligned step without new uploads. The first half-pixel
step must create exactly one new raster. A second placement at the same phase
and the return to an integral placement must reuse the corresponding surfaces.

The longer diagnostic measures entry, alternating integer and half-pixel
placements, scrolling to the true fractional limit, forced bottom repaints,
sidebar hover, and the glass transition. It exercises 1440 × 920 and
1728 × 1035 logical viewports at 2×. It reports UI and GPU completion times
separately, along with cache, layout and animation counters. Forced repaints
at the bottom measure cost even when the application has settled at idle.

The report includes p50 and p95 wall time from wheel input through GPU
completion. To enforce a machine-specific p95 ceiling, set
`OXIVIEW_SCROLL_09_P95_MS` to a positive number of milliseconds. Without a
ceiling the test enforces the deterministic cache checks and reports timing
for comparison. See [ADR-0083](../../docs/adr/0083-isolated-filtered-surfaces.md).
