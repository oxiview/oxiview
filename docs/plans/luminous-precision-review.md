# Luminous Precision review and repair plan

**Decision on 2026-12-28 — hold visual acceptance.** The main view clips the content it is supposed to demonstrate. Several inputs change state without changing the rendered result. Two engine paths lose descendants. Resolve those failures before tuning the lighting or recording performance claims.

## Scope and evidence

The findings and follow-ups below retain the page and image numbers from
each review. The [current export list](../../examples/luminous-precision/README.md#window-free-checks)
uses frame 06 for Main Stage in Simplified Chinese. The comparison curtain
and its two exports have since been removed.

Reviewed stages 1–8 on `feat/luminous-precision`, from `d5712a3` (exclusive) through `87ed4fe`. All line numbers below refer to **87ed4fe**. Paths starting with `example/` are relative to [the showcase source](../../examples/luminous-precision/src/). Paths starting with `pack/` are relative to [the component source](../../crates/oxiview-luminous/src/). Other crate paths start at the repository root.

- **Images** refer to the numbered 1440 × 920 CPU exports from `cargo run -p luminous-precision -- --render target/xtask/luminous-review`. Frames 01–08 were byte-identical to the original local exports after isolating tilt. They are reference observations, not approved pixel baselines.
- **Probes** are additional window-free checks against the local tree. The reproduction steps below describe temporary probes, separate from the checked-in tests. The two rim tests and the case 08 replay are now checked in.
- **Source** indicates a traced implementation path. Native presentation, frame pacing, platform font differences and visual parity with a separate design reference remain unverified. The [delivery plan](luminous-precision-visual-pack.md) has no completed native acceptance record.
- **P0** blocks acceptance because content, input or a library contract fails. **P1** affects usability, fidelity or truthfulness of the demonstration. **P2** covers finish and unmeasured costs. The gates below refer to the [review checklist](../../.agents/skills/review-checklist/SKILL.md) and [visual specification](../conventions/luminous-precision.md).

## Fixed in this review

**Hover geometry · UI motion gate.** `pack/rim_card.rs:43,87–153` gave every card a spring and applied skew and translation to its entire subtree. It also reset the transform on each move before sampling the next frame. Ordinary cards now track light only and install no tilt driver. The main Commit Frame button no longer pulls toward the pointer. Only the compact **TILT** sample inside case 08 opts in. Its neighboring four-plane sample is independent. Image 09 shows the hover with fixed ancestors. Tests cover both appearances, exit, idle demand and Reduce Motion during motion.

## P0 findings

| ID and gate | Evidence and impact | Repair and acceptance test |
| --- | --- | --- |
| 01 · UI layout | **Images 01, 04 and probe.** `example/stage_view.rs:507–609,762–815` grows wrappers while the inner cards size to content. The left card ends at x≈296 and the next starts at x≈672. The inspect button covers the title and the HUD is clipped. The DAG has 257 pt of inner width for nodes reaching x=792 (`pack/signal_dag.rs:74–79`, `pack/signal_dag/render.rs:10`). | Make cards fill their tracks. Put chart and scope on one row at wide sizes, then the graph across the full width. Stack at smaller sizes and reflow graph nodes using measured bounds. Reserve header space for inspection. Test every node and HUD inside its clip, 16 pt gutters, and no button/title intersections. |
| 02 · UI appearance and RO-RS-2 | **Image 02 and pointer probe.** `example/stage_view.rs:22–103,481`, `example/app.rs:43–60`. The root captures the initial canvas. Light still has black gutters after 70 frames. A hue change replaces the header, body and overlays, including the slider under capture. Starting at 239°, press (890,310) and drag through x=935, 1100, 1290. The values were 244°, 244°, 244°. | Bind the root canvas and update paint on retained controls. Keep scroll, focus, selection and capture on theme/hue changes. Replay that drag through release and assert increasing hue, stable node identities and a light canvas. Capture entrance and settled frames separately. |
| 03 · UI contrast | **Images 07–08.** `pack/primitives/clear_glass_studio/driver.rs:220–229` uses the same pale inactive labels over different wallpapers. Observed contrast bounds for Inbox drop from 5.44 to 2.08 and for Overview from 5.24 to 1.66. The latter is hovered in 08. The label becomes hard to read precisely where the glass clears. | Put a local shade or adaptive foreground behind navigation copy while preserving translucency elsewhere. Check a minimum 4.5:1 for secondary labels after compositing across presets, hover, focus and pan. Compare the same hover state in both modes. |
| 04 · Scene and pixel gate | **CPU probes.** In `crates/oxiview-app/tests/luminous_precision_pixels.rs:73–155`, move each colored background into an equally sized child of a transparent parent. Keep the mask or reference on the parent. Mask center alpha is 255 instead of ≈128. Lens pixel (40,20) is transparent instead of green. `crates/oxiview-core/src/ui/composition.rs:130–137`, `paint/stacking.rs:197–220` flatten ordinary descendants outside the group used by `paint/drawing.rs:164–176,293–307`. This affects the command list and DAG loupe. | Isolate mask roots and referenced subtrees while preserving paint order. Invalidate cached groups when references change. Add the two child fixtures on CPU and GPU, including retained repaint and removal. Keep the existing leaf tests. |
| 05 · Cycle safety | **Probe.** Create siblings A and B, set A to reference B with the identity transform, then call `reparent(A, B, 0)`. It returns success. `crates/oxiview-core/src/ui/arena.rs:386–445` misses the reference edge checked at installation by `mask_and_ref.rs:90`. | Validate the proposed tree and reference graph before mutation. Reject with a cycle error and verify the original parent, sibling order and reference survive. |
| 06 · Panic-free library and RO-RS-6 | **Probe.** `pack/comet.rs:203,293–295`. For a 100 × 50 rect and phase 0.1, `CometTrailOptions::default().tail_fraction(f64::NAN)` reaches a clamp with NaN as its upper bound and panics. | Validate all fractions before computing dependent bounds in `comet_primitives`, including direct field writes. Test NaN, infinities, reversed spans and valid endpoints. Return a documented error or finite fallback. |
| 07 · RO-RS-2 and RO-RS-7 | **Pointer probes.** After idle, click Profiler or Preset 2 and advance two seconds. The island reports Profiler but stays 152 × 36 instead of 316 × 74. The scramble target changes but its displayed text remains scrambled. `pack/primitives/dynamic_island.rs:352–370`, `text_transitions.rs:358–390` use stale time and bypass the wake path. `progressive_blur.rs:291–322` has the same missing wake. | Route real button activation and handles through one command using the input timestamp and actual motion policy. Wake the owning driver. Test pointer and keyboard after idle and assert the visible text, size or pixels, then settlement. |

Contrast bounds above use the brightest and darkest pixel luminances inside inclusive boxes (128,342)–(164,359) and (128,271)–(177,288), with sRGB linearization and the 0.05 offset. They describe these rasterized crops. Formal acceptance should use the actual foreground and composited background at each label.

## P1 findings

| ID and gate | Evidence and impact | Repair and acceptance test |
| --- | --- | --- |
| 08 · UI navigation | **Images 01, 04 and probe.** `example/stage_view.rs:110–159,165–239` packs a brand, four long tabs, power status and actions into one row. Even at 1440 pt the labels wrap, including single Chinese characters. The initial selected thumb is only 2 pt wide. `pack/controls/segmented.rs:123,157–170,348–390` initializes from potentially empty pre-layout bounds. | Shorten navigation labels, move technical copy into the page, collapse secondary actions when narrow and measure the thumb after layout and on resize. Check that the first option is outlined before input. |
| 09 · UI commands | **Image 03 and source.** Eight 38 pt rows need 304 pt. `pack/controls/command_palette/styles.rs:11–13,83–94` clips at 280 pt with no reveal in `command_palette.rs:385–406,618–625`. Row seven is cut and the inspector is out of view. `example/stage_view.rs:1034,1043` advertises shortcuts missing from `example/app.rs:580–590`. | Use a scroll viewport and reveal the selected row on keyboard or filter changes. Derive shortcut labels from bindings. Check first and last rows, search, IME preedit, repeated arrows, Enter, Escape and focus return. |
| 10 · UI overlays | **Source.** Both dialogs paint a scrim twice via overlay options and backdrop fill (`pack/controls/command_palette.rs:318–330`, `morph_dialog.rs:92–126`, `crates/oxiview-core/src/ui/paint.rs:503–520`). Two 62% layers obscure about 86%. `example/app.rs:206–210` leaves the source card mounted and visible, so opening the inspector supplies no FLIP departure to `crates/oxiview-core/src/ui/motion/flip.rs:312–356`. | Paint one scrim. Transfer source geometry explicitly or hide the source with a layout placeholder. Animate the actual overlay subtree. Verify first, middle and last bounds and opacity on open, interrupted close and Reduce Motion. Show the selected chart, scope or DAG in the inspector. |
| 11 · RO-RS-2 and data accuracy | **Images 01, 05.** The chart already mounts a scrubber (`pack/telemetry_chart.rs:317,409–410`). `example/stage_view.rs:525` and `example/gallery_view.rs:294` mount another and replace its only node handle, leaving an empty track. Separate LTTB outputs are paired by index (`pack/telemetry_chart.rs:61–69`, `telemetry_chart/render.rs:257–270,382–395`). Frame 17087 shows 0.72 ms encode. The source formula at lines 84–95 gives 1.09825 ms. | Mount one track. Use original frame IDs for both series, x positions and HUD, removing decorative offsets from measured values. Label generated data and fixed 120 Hz as simulated. Check frame 17087, endpoints and a dragged window against the source. |
| 12 · UI coordinates and RO-RS-3 | **Image 09 and source.** Beam wires float apart from the boxes. `pack/primitives/animated_beam/render.rs:39–41,107–115` supplies port coordinates to `pack/signal_dag/render.rs:113–118`, which adds another 160 × 44 pt start offset. Separately, `example/app.rs:493–495,523–525` passes a window point to a DAG-local lens. | Split port-to-port curves from card geometry. Convert to local coordinates at the active graph and handle modifier changes. Test all six endpoint pairs and lens alignment after scrolling in both views. |
| 13 · Motion and RO-RS-6 | **Probe.** Pause streaming, wait six virtual seconds, change 238° to 239°, wait six more. Style animation goes from false to true while the header says settled. `example/app.rs:349–374` only synchronizes on a live flag change. `example/stage_view.rs:682` remounts a continuously active default comet (`pack/primitives/border_trail_lab.rs:199–205,494–501`). | Initialize every mounted driver from current policy. Suppress invisible effects. Assert no frame demand after pause, theme, filters and view round trips. Distinguish a mode switch from measured FPS. |
| 14 · UI scroll and comparison | **Images 04, 06 and source.** `pack/controls/scroll_area.rs:113,120–176` updates the thumb from track events. After a 760 pt programmatic scroll it stays at the top. `example/compare_view.rs:50–61,99–158` rebuilds two panels at different widths. The divider has no drag handler. | Bind thumb span and position to viewport state and hide it without overflow. Compare matching geometry through two complementary clips. Drag the divider with capture and keep a keyboard slider. Check 5%, 50% and 95% with unchanged content coordinates. |
| 15 · UI materials | **Images 07–08 and source.** `pack/primitives/clear_glass_studio/driver.rs:17–28,44–79,266–290` stretches a 320 × 180 image over about 1012 × 216 pt and rebuilds all six images even for tint changes. Repeated jagged trees and stretched ridges dominate the glass comparison. `sidebar.rs:39–69` relies on font symbols and exposes inert buttons. | Render at destination scale with aspect-preserving crops, cache by size, preset and pan. Use native vector icons and wire actions or remove button semantics. Compare identical scenery across glass modes at 1× and 2×. |
| 16 · Optical fidelity | **Probe and source.** Dark iris at 237°, 238°, 239° jumps from #0098EF to #6E7BF2 to #0096F1. `pack/palette.rs:114–120,156–159,411–416,437–440` special-cases the CPU default and uses a different shader mapping. `pack/comet.rs:315–335` draws three constant-color spans. `pack/controls/command_palette.rs:668–673` omits the lab's localized glow. | Use one continuous accent mapping for both backends. Test neighboring hues and rendered parity. Share the arc falloff and localized glow across consumers. Inspect straight edges and corners at several phases. |
| 17 · RO-RS-7 and acceptance | **Source.** `example/replay.rs:116–119,232–247,263–285,351–358` silently skips input without an editor, checks open flags, and captures light immediately after rebuilding. The missing title and chart in 02 return after advancing frames. `crates/oxiview-luminous/tests/photometry_and_comet.rs:127–129` checks shader names. The existing pixel tests use colored leaves. | Fail on missing focus. Drive real input, assert selection and rendered results, and compare settled states at matching times. Keep a separate motion strip. Include nested CPU/GPU fixtures. Track visual approval separately from successful build checks. |

## P2 and open measurements

- **Hierarchy · UI gate.** Images 01, 05 and 06 give equal emphasis to nested borders, badges, controls and plots. `example/stage_view.rs:337–507` devotes most of the metrics row to hue. `pack/kinetic_text/odometer.rs:359–376` uses metric names for semantics only. Make one chart the visual focus, show metric labels, group less-used tuning controls, reserve space for the dock and remove redundant outlines. Check the first screen at actual size before refining glows.
- **Frame cost · RO-RS-6.** `crates/oxiview-render-cpu/src/blur.rs:230–246` reads the canvas per visible blur band. `crates/oxiview-render-wgpu/src/vector/effects.rs:265–289,429` adds mask passes and submissions. Measure CPU copies, GPU submissions, frame times and idle wakeups with the effect on and off before choosing a cache strategy. No native 120 Hz result was collected.

## Repair sequence

1. **Reproduce first.** Turn probes 01–07, 11 and 13 into failing regression tests. Split entrance and settled captures and make missing targets fail (17). Keep the original images for comparison.
2. **Restore the first screen.** Address 01–03, 08 and the duplicate track in 11. Review Dark and Light at 1024 × 768, 1440 × 920 and 1920 × 1080. These are proposed test sizes. Require readable content, stationary hover, complete graph, uninterrupted drags and stable focus.
3. **Repair the engine contracts.** Address 04–06 in separate changes with CPU and GPU fixtures. Verify cached repaint and fail-safe invalid inputs before relying on masks and references in the inspector.
4. **Connect real interactions.** Resolve 07, 09–14, including the remaining data issues in 11. Replay each task from idle with mouse and keyboard, then repeat with Reduce Motion. Check both state and presentation.
5. **Refine and accept.** Complete 15–17 and P2. Run local verification and review the offscreen frames. Obtain owner readiness before any visible native run. Record native visual and performance evidence separately. Snapshot acceptance and baseline recording require explicit confirmation.

## Implementation follow-up

The findings above describe the reviewed revision. The repair work adds the following checks and behavior.

| Findings | Changes | Verification |
| --- | --- | --- |
| 01, 02, 08, 13 | Responsive chart and scope tracks, full-width graph, reserved dock space, retained hue controls, bound root canvas, location restoration, post-layout thumbs and visibility-gated drivers | [Stage checks](../../examples/luminous-precision/src/replay/checks.rs) and [resize and appearance replay](../../examples/luminous-precision/src/replay.rs) |
| 03, 15 | Adaptive scene raster bounds, cached overscan, independent navigation shading, working vector controls and matched glass captures | [Glass tests](../../crates/oxiview-luminous/tests/stage8_clear_glass_studio.rs) and exports 07–08 |
| 04, 05 | Group descendants under masks and referenced targets, count references across changes, validate proposed parents before mutation | [Pixel tests](../../crates/oxiview-app/tests/luminous_precision_pixels.rs) and [core tests](../../crates/oxiview-core/tests/luminous_precision_core.rs) |
| 06, 16 | Check finite geometry, use a sampled exponential tail, position the command glow at the head and rotate the iris continuously around the specified swatches | [Photometry tests](../../crates/oxiview-luminous/tests/photometry_and_comet.rs) and [WGSL readback](../../examples/luminous-precision/tests/aurora.rs) |
| 07, 09, 10 | Share time-aware activation paths, reveal selected commands, keep one scrim, capture source geometry and animate the inspector inside the overlay | [Control tests](../../crates/oxiview-luminous/tests/headless_controls.rs) and [primitive tests](../../crates/oxiview-luminous/tests/stage6_primitives.rs) |
| 11, 12, 14 | Use source times for chart and HUD, remove duplicate tracks, separate curve endpoints from card positions, track the lens in local space and clip matching comparison panels without rebuilding | [Data tests](../../crates/oxiview-luminous/tests/stage5_telemetry_and_dag.rs), pointer replay, exports 05, 06 and 11 |
| 17 and P2 | Fail missing search focus, separate settled captures from entrance, simplify navigation and metric labels, limit CPU backdrop readback to the clipped region plus filter support | [Blur fixtures](../../crates/oxiview-app/tests/blur_pixels.rs) and [reproduction commands](../../examples/luminous-precision/README.md) |

The contrast checks include a conservative bound on composited navigation colors. The matched default 1440 × 920 captures gave observed light-to-dark pixel ratios around 13.47 and 8.27 for Overview and 14.56 and 9.52 for Inbox, in frosted and clear mode respectively. These are crop diagnostics, distinct from token tests.

### Native performance follow-up

The initial release build submitted about 8.5 frames/s in the default view. A local sample attributed 232 of 300 window-thread samples to converting image pixels. The offscreen studio wallpaper exceeded the atlas dimensions. Opacity-zero layers also incurred full-canvas filter work. The GPU adapter now rejects invisible clipped work before uploading or rasterizing it, skips transparent effect groups and reuses repaint boundaries for visible scenery. A [renderer regression test](../../crates/oxiview-render-wgpu/src/tests/blur.rs) checks the upload counter and the next visible sibling.

A second native launch on macOS using the same optimized executable as the final offscreen checks reported 111.1–116.0 submitted frames/s in ten consecutive two-second intervals at an 8.33 ms refresh interval. The initial run reported a 16.67 ms refresh interval, so the two sessions are diagnostic observations under different refresh conditions. Display scanout, a sustained 120 Hz target and input latency remain unverified. Native application control was unavailable for automated interaction. Input coverage comes from injected window events in the headless replay. No measurement baseline was recorded.

### Reference comparison on 2026-12-29

The window-free 1440 × 920 review used the supplied December 25 prototype
with the top-right external project link removed. Both builds place the
hero at (22, 71) and the first pair of cards at y = 369. The stage includes
the three tabs, animated field, four metric tiles, chart, spring scope,
signal graph, eight filtered cases and eight-action Dock. Case 08 confines
pointer tilt to a small sample. Case 09 and key 4 retain the glass studio.
The native inspector displays the shared-layout call and opens a live
example when activated.

The Gallery can show the supplied PNGs without reconstructing their pixels.
Its live screens use native view trees. The comparison curtain uses two
pairs of original images. The native 15-minute trace covers 108,000 samples
at 120 Hz. Labels identify WGSL and the offline simulated stream. Font
rasterization, animated phases, platform symbols and some command actions
still differ. The offline review establishes layout and interaction coverage
only. Pixel identity and native presentation remain open.

The [wheel replay](../../examples/luminous-precision/src/replay/scroll.rs)
also guards the toolbar against isolated group opacity. In a frame with
backdrop effects each such group could allocate a full-size offscreen target
despite containing only a small light or label. The toolbar now uses direct
fill and text colors. The warm 2× run observed 48 scenic hits, zero new
rasterizations and zero large uploads across 24 wheel inputs.

### Large-window performance follow-up on 2026-12-29

At 2553 × 1322 a pointer could still be inside the inspector grid when
Escape removed it. The queued Leave feedback then targeted a retired node.
The [replacement and drag replays](../../examples/luminous-precision/src/replay/stale.rs)
check the full window dispatch report, including nested command batches.
Node-scoped feedback retires with the node. Explicit invalid destinations
continue to report an error.

The [steady replay](../../examples/luminous-precision/src/replay/steady.rs)
covers 220 frames of changing telemetry, the FPS readout, the comet and a
pulse cycle without an extra layout, measurement or full Scene rebuild.
It holds the CPU light-field texture constant to model a live texture.
The GPU now bounds isolated layers in device coordinates, includes the
filter halo and recycles exact-size intermediate textures. The showcase
retains its dot fields, moves the highlights without reflow, and warms
the glass studio in scanline batches. Reduce Motion still allows input
and resizing. It cannot eliminate the draw cost of a scrolling viewport.

On an M2 Pro, agent-browser drove an isolated headless Chrome 159 session.
The same 2553 × 1322 CSS viewport, DPR 1 and WebGPU device class were used
for the old and updated builds. Each run measured the first 920 ms of
entry, about two seconds of steady animation and 88 wheel events of
66 CSS pixels each, reversing halfway through. Each measurement covers
the browser frame callback through submission. The observed callback
cadence was about 60 Hz. These numbers exclude physical presentation.

| Phase | Previous callbacks/s | Updated callbacks/s | Previous p95 callback work | Updated p95 callback work |
| --- | ---: | ---: | ---: | ---: |
| Entry | 23 | 58 | 37.2 ms | 17.0 ms |
| Steady stage | 46 | 60 | 23.4 ms | 10.9 ms |
| Wheel scrolling | 49 | 60 | 23.2 ms | 10.5 ms |

The updated build also handled fractional wheel steps of 3.25 CSS pixels
at DPR 1.25 over case 09. At 1728 × 1035 and DPR 2 the full stage scroll
reached 59 callbacks/s with 13.0 ms p95 callback work.

For the glass sidebar, a separate 1280 × 760 offscreen diagnostic at 2×
replayed 30 selection changes. In debug builds, input through UI paint
fell from 4.553 ms to 0.682 ms at p95. Input through GPU completion fell
from 23.312 ms to 17.960 ms. The updated run reused both scenic layers
on all 30 clicks. The [navigation test](../../crates/oxiview-luminous/tests/stage8_clear_glass_studio.rs)
asserts the stable layer revisions and zero new layout work.

The macOS links request the current screen's peak cadence. Identical backing
and screen notifications share one geometry handshake. The [window-free
test](../../crates/oxiview-platform-macos/src/macos/macos_tests.rs) exercises
refresh selection and backing-size changes. A live cross-display move and
sustained 120 Hz presentation remain unverified. No baseline was recorded.

### Case 09 at the end of a real scroll

The earlier aligned placement test missed an important case. With a 1440 × 920
viewport, the final scroll offset was 2443.8 logical points. At 2× it falls
between device pixels. Both photographic layers bypassed their raster cache
on every forced repaint. Even on aligned frames, the controls and filters ran
again. The embedded studio now uses one [isolated surface](../adr/0083-isolated-filtered-surfaces.md).
The first placement at a new device-pixel phase repaints the surface. Later
placements at that phase reuse the completed panel and apply the viewport
clip in its new location. Moving the glass slider or changing content still
repaints the panel.

The extended [release probe](../../examples/luminous-precision/src/replay/glass_performance.rs)
drove the same wheel deltas on the previous and updated builds on an Apple M2
Pro. It includes a GPU completion wait after every sample, so these durations
cannot establish display FPS. The table reports p95 milliseconds for 2×
offscreen targets. The final segment has 22 samples and the forced redraw
segment has 24. The idle window itself does not continuously repaint.

| Phase | 1440 × 920 before | 1440 × 920 after | 1728 × 1035 before | 1728 × 1035 after |
| --- | ---: | ---: | ---: | ---: |
| Integral scroll steps | 13.47 | 9.63 | 14.85 | 11.11 |
| Half-pixel steps | 13.94 | 9.79 | 15.35 | 11.25 |
| Scrolling the fully visible panel to the end | 14.04 | 8.17 | 15.32 | 9.27 |
| Forced redraw at the final offset | 13.27 | 7.35 | 14.51 | 8.65 |

At both sizes the final 24 forced redraws hit the full surface on every frame
with no new rasterizations or large image uploads. The 48-frame animated glass
transition had zero additional layout passes or Scene rebuilds. The button
down and up events are measured separately.

In headless Chrome, the first reveal at 1728 × 1035 exposed a separate
thumbnail allocation stall. The CPU profile showed repeated scans of a
fragmented glyph page. The revised atlas protects the current batch and
reuses standalone textures for overflow. The release replay also covered
a 1.25× display scale. No native window or baseline update was required.

### Overlapping blur follow-up

The two frosted rails in Clear Glass Studio sit beside each other. The
[stacked glass diagnostic](../performance/glass.md) measures a separate
fixture with up to 16 overlapping backdrop filters, including a moving
background that invalidates the entire filtered surface on every frame.
