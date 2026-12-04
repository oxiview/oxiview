---
status: accepted
---

# Compositing through repaint boundaries and one underlay surface per window

Date: 2026-12-04

Implements the compositing-layer concept that [ADR-0004](0004-frame-scheduling.md) and [ADR-0013](0013-external-content-compositing.md) reserved. Repaint boundaries are the deferred item from [ADR-0007](0007-single-arena-node-tree.md) and [ADR-0027](0027-z-index-stacking-contexts.md). The decision keeps [ADR-0050](0050-sample-motion-in-the-retained-tree.md)'s rule that motion and hit testing follow the retained Scene.

## Context

Both renderers currently re-encode the whole Scene and rasterize the whole window for every frame. Core already skips layout and content paint for transform and opacity changes, but the rasterization cost remains. A 3D view that runs at 120 Hz next to static UI therefore repaints the entire window. Full-window rasterization also limits M7's native list to about 116–119 FPS. Applications need two kinds of continuous content:

- **Embedded content**, such as editor viewports, model previews and 3D charts. This content is clipped, positioned by layout, animated and covered by translucent panels.
- **Immersive content**, such as full-window games and simulations. This content keeps its own presentation cadence while UI is drawn on top as a HUD or menu.

## Decision

1. **Repaint boundaries.**
   - A Scene layer node, identified by a `LayerId`, marks a repaint boundary.
   - A repaint boundary is an **isolated group** on every renderer, so the CPU and GPU agree on how blending behaves across its edge.
   - `FramePolicy::ContinuousLayer` names the `LayerId` that drives frames. While it runs, the rest of the tree skips layout and content paint.
   - External textures enter the Scene as primitives inside a layer. The GPU adapter samples them through Vello texture bindings. The CPU adapter draws the application's fallback frame or a deterministic placeholder instead.
2. **Layer cache on the GPU.**
   - The GPU adapter may cache unchanged repaint boundaries as offscreen linear textures. It then composites them with the layers that did change.
   - A cached layer is reused only while its device-pixel scale stays the same and its translation stays pixel-aligned. Any other change triggers a new rasterization. This keeps text and hairlines sharp.
   - Caching is an optimization and does not change semantics. The CPU renderer always renders the whole window, and both renderers produce the same isolated-group output.
3. **Underlay surface.**
   - A window can have at most one underlay surface. It is a separate native presentation layer placed below all self-drawn content, and the transparent UI surface sits above it. M9 uses the same structure for the sidebar material.
   - The application presents to the underlay with its own pacing, so the UI window can stay on demand.
   - Layout supplies the underlay's rectangle. When the rectangle or the window size changes, the new frame and the UI frame are committed in the same native transaction.
   - Scene clips, transforms and motion do not apply to the underlay. A backdrop blur above it falls back to a tint. Translucent UI edges over the underlay are blended by the system compositor, not in linear light.
   - Headless renders draw the fallback frame beneath the UI.

## Considered Options

- **Rasterize the whole window every frame.** This is the simplest option, and it serves as the first delivery step. On its own it leaves static UI repainting at the content's rate.
- **Give each compositing layer its own native surface.** This minimizes static-UI cost, but the Scene would have to be split into stacked surfaces, and changes that span layers would need atomic commits. It would also lose backdrop blur, linear blending and CPU/GPU parity, and each port would have to implement it again.
- **Repaint boundaries plus one underlay surface.** This option was chosen. Embedded content keeps the full semantics of UI composition, and immersive content gets independent presentation with a single, documented limitation.

## Consequences

- `FramePolicy::ContinuousLayer` carries a `LayerId`, which changes its pre-1.0 shape.
- The GPU adapter owns a texture pool, per-boundary invalidation, a memory budget and rebuild after device loss.
- The airspace limitation of [native child views](0013-external-content-compositing.md) does not apply to underlay surfaces, because the UI is always above them.
- M14 and M15 implement the underlay with DirectComposition visuals and a Wayland subsurface placed below the parent surface.
