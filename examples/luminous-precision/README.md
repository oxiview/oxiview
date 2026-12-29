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
The [embedded font subset](fonts/README.md) covers the shipped Chinese labels
and uses monochrome symbols. Arbitrary new Chinese text may need additional glyphs.

The default `cargo xtask web build --release` and `cargo xtask web verify`
still target Widget Gallery. They leave this preview in its own directory.

## Views and input

| Location or key | Action |
| --- | --- |
| First tab | Drag the hue slider, scrub the chart and switch Live, Burst and Calm. Drag graph nodes or hold Shift over the graph to magnify it. Use the expand control to inspect a card and activate the code sample to open the interactive preview. |
| 1, 2, 3 | Select a screen in the Gallery. Switch between the live native reconstruction and original artwork. |
| C | Compare either pair of original snapshots. Drag the curtain or use the keyboard slider. |
| 4 | Open Clear Glass Studio. Change glass and focus modes, pan the scenery or select a shot. It is also available below the eight reference cases. |
| M, B, I | Jump to the matrix, compare BorderTrail modes or change the status island. |
| A, R, P, T | Start the tour, replay entrance motion, emit a signal pulse or switch theme. |

Single-key navigation yields to text editors. Escape dismisses the active overlay. Use **Cmd K** on macOS or **Ctrl K** elsewhere to search commands. Arrow keys change the selected command immediately. Enter activates it. Add Shift to Cmd or Ctrl and press **L** for appearance or **P** for playback. The motion override supplements the system Reduce Motion setting.

The showcase includes the reference [typefaces and licenses](fonts/README.md). On desktop, Chinese fallback and emoji rendering depend on the operating system. The native light field uses WGSL. The header shows measured submission rates on desktop and a simulated stream indicator for the offline preview. There is no external project link.

## Hover tilt

On Stage, scroll to case **08**. Move the pointer near a corner of the small **TILT** card. The card springs back on exit. The sample beside it moves individual depth planes. Ordinary cards track light only. Use `ProximityRimCard::tilt(true)` to opt a sample into tilt.

## Window-free checks

```sh
cargo test -p oxiview-luminous -p luminous-precision
cargo run --release -p luminous-precision -- --headless
cargo run --release -p luminous-precision -- --render target/xtask/luminous-precision-render
```

The replay exercises real pointer drag, keyboard input, layout, overlays and idle demand. The integration tests compare the actual WGSL pass against the CPU field on an available GPU. The fourteen 1440 × 920 PNGs cover the two settled themes, commands, matrix, telemetry, comparison, both glass modes, hover tilt, inspector, full-width graph, other Gallery screens and both comparison pairs. Compare frames 07 and 08 at the same pointer state. The PNGs are review artifacts. They do not update snapshot baselines.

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
