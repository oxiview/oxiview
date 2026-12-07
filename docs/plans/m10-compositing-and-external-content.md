# M10 — Compositing and external content

M10 lets an application put GPU content and system views inside its native windows without giving up on-demand rendering for the rest of the UI. The new Compositing Lab demonstrates three cases:

- a windowed 3D viewport that layout clips, moves and animates under translucent panels;
- a full-window game mode whose HUD sits above an independently paced 3D scene;
- a local video playing in a native player view.

The lab runs on macOS and in headless replay, and the same examples join the [oxiview-ui-design](../../examples/oxiview-ui-design/README.md) showcase. [Roadmap](../roadmap.md) · [Frame scheduling](../adr/0004-frame-scheduling.md) · [External content](../adr/0013-external-content-compositing.md) · [M9 acceptance record](m9-multiple-windows-and-desktop-services.md#acceptance-record)

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| 1. Public GPU access | Add the opt-in `gpu` facade feature with `GpuContext`, application-declared device requirements and device-generation notification ([ADR-0070](../adr/0070-public-wgpu-through-the-gpu-feature.md)). Admit `wgpu` only through `oxiview::gpu` in the style gate and `xtask/layers.toml`. | A consumer without `gpu` resolves no wgpu types. A consumer with `gpu` creates a texture on the shared device. An unsatisfiable requirement returns a typed error before the first window opens. Simulated device loss increments the generation, notifies every holder and rejects textures from the earlier generation. |
| 2. Continuous frame policies | Give `FramePolicy::ContinuousLayer` a `LayerId` and let applications set a window's policy. Keep display-timed frames flowing on macOS while a continuous policy is active, and emit virtual vsync frames in headless. | Headless tests deliver one frame per vsync for both continuous policies, then return to zero frames after switching back to on-demand. While a layer is continuous, layout passes and content paint counts stay unchanged outside that layer. The M1 idle gates and the existing scoped baselines still pass. |
| 3. Repaint boundaries | Add the Scene layer node and a builder entry point for repaint boundaries. Render a repaint boundary as an isolated group on both renderers, and keep hit testing at displayed geometry ([ADR-0071](../adr/0071-repaint-boundaries-and-underlay-surfaces.md)). Add `cargo xtask bench --m10` with a continuous-layer workload over a static, text-heavy UI, and teach the confirmation hook that `--m10` is window-free. | A CPU snapshot and a GPU offscreen render of nested isolated boundaries with blend modes, clips and opacity agree within the GPU tolerance. Hit tests through transformed boundaries match the painted result. The `--m10` scope reports core time per frame and GPU frame time for full-window rasterization. The owner sets the step 5 GPU budget from this measurement. |
| 4. External textures | Add an external-texture primitive that the application fills in two ways. A frame callback runs on the window thread inside the frame turn with `GpuContext` and a target texture. A producer thread publishes into a triple buffer, and composition samples the newest complete frame. Sample these textures through Vello texture bindings, declaring sRGB or linear encoding. On the CPU renderer, draw the application's fallback image or a deterministic placeholder. | GPU offscreen renders of a texture under clip, transform, opacity and a backdrop blur match the CPU rendering of the same fallback image within tolerance. Triple-buffer tests cover the newest-frame rule, a slow producer and a stale generation. Publishing to an on-demand window requests exactly one frame. The placeholder is pixel-stable in a snapshot. |
| 5. GPU layer cache | Cache unchanged repaint boundaries as offscreen linear textures and composite them with changed layers. Reuse a cached layer only while its device scale stays the same and its translation stays pixel-aligned. Enforce a memory budget with eviction, and rebuild after device loss. | Cached and uncached renders of the same frames are identical within tolerance through scrolling, fractional moves and scale changes. Under `--m10`, the continuous-layer workload meets the owner's GPU budget from step 3 (`<= 2.5 ms` per GPU frame, down from `2.863 ms` uncached on the quiet machine). Device-loss tests rebuild the cache without stale content. |
| 6. Underlay surface | Give a window at most one underlay surface: a separate Metal layer below the transparent UI surface, presented by the application at its own pacing through `GpuContext`. Commit rectangle and window-size changes in the same native transaction as the UI frame. Fall back to a tint for any backdrop blur above the underlay. In headless, draw the fallback frame beneath the UI. Register the `m10_compositing_probe` crate example in the confirmation hook. | A native probe confirms underlay presentations at the display rate while the on-demand UI submits zero frames. During live resize and while a layout change moves the rectangle, the underlay and the UI frame stay aligned. A headless snapshot shows the HUD composited over the fallback frame. |
| 7. Native child views | Add `NativeViewHandle` ([ADR-0072](../adr/0072-native-view-handle-constructor.md)) and a native view node. The macOS adapter places the view above the canvas and keeps its frame, visibility and rectangular clip in step with the presented frame. Hand pointer and keyboard focus to the native view and back. Report a diagnostic when a self-drawn overlay intersects a native view. Add `oxiview-media-macos` with an `AVPlayerView` adapter and owned playback controls, plus a short HEVC fixture generated with `ffmpeg` and committed with its command. Update the unsafe rules, the style guide and the surface boundary gate in the same change. | Headless tests record geometry, visibility, clipping inside a scroll viewport, focus traversal into and out of the view, and the overlap diagnostic. The native probe scrolls and resizes the player without a frame of lag, moves focus in and out with Tab, and plays, pauses and seeks the fixture. Verification needs no `ffmpeg`. |
| 8. Fullscreen latency | Measure fullscreen input-to-pixel latency under continuous window rendering, using Metal presentation timestamps. Report the windowed comparison alongside it. | The native run reports measured fullscreen and windowed input-to-pixel distributions with no predicted values. After owner confirmation, the fullscreen result becomes the machine baseline that later comparisons gate on. |
| 9. Deliver a working application | Ship the Compositing Lab. It has a windowed 3D viewport inside a repaint boundary, translucent panels and M8 motion, a full-window game mode on the underlay with a self-drawn HUD, and a video panel using the media adapter. Drive the same journey through headless replay. | Run the headless replay and the lab's snapshots, the native smoke and probes, `--m10` and the full local verification suite. Record actual results below. |
| 10. Showcase in oxiview-ui-design | Add a bilingual 3D & External Content section to [oxiview-ui-design](../../examples/oxiview-ui-design/README.md), alongside the 2D Lab. It has pages for the windowed 3D viewport, continuous frame policies, full-window game mode with a HUD and the native video panel, each with copyable Rust snippets. The media adapter is linked only on macOS. Leaving a page restores on-demand rendering and pauses the player. | The headless replay visits every new page in EN and 中文 and in Light and Dark, and `--render` exports review PNGs that show fallback frames. In a native run, each page shows live content. After leaving a page, the window settles to zero frame requests. |

## Execution model

```mermaid
flowchart LR
    main["Main thread · native child views and transactions"]
    win["Window thread · scheduler, core paint, frame callback"]
    producer["Application producer thread"]
    gpu["Process-wide GPU device · GpuContext"]
    ui["UI surface · layer cache and composition"]
    underlay["Underlay surface · application pacing"]
    win -->|"layout rectangles"| main
    win -->|"frame callback textures"| gpu
    producer -->|"triple-buffer publish"| gpu
    win --> ui
    producer --> underlay
    ui --> gpu
    underlay --> gpu
```

The window thread still owns scheduling, layout and paint for each window. Under a continuous policy, the scheduler takes display-timed frames without demand from the tree. A continuous layer refreshes only its own boundary and leaves the rest of the tree unchanged. Frame callbacks run inside the frame turn, so their textures match the UI frame they are composited into. A producer thread publishes complete frames that the next composition samples, or it presents directly to an underlay surface with its own pacing. Every GPU submission goes through the shared, serialized device. [Window threading](../adr/0003-window-threading-model.md) · [Native frame leases](../adr/0052-encapsulate-native-frame-leases.md) · [Public GPU access](../adr/0070-public-wgpu-through-the-gpu-feature.md)

Repaint boundaries and external textures stay inside the Scene, so clips, transforms, motion, hit testing and headless rendering behave as they do for other content. The underlay and native child views live outside the Scene. Layout supplies their rectangles, and the main thread applies those rectangles in the same native transaction as the UI frame. The underlay sits below all self-drawn content. Native child views sit above it, with the airspace limitation documented in their API. [Compositing decision](../adr/0071-repaint-boundaries-and-underlay-surfaces.md) · [Native view handles](../adr/0072-native-view-handle-constructor.md)

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Continuous window and layer policies | Display-timed frames from the view display link or the Metal display link | Virtual vsync frames | Scheduled for M14 / M15 |
| Repaint boundaries and layer cache | Isolated groups, with GPU caching of unchanged boundaries | Isolated groups rendered in full on the CPU | Scheduled for M14 / M15 |
| External textures | Sampled from the shared wgpu device | Fallback image or deterministic placeholder | Scheduled for M14 / M15 |
| Underlay surface | Metal layer below the transparent UI layer | Fallback frame beneath the UI | DirectComposition visual / Wayland subsurface in M14 / M15 |
| Native child views | NSView above the canvas, synchronized with presented frames | Recorded geometry, visibility, clip and focus | Child HWND / Wayland subsurface in M14 / M15 |
| Fullscreen latency measurement | Metal presentation timestamps | Not applicable | Scheduled for M14 / M15 |

Applications can query support through `Capabilities`. Video decoding, audio output and DRM stay inside the system player owned by the media adapter. Self-drawn PDF, audio and video components remain in the design system's media wave. [Design system delivery](native-design-system-and-component-libraries.md#delivery-sequence)

## Verification

Ordinary verification is window-free and includes the Compositing Lab and oxiview-ui-design replays. Run the following from the workspace root. The macOS probe, the native smoke, the fullscreen latency run and a native oxiview-ui-design session open windows and require owner readiness under the [engineering conventions](../../AGENTS.md). Only a human-approved recording may establish performance baselines or accept snapshots. [Performance conventions](../conventions/testing-performance.md) · [Pixel snapshots](../conventions/testing-snapshots.md)

```sh
cargo run --release -p compositing-lab -- --headless
cargo run --release -p oxiview-ui-design -- --headless
cargo xtask bench --m10
cargo xtask verify
```

```sh
cargo run --release -p oxiview-platform-macos --features diagnostics --example m10_compositing_probe -- --run
cargo run --release -p compositing-lab -- --native-smoke
cargo run --release -p compositing-lab -- --fullscreen-latency --json
cargo run --release -p oxiview-ui-design -- --native-smoke
cargo run --release -p oxiview-ui-design
```

## Acceptance record

The owner signed off on M10, its five pixel snapshot baselines, and its three performance baselines on December 7, 2026.

| Exercise | Observed result |
| --- | --- |
| Compositing Lab headless replay & offscreen GPU checks | The release replay exercised all three modes (`3D viewport`, `Game mode`, `Video panel`) in Light and Dark appearances. It confirmed vsync frame delivery without static-shell relayout under `ContinuousLayer`, mid-flight spring retargeting and Reduce Motion settlement, straight-sRGB CPU underlay composition beneath the HUD (`1` UI submission per HUD edit), video scroll clipping and `Tab` / `Shift+Tab` focus handoff, and **0** frame events and **0** UI submissions across 120 idle display intervals. Offscreen GPU rendering confirmed that rotating the camera refreshed the `FrameTexture` while reusing static chrome from the GPU layer cache. [Headless replay](../../examples/compositing-lab/src/replay.rs) · [GPU texture & cache test](../../examples/compositing-lab/src/drawing_tests.rs) |
| Native macOS probe & Compositing Lab smoke | `m10_compositing_probe` confirmed display-rate `UnderlaySurface` presentations while the `OnDemand` UI submitted zero frames, transaction-aligned live resize and layout moves, `AVPlayerView` scroll clipping, `Tab` focus handoff, and local HEVC playback. `compositing-lab --native-smoke` observed positive Metal presentation timestamps on the continuous 3D layer, **30** independent underlay presentations during a quiet HUD interval, live HEVC playback and exact 1 s seek, and **0** UI submissions and **0** frame events over 3 idle seconds. [macOS compositing probe](../../crates/oxiview-platform-macos/src/macos/m10_compositing_probe.rs) · [Lab native smoke](../../examples/compositing-lab/src/native.rs) |
| `oxiview-ui-design` showcase | Added the bilingual (`EN` / `中文`) **3D & External** portal with four interactive pages (`Windowed 3D Viewport`, `Continuous Frame Policies`, `Full-Window Game Mode & HUD`, `Native Video Panel`) and copyable Rust excerpts, linking `oxiview::media` only on macOS. Headless replay exercised all 16 page × locale × appearance combinations, audited 94 English and 31 Chinese routes for glyph completeness and `1280×840` / `980×720` containment, exported 8 review PNGs with fallback frames, and verified zero-frame page exits. `oxiview-ui-design --native-smoke` confirmed live Metal 3D, independent underlay, and AVKit HEVC playback across all four pages and **0** frame events and **0** UI submissions after leaving each page. [Showcase module](../../examples/oxiview-ui-design/src/compositing.rs) · [Headless replay](../../examples/oxiview-ui-design/src/replay/compositing.rs) · [Showcase native smoke](../../examples/oxiview-ui-design/src/native.rs) |
| Window-free `--m10` layer-cache benchmark | On the Apple M2 Pro (`macos-8a09e0b60732277a`), caching unchanged repaint boundaries as offscreen `Rgba16Float` textures (64 MiB LRU budget) reduced `m10/continuous_layer_gpu_frame` from `2.863 ms` uncached to `1.520 ms` (`1.717 ms` recorded baseline, `1.594 ms` in final verification, within the owner's `<= 2.5 ms` budget), with `m10/continuous_layer_core_frame` at `1.066 µs` (`1.055 µs` in final verification). Device-loss tests verified clean cache rebuilds without stale content. [Benchmark](../../benches/m10.rs) · [Cache parity](../../crates/oxiview-app/tests/m10_layer_cache.rs) · [Device-loss rebuild](../../crates/oxiview-app/tests/m10_layer_cache_loss.rs) · [Machine baseline](../../perf/baselines/macos-8a09e0b60732277a.json) |
| Fullscreen & windowed continuous latency (`--m10-fullscreen`) | Measured 120 phase-swept synthetic AppKit pointer moves per stage on the 120 Hz primary display (`refresh_interval_ms = 8.333 ms`) under `FramePolicy::ContinuousWindow`, matched to `MTLDrawable.presentedTime` with no predicted values. At baseline recording, fullscreen `input-to-pixel` measured `p50 = 36.578 ms`, `p95 = 40.581 ms` (`4.87` frames), `max = 40.861 ms` (`paint-to-submit p95 = 1.586 ms <= 8.333 ms`) alongside windowed `p50 = 37.537 ms`, `p95 = 43.995 ms` (`paint-to-submit p95 = 1.881 ms`); the follow-up comparison measured fullscreen `p95 = 39.529 ms` (`paint-to-submit p95 = 1.565 ms`) and passed the 15% threshold. [Latency probe](../../examples/compositing-lab/src/measurement.rs) · [Gate validator](../../xtask/src/bench/fullscreen.rs) · [Machine baseline](../../perf/baselines/macos-8a09e0b60732277a.json) |
| Pixel snapshots | The owner accepted five M10 CPU snapshot baselines: nested repaint boundaries, the deterministic external-texture placeholder, the HUD over an underlay fallback, and the Compositing Lab windowed 3D viewport and game underlay HUD. All five pass in `cargo xtask verify`. [Nested boundaries](../../crates/oxiview-app/tests/snapshots/m10-nested-repaint-boundaries.png) · [Texture placeholder](../../crates/oxiview-app/tests/snapshots/m10-external-texture-placeholder.png) · [Underlay HUD](../../crates/oxiview-app/tests/snapshots/m10-underlay-hud.png) · [Lab 3D viewport](../../examples/compositing-lab/tests/snapshots/m10-windowed-3d-viewport.png) · [Lab game HUD](../../examples/compositing-lab/tests/snapshots/m10-game-underlay-hud.png) |
