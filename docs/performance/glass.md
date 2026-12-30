# How many overlapping glass panes can oxiview draw?

**0.0.1-beta.2 · 30 December 2026 · Apple M2 Pro · macOS 27.2 · Metal**

## Follow-up on one and two panes

The first Adaptive build still trailed Skia on one and two panes.
Removing the moving shapes in a control run narrowed the one-pane time
from 0.812 to 0.583 ms. The same control took 0.660 ms on Skia. This
pointed to fixed drawing costs before the blur.

The updated renderer draws eligible solid backgrounds as ordered
instances, submits that pass before encoding the filters, reuses bindings
between pooled textures and skips a redundant sRGB round trip on opaque
output. The blur kernel, sample positions, layer count and animation
remain unchanged. Analytic coverage can change antialiased edge pixels
even outside a pane. Complex clips, mixed brushes and Exact backdrops
keep the vector path.

### Moving backdrop at 1920 × 1200 px

Values are offscreen **P50 / P95 milliseconds**, lower is faster.
Each column is from the same retest, using all six orderings of the
three builds. This includes the preceding Adaptive implementation as
a control. Each run warmed up for ten frames and measured 80 frames
through GPU completion, with no readback or presentation. Each number
is the median of the six corresponding nearest-rank percentiles.
Scene and hardware match the [renderer comparison](#same-machine-renderer-comparison)
below. The foreground still samples every preceding pane.

| Panes | Skia Ganesh | Previous Adaptive | Updated Adaptive | P50 reduction vs Skia |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.691 / 1.027 | 0.812 / 1.164 | 0.567 / 0.788 | 18.0% |
| 2 | 0.920 / 1.794 | 1.018 / 1.934 | 0.750 / 0.984 | 18.5% |
| 4 | 1.493 / 3.783 | 1.266 / 3.990 | 0.972 / 2.734 | 34.9% |
| 8 | 2.550 / 5.469 | 1.974 / 4.631 | 1.488 / 4.281 | 41.6% |
| 16 | 6.065 / 8.348 | 3.702 / 7.386 | 3.260 / 6.613 | 46.3% |

Updated Adaptive recorded a lower P50 than Skia in all six runs at each
depth on the 2× target. The reductions use the unrounded measurements.

### Moving backdrop at 960 × 600 px

At 1×, the same 960 × 600 pt scene covers a quarter as many pixels.
The table uses the same six run orders and **P50 / P95 milliseconds**.
The final column counts runs in which Adaptive had the lower P50.

| Panes | Skia Ganesh | Updated Adaptive | P50 reduction vs Skia | Runs |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.616 / 0.959 | 0.549 / 0.727 | 10.9% | 5/6 |
| 2 | 0.826 / 1.242 | 0.727 / 0.858 | 12.0% | 6/6 |
| 4 | 1.272 / 1.864 | 0.965 / 1.328 | 24.2% | 6/6 |
| 8 | 2.211 / 4.732 | 1.524 / 3.791 | 31.1% | 6/6 |
| 16 | 5.207 / 7.708 | 3.282 / 7.628 | 37.0% | 5/6 |

### Scope and image quality

These numbers cover one solid-geometry fixture. They do not predict
performance for arbitrary text, imagery or layered desktop applications.

For the first run's final animation frame at 2×, the largest RGB
difference from Skia was 3/255 across the full frame at both one and two
panes. With the previous Adaptive build as reference, some antialiased
outline pixels changed by up to 88/255. The full-frame mean absolute RGB
change was below 0.06/255 at both depths. The solid pass uses analytic
distance coverage rather than tessellating rounded paths. The native FPS
figures and GPU counters below predate this follow-up.

## Optimized native retest

**With 16 overlapping panes and a moving backdrop, the original renderer
displayed 38.3 FPS. The updated default displayed 46.0 FPS. The opt-in
adaptive Gaussian reached 111.3 FPS and Dual Kawase reached 115.0 FPS.**
All 16 filters ran separately. Each sampled the previous panes, including
their tints and outlines.

This retest uses the same M2 Pro, 120 Hz display link, 1920 × 1200 px
window and 480 × 240 pt panes with a 16 pt sigma as the original run below.
Each cell shows **displayed FPS / P95 display gap in milliseconds**, using
the median of three 3-second windows. For each setting the first second
is warm-up. Only positive Metal presentation timestamps count toward FPS.

### Moving background

| Panes | Original | Exact | Adaptive | Dual Kawase |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 117.0 / 17.57 | 116.0 / 14.76 | 116.0 / 15.46 | 113.3 / 15.92 |
| 1 | 115.7 / 17.11 | 116.0 / 14.64 | 115.3 / 15.15 | 116.0 / 14.82 |
| 2 | 116.0 / 16.61 | 115.0 / 13.53 | 115.7 / 14.87 | 114.3 / 15.87 |
| 4 | 107.0 / 15.40 | 112.0 / 16.95 | 114.0 / 15.07 | 114.0 / 14.86 |
| 8 | 68.7 / 20.37 | 89.0 / 16.46 | 111.7 / 16.67 | 113.0 / 14.86 |
| 16 | 38.3 / 32.01 | 46.0 / 26.46 | 111.3 / 17.21 | 115.0 / 14.96 |

For 16 moving panes, the three displayed rates were 46.0 / 46.0 / 46.0
with Exact, 110.7 / 113.7 / 111.3 with Adaptive and 114.3 / 118.0 / 115.0
with Dual Kawase. Only Dual Kawase kept the median P95 gap below 16.67 ms
at that depth. No mode met the 8.33 ms interval at P95. The zero-pane
control also missed that interval. Near the refresh limit, small differences
in displayed FPS do not establish an ordering of GPU costs.

### Static background with repeated presentation

| Panes | Original | Exact | Adaptive | Dual Kawase |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 116.7 / 17.55 | 114.3 / 15.81 | 116.0 / 15.64 | 116.3 / 15.75 |
| 1 | 115.7 / 18.02 | 115.3 / 15.78 | 117.3 / 15.64 | 116.0 / 15.41 |
| 2 | 115.0 / 18.57 | 113.7 / 16.61 | 116.0 / 15.44 | 116.7 / 15.37 |
| 4 | 113.0 / 18.19 | 114.0 / 16.61 | 116.7 / 15.63 | 115.0 / 15.67 |
| 8 | 110.7 / 20.55 | 110.3 / 21.29 | 116.0 / 15.55 | 114.3 / 16.19 |
| 16 | 108.3 / 18.76 | 104.0 / 21.42 | 113.7 / 16.36 | 111.7 / 18.06 |

Static content reuses the filtered surface. This includes a slower
16-pane Exact observation than the original (104.0 versus 108.3 FPS).
The renderer is still presenting frames and updating the readout.
The three modes ran sequentially, Adaptive first and Exact last.
No thermal or long-duration conclusion follows from these short samples.

[Sampling and visual trade-offs](../adr/0085-backdrop-quality-and-shared-sampling.md)
· [Reproduction commands](../../examples/animation-fps/README.md#overlapping-backdrop-blur)

### Offscreen retest

Same UI fixture and 2× size. P50 / P95 are milliseconds from UI paint
through GPU completion, taking the median of three 60-frame runs after
10 warm-up frames. Every measured moving frame missed the isolated
surface cache. Every measured static frame hit it.

| Moving panes | Original | Exact | Adaptive | Dual Kawase |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 1.12 / 1.30 | 1.09 / 1.15 | 1.19 / 1.41 | 1.19 / 1.25 |
| 1 | 2.47 / 4.84 | 2.46 / 2.62 | 1.29 / 1.93 | 1.23 / 1.40 |
| 2 | 3.79 / 7.27 | 3.76 / 3.95 | 1.20 / 1.32 | 1.32 / 1.46 |
| 4 | 6.48 / 10.30 | 6.41 / 6.59 | 1.53 / 1.67 | 1.78 / 1.93 |
| 8 | 11.78 / 15.79 | 11.66 / 11.90 | 2.15 / 2.41 | 2.78 / 3.28 |
| 16 | 26.02 / 26.71 | 22.28 / 22.38 | 3.65 / 4.22 | 5.14 / 6.01 |

Adaptive was faster than Dual Kawase in the 16-pane completion test even
though Dual Kawase displayed slightly more frames. The two measurements
include different synchronization and scheduling costs. At 1× with four
moving panes and a small 4 pt sigma, Exact was faster (1.53 ms median
versus 1.94 ms Adaptive and 1.90 ms Dual Kawase).

### GPU observations

A separate 60-sample timestamp run at 16 moving panes and 2× gave these
median compute times in milliseconds. A dash indicates an unused stage.

| Mode | Downsample | Horizontal | Vertical | Upsample | Composite | Vello effect flushes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Exact | – | 10.382 | 8.274 | – | 0.472 | 19 |
| Adaptive | 0.430 | 0.109 | 0.110 | – | 0.325 | 2 |
| Dual Kawase | 0.764 | – | – | 1.201 | 0.422 | 2 |

The adaptive path prefilters a smaller grid and pairs neighboring taps.
Both accelerated paths can fold a compatible tint and border into the
full-resolution composite. They still copy the result into the canvas
after each pane. The logical copy volume was 56.25 MiB for Exact and
56.60 MiB for the accelerated modes including the outside edge of the
stroke. These counts exclude driver traffic. Separate pass intervals
may overlap and exclude copies, rasterization, and presentation.

### Local updates

In a separate 1920 × 1200 px offscreen replay, a 48 × 44 px translucent
marker moved under or over one stationary rectangular glass pane
(1720 × 1000 px, σ = 16 px). Each of three runs warmed up for 10 frames
and timed 60 more. Median completion time fell from 4.52 to 0.87 ms for
a small background change and from 4.48 to 0.75 ms for the foreground
when enabling the surface cache. Each measured frame used the corresponding
repair path. The renderer falls back to repainting the full surface when
the input, geometry or damage bounds do not meet its reuse conditions.
See the [repair regressions](../../crates/oxiview-render-wgpu/src/tests/surfaces.rs).

### Same-machine renderer comparison

A separate local test drove the oxiview GPU renderer and Skia Ganesh
Metal (m159.1 via skia-safe 0.159.0) on the same M2 Pro. It used the
same moving objects, geometry, 16 pt sigma, tint and outline, with one
backdrop filter per pane. Skia used a rounded clip and a
[save layer with a backdrop image filter](https://api.skia.org/structSkCanvas_1_1SaveLayerRec.html).
Both paths used a linear half-float working surface and an sRGB output.

This comparison omits the application UI tree, isolated panel cache and
HUD. It starts after generating each frame's primitive list and includes
scene updates or draw recording, submission and GPU completion. It
excludes pixel readback and display presentation. Each cell is the
median of three 80-frame runs after ten warm-up frames per run. Each
renderer ran in its own process with rotating order.

| Moving panes, 2× | Exact P50 ms | Adaptive P50 ms | Dual Kawase P50 ms | Skia P50 ms |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 2.186 | 0.790 | 0.867 | 0.681 |
| 2 | 3.516 | 0.995 | 1.096 | 0.901 |
| 4 | 6.124 | 1.190 | 1.482 | 1.459 |
| 8 | 11.400 | 1.849 | 2.305 | 2.501 |
| 16 | 21.953 | 3.222 | 4.567 | 5.485 |

At 16 panes Adaptive took 41% less time than Skia in this fixture.
The corresponding P95 values were 3.576 and 6.112 ms. Skia took less
time at one and two panes. For 16 panes at 1×, Adaptive measured
2.604 ms and Skia 4.766 ms. With blur disabled at 2×, the 16 tinted,
outlined rectangles still took about 2.04 ms on the updated analytic
path versus 0.52 ms in Skia. This workload does not establish a general
framework ranking or compare native display rates across engines.

### Image checks

A separate edge test removed the tint and outline and measured the
10–90% linear luminance transition across a black-to-white step in
physical pixels. A wider transition indicates more diffusion. The
bounded reference kernel stops growing at a radius of 64 px per axis.

| Sigma at 2× | Exact | Adaptive | Dual Kawase | Skia |
| ---: | ---: | ---: | ---: | ---: |
| 4 pt | 20.52 | 20.52 | 19.89 | 20.60 |
| 16 pt | 75.93 | 81.77 | 79.77 | 81.93 |
| 30 pt | 95.77 | 153.40 | 151.40 | 153.93 |

Matching the edge width does not guarantee identical output. At one
animation phase with 16 panes, the mean absolute RGB difference from
Skia was 3.26 channel values for Adaptive and 3.23 for Dual Kawase on
an 8-bit scale, in a 960 × 480 px center crop. Corner coverage and
the accumulated tint can differ. Use Exact when reproducing existing
bounded Gaussian images matters.

## Original measurement

With motion behind the glass, **four panes reached 107.0 displayed FPS,
eight reached 68.7 and sixteen reached 38.3**. With the backdrop held
still, the same 16-pane stack reached 108.3 FPS after warm-up.

### Displayed frame rate

The window measured 960 × 600 pt at 2× (1920 × 1200 physical pixels).
The display link reported 120 Hz throughout. Values below are medians of
three sample windows per case, including the FPS readout.
A frame gap is the time between consecutive Metal presentations.
At 120 Hz one refresh takes 8.33 ms. Even the control missed that interval
at P95, so the average rates do not guarantee smooth 120 Hz delivery.

| Panes | Static FPS | Static P95 gap (ms) | Moving FPS | Moving P95 gap (ms) | Moving P95 paint to submit (ms) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 116.67 | 17.55 | 117.00 | 17.57 | 2.63 |
| 1 | 115.67 | 18.02 | 115.67 | 17.11 | 3.47 |
| 2 | 115.00 | 18.57 | 116.00 | 16.61 | 3.77 |
| 4 | 113.00 | 18.19 | 107.00 | 15.40 | 2.37 |
| 8 | 110.67 | 20.55 | 68.67 | 20.37 | 3.90 |
| 16 | 108.33 | 18.76 | 38.33 | 32.01 | 6.75 |

At eight panes, all three moving runs averaged above 60 FPS, but the
median P95 gap exceeded a 60 Hz refresh (16.67 ms). At four panes the
median P95 gap was 15.40 ms. Paint-to-submit excludes waiting for a
drawable and subsequent GPU and display work. It cannot predict FPS alone.

#### Individual displayed FPS samples

| Panes | Static, runs 1 / 2 / 3 | Moving, runs 1 / 2 / 3 |
| ---: | ---: | ---: |
| 0 | 117.0 / 115.7 / 116.7 | 117.0 / 117.0 / 119.3 |
| 1 | 116.7 / 114.7 / 115.7 | 100.7 / 116.3 / 115.7 |
| 2 | 115.0 / 115.0 / 116.7 | 116.0 / 116.3 / 115.3 |
| 4 | 113.3 / 112.0 / 113.0 | 108.0 / 107.0 / 107.0 |
| 8 | 110.7 / 107.7 / 113.0 | 68.7 / 68.7 / 68.0 |
| 16 | 108.3 / 107.7 / 110.0 | 38.3 / 38.7 / 38.3 |

The [native sampler](../../examples/animation-fps/src/native.rs) ran all
36 cases in one window, reversing the order on the second pass and
rotating it on the third. Each case warmed up for one second, measured
three seconds and drained presentation feedback. The
[frame counter](../../examples/animation-fps/src/cadence.rs) counts
positive Metal presentation timestamps inside each window. It excludes
drawables with zero timestamps, including 54 in the first moving one-pane
sample. That sample remains in the results. Small differences between
the 0, 1 and 2 pane medians fall within the observed variation.

### What was drawn

The [Animation FPS workload](../../examples/animation-fps/src/scene/glass.rs)
draws 32 objects on three tracks, then adds 0, 1, 2, 4, 8 or 16 rounded
panes in painter order. Each pane samples the result underneath it,
including the previous panes, with a Gaussian backdrop blur (σ = 16 pt),
a translucent tint and a 1 pt outline. Each pane measures 480 × 240 pt.
Successive panes shift 6 pt right and 4 pt down. Even at 16 layers all
panes overlap the center. The zero-pane control retains the tracks, surface
and FPS readout. This is a synthetic stress test. The two blurred rails
in [Clear Glass Studio](../plans/luminous-precision-review.md#case-09-at-the-end-of-a-real-scroll)
sit side by side.

- **Static backdrop.** The objects stay fixed while the window keeps
  presenting frames. The renderer can reuse the completed stack inside
  [one isolated surface](../adr/0083-isolated-filtered-surfaces.md).
  This measures warm reuse. It excludes the cost of building the stack
  for the first time and says nothing about idle CPU use.
- **Moving backdrop.** The objects move beneath the same panes. Each change
  invalidates the surface and the renderer recomputes the stack. This is
  the relevant column for motion behind glass.

### Offscreen frame cost

The [offscreen probe](../../examples/animation-fps/src/scene/glass/tests.rs)
keeps the 960 × 600 pt viewport and tests two output sizes, 960 × 600 px
and 1920 × 1200 px. Each cell gives **P50 / P95 milliseconds**, taking
the median of three runs for each percentile. Lower is faster.

| Panes | 1× static | 1× moving | 2× static | 2× moving |
| ---: | ---: | ---: | ---: | ---: |
| 0 | 0.52 / 0.77 | 0.74 / 0.87 | 0.77 / 0.86 | 1.12 / 1.30 |
| 1 | 0.50 / 0.59 | 1.21 / 1.54 | 0.81 / 0.89 | 2.47 / 4.84 |
| 2 | 0.50 / 0.64 | 1.55 / 1.77 | 0.79 / 0.88 | 3.79 / 7.27 |
| 4 | 0.50 / 0.56 | 2.32 / 5.92 | 0.67 / 0.89 | 6.48 / 10.30 |
| 8 | 0.50 / 0.55 | 3.66 / 7.67 | 0.69 / 0.74 | 11.78 / 15.79 |
| 16 | 0.51 / 0.58 | 6.56 / 10.68 | 0.69 / 0.86 | 26.02 / 26.71 |

Each run warms up for 10 frames and times 60 more with a fixed 1/120 s
animation step. Timing starts before UI paint and ends after GPU completion.
It includes encoding and a per-frame wait, with no pixel readback or
presentation. The offscreen HUD stays fixed. The probe checks the surface
cache counters after every run. Across the measured frames, each static
run had 60 hits and each moving run had 60 misses. These timings cannot
be converted directly to displayed FPS.

#### Changing the blur width

Four overlapping panes with moving content, in P50 / P95 milliseconds.
Sigma is the standard deviation in logical points, so a 16 pt blur maps
to 32 physical pixels at 2×.

| Sigma (pt) | 1× moving | 2× moving |
| ---: | ---: | ---: |
| 4 | 2.08 / 5.99 | 3.52 / 6.11 |
| 16 | 2.32 / 5.92 | 6.48 / 10.30 |
| 30 | 2.63 / 6.38 | 6.46 / 9.15 |

At 2× the median times at 16 and 30 pt were close. This small sample
does not establish a speed advantage for the larger blur. Reducing the
stack from eight panes to four at 16 pt had a clearer effect, cutting
the median from 11.78 to 6.48 ms.

### Reproduce

The machine had 32 GB of unified memory and ran on AC power. The release
build used Rust 1.100.1 and the workspace lockfile at `99b37b1` plus the
glass diagnostic in this change. Run the [two commands](../../examples/animation-fps/README.md#overlapping-backdrop-blur)
separately from the repository root. Only the native measurement opens a
window. The original animation demo without the sweep flag has a different
workload.

The measurements describe this window, hardware and build. Pane area,
overlap, blur width, backing scale and background motion all affect the
cost. They do not establish browser performance, fullscreen rates or a
sustained thermal limit. This standalone diagnostic does not modify the
[release performance history](history.md) or any regression baseline.
