# Continuous animation FPS

**English**

Run the demo on macOS 14+ with a visible window and a Metal GPU.

```sh
cargo run --release -p animation-fps
```

The window starts with 32 moving objects on three tracks. After a successful
submission, the demo wakes its window and requests the next on-demand frame.
It samples the predicted presentation time to position the objects.
The workload uses the normal retained UI tree, text nodes, Scene and native
GPU presenter. Space pauses or resumes. Up doubles the object count and Down
halves it, within 1 to 128. An inactive, hidden or zero-sized window suspends
the animation. Returning to the window resumes from the held position if
playback was enabled.

The live panel shows successful submissions per second, actual displayed
drawables per second and the display-link refresh rate. Metal reports each
drawable ID with its presentation timestamp. A zero timestamp marks a drawable
that was never displayed. The P95 gap uses consecutive positive presentation
timestamps in sorted order. The panel updates four times per second and shows a
trailing second with a 100 ms delay for arriving feedback.

## Timed measurement

```sh
cargo run --release -p animation-fps -- --objects 128 --measure 5 --json
cargo run --release -p animation-fps -- --objects 128 --measure 5 --fullscreen --json
```

Each command opens its own window, warms up for one second, samples the
specified 1–60 seconds, collects trailing presentation feedback and closes the
window. Both rates use the same half-open interval on the backend's monotonic
clock. A warm-up submission counts towards displayed FPS if Metal timestamps
its display inside the measurement interval. The report includes physical
dimensions and backing scale, observed refresh range, submitted and displayed
frame counts, P95 display gap, P95 paint-to-submit time, and submissions which
received a zero presentation timestamp.

Fullscreen uses FIFO. In both modes the window continues dispatching input while
the renderer waits for a drawable. Paint-to-submit measures from the subsequent
application paint to submission. [Native frame pacing](../../docs/adr/0036-fifo-drawable-readiness.md)
documents this measurement boundary.

Keep the window visible, active and at a stable size for the timed run.
Interrupted runs or missing display feedback return an error. For a windowed
versus fullscreen comparison, run sequentially on the same display with the
same object count and duration. Record `pixel_width`, `pixel_height` and
`scale` for each mode because fullscreen usually changes the pixel workload.
Use matching physical dimensions when isolating the effect of presentation mode.
Results include the cost of the metrics panel.

To build a local application bundle, run `./examples/animation-fps/package-macos.sh`.
The result is `target/xtask/animation-fps/Oxiview Motion.app`.

For a visual check without a display, `cargo run -p animation-fps -- --headless`
exports two CPU-rendered PNGs 125 ms apart to `target/xtask/animation-fps/`.
Their FPS readouts stay empty.

## Overlapping backdrop blur

See the [glass performance report](../../docs/performance/glass.md) for
displayed FPS, frame gaps and offscreen timings. This diagnostic requires
a source checkout. It does not change the ordinary animation workload.

After confirming desktop readiness, run the following command on macOS.
It opens **one visible window for about 2½ minutes**. Leave it active at
its initial size. Each of 36 samples gets one second of warm-up, three
seconds of measurement and a feedback drain. The JSON array identifies
each sample by layer count, backdrop motion, blur sigma and quality. A still
backdrop is intentionally redrawn at display cadence to exercise reuse.

```sh
cargo run --release --locked -p animation-fps -- --glass-sweep --measure 3 --json
```

Use `--glass-quality exact` (default), `--glass-quality adaptive` or
`--glass-quality dual-kawase` with the sweep. Each mode keeps a distinct
filter, tint and outline per pane. Every pane samples all earlier panes.
The two accelerated modes allow approximation.

The separate GPU diagnostic requires no window. Run it by itself on a
quiet machine. It checks reuse and measures paint through GPU completion
at 1× and 2×. Each CSV line after the `glass,` prefix lists scale, layer
count, moving backdrop, sigma in points, cache hits, misses, and P50,
P95 and maximum time in milliseconds, followed by the quality name.
Set `OXIVIEW_GLASS_QUALITY` to any of the three names above for either
offscreen diagnostic. It defaults to `exact`.

```sh
cargo test --release --locked -p animation-fps glass_stack_offscreen_completion -- --ignored --nocapture
```

### GPU timestamps

This separate opt-in diagnostic uses a timestamp-capable GPU. Run the
named test alone so it can request timestamps before device initialization.
Unsupported devices fail explicitly. It measures 4, 8 and 16 overlapping
panes at 2× with moving content and a 16 pt sigma. Each depth warms up
for 10 frames before reporting 60 samples.

```sh
cargo test --release --locked -p animation-fps --features blur-profile glass_stack_gpu_profile -- --ignored --nocapture
```

Each `glass-gpu,` line lists quality, layer count, zero-based sample index,
horizontal, vertical, composite, downsample and upsample GPU nanoseconds,
then the five corresponding pass counts, logical bytes copied back into
filter attachments and Vello effect flushes. The copy count does not
measure DRAM traffic. Only differences
within a single compute pass are valid. Independent GPU passes may overlap.
The counters exclude drawing, copies and presentation. Timestamp queries
perturb scheduling, so use separate runs for wall time and displayed FPS.
