# Luminous Precision native showcase

A native Rust workbench for the opt-in [Luminous Precision](../../docs/conventions/luminous-precision.md) components. It uses a shared GPU device for the Aurora field and a CPU fallback for offscreen previews. The charts, pass costs and rolling metrics use simulated data. The 120 Hz label describes the sample timeline.

## Views and input

| Key | View | Try it |
| --- | --- | --- |
| 1 | Stage | Drag the hue slider, scrub the chart, select a spring profile or open a card inspector. Drag graph nodes and hold Shift over the graph to magnify it. Scroll down to the nine optics and motion examples. |
| 2 | Gallery | Select Telemetry to switch between Live, Burst and Calm signals. Controls shows the simulated pass list. |
| 3 | Compare | Drag the divider or focus the slider and use the arrow keys. Both halves keep the same content coordinates. |
| 4 | Glass | Switch between frosted and clear glass, change focus mode, pan the scenery or select a shot. |

Use **Cmd K** on macOS or **Ctrl K** elsewhere to search commands. Arrow keys change the selected command immediately. Enter activates it and Escape closes the panel. Add Shift to Cmd or Ctrl and press **L** for appearance or **P** for playback. The motion override supplements the system Reduce Motion setting.

## Hover tilt

In Stage, scroll to **08 · Hover tilt and multi-plane parallax**. Move the pointer near a corner of the small **TILT** card. The card springs back on exit. The sample beside it moves individual depth planes. Ordinary cards track light only. Use `ProximityRimCard::tilt(true)` to opt a sample into tilt.

## Window-free checks

```sh
cargo test -p oxiview-luminous -p luminous-precision
cargo run --release -p luminous-precision -- --headless
cargo run --release -p luminous-precision -- --render target/xtask/luminous-precision-render
```

The replay exercises real pointer drag, keyboard input, layout, overlays and idle demand. The integration tests compare the actual WGSL pass against the CPU field on an available GPU. The eleven 1440 × 920 PNGs cover the two settled themes, commands, matrix, telemetry, comparison, both glass modes, hover tilt, inspector and full-width graph. Compare frames 07 and 08 at the same pointer state. The PNGs are review artifacts. They do not update snapshot baselines.

## Native review

After confirming desktop readiness under the [repository rules](../../AGENTS.md), launch the workbench with `cargo run --release -p luminous-precision`. Set `OXIVIEW_FRAME_STATS=1` for diagnostic submission rates printed to stderr. The sample window spans at least two seconds and can include pauses. Submission counts do not confirm scanout or input latency.

## Case 09 scroll regression

Run the following test with an available GPU. It does not open a window.

```sh
cargo test --release -p luminous-precision --lib scrolling_glass -- --nocapture
```

The test warms the embedded Clear Glass Studio, then sends 24 wheel events
in both directions on a 2880 × 1840 offscreen target. Each step must move the
viewport. Both scenic layers must hit on every aligned step, with no new
rasterizations or large image uploads. A separate half-device-pixel check
requires direct drawing with the resident images and a cache hit on return
to an aligned position.

The report includes p50 and p95 wall time from wheel input through GPU
completion. To enforce a machine-specific p95 ceiling, set
`OXIVIEW_SCROLL_09_P95_MS` to a positive number of milliseconds. Without a
ceiling the test enforces the deterministic cache checks and reports timing
for comparison. See [ADR-0080](../../docs/adr/0080-scroll-placement-and-large-image-residency.md).
