---
status: accepted
---

# Reuse isolated surfaces at matching device-pixel phases

Date 2026-12-29. Extends [ADR-0071](0071-repaint-boundaries-and-underlay-surfaces.md)
and updates the standalone image policy in [ADR-0080](0080-scroll-placement-and-large-image-residency.md).

## Context

A scrolling glass panel combines a background, filtered sidebars, photographs
and controls. Reusing its photographs still runs the filters for every frame.
The bottom scroll offset can have a fractional part even on a 2× display.
Rounding that position changes the motion. Reusing a texture rasterized at
a different fractional offset would blur text and hairlines.

## Decision

Use [View::surface_boundary](../../crates/oxiview-core/src/ui/layers.rs) for a
self-contained rectangular panel. The Scene isolates the contents on transparent
black and applies the rectangular mask and ancestor clips when compositing the
result. Backdrop effects inside sample only their own surface. Interaction and
layout are independent of this paint choice. Ordinary repaint boundaries keep
their existing alignment requirements.

The [GPU renderer](../../crates/oxiview-render-wgpu/src/vector/surface_cache.rs)
retains the local result under its layer identity, subtree revision, scale
and exact fractional translation in device pixels. A hit moves the texture
by an integral number of pixels and reapplies the current viewport clip.
The shared layer budget remains 64 MiB by default. At most four phases are
kept per surface. A new phase or changed content requires fresh paint. The
renderer can reuse storage of the same size after the last encoded read.
It protects tiles in use by the current frame. The raster includes the input halo of each backdrop filter. A disabled or
full cache uses a temporary surface with identical sampling coordinates.
Unsupported transforms, external content, nested subtree blur and extents
over 4096 pixels use the ordinary isolation path.

An ordinary isolated source-over group containing just one image can sample
the original directly when placement prevents reuse. Standalone opaque
images use hardware sRGB decoding of RGBA8. Images with transparency keep
the premultiplied linear RGBA16F upload path. Oversized images and thumbnails
displaced from the atlas share the existing 64-entry, 64 MiB standalone
budget, accounting for the actual texture format. Each entry also pins its
immutable source pixels. The atlas ranks unpinned eviction candidates once
per batch and limits eviction work for an individual allocation to eight
entries. Large fragmented requests can spill to standalone storage before
displacing the glyph working set.

## Consequences

This trades bounded texture residency and a first render per phase for less
work while scrolling. The application must only choose a surface when its
backdrop is self-contained. A floating HUD that needs to blur arbitrary content
underneath still uses the normal backdrop filter. The CPU adapter follows the
same mask and isolation operations without a persistent GPU cache.

[GPU regressions](../../crates/oxiview-render-wgpu/src/tests/surfaces.rs)
exercise clipping, placement, revisions, scale changes, cache pressure and
painter order. The [case 09 replay](../../examples/luminous-precision/src/replay/glass_performance.rs)
also exercises real scroll limits, pointer hover and both glass states.
