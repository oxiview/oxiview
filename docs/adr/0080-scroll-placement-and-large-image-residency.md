---
status: accepted
---

# Retain scroll placement and bound large image residency

Date 2026-12-28. Amends the oversized image policy in [ADR-0038](0038-vello-gpu-and-glyph-atlas.md) and preserves the pixel alignment rules of [ADR-0071](0071-repaint-boundaries-and-underlay-surfaces.md).

## Context

Scrolling a viewport used to rebuild its Scene. Even when the source pixels
were unchanged, the new subtree revisions invalidated both scenic repaint
boundaries in Clear Glass Studio. An image wider or taller than the glyph
atlas then required another conversion and upload on every frame.

## Decision

In a layered tree the viewport's own drawing and clip stay fixed. A retained
transform after the clip moves descendants, including nested clips and focus
rings. Offset changes update these placements ahead of the next paint. The
scrollbar thumb and wallpaper pan also use transforms. Content updates still
advance subtree revisions. Trees using subtree references or a native
underlay keep window-space painting for cross-viewport projections and
underlay overlap checks.

A device generation may keep up to 64 independent immutable image textures
whose width or height exceeds 1,024 pixels, with a separate 64 MiB RGBA16F
texel budget. Each key pins its original pixel allocation to prevent address
reuse. Eviction selects the least recently used entry outside the batch's
required set. An uncacheable image can still be drawn through a transient
binding. Device replacement releases all entries. Smaller images that overflow
the shared atlas retain their existing transient behavior.

## Trade-offs

Retaining source textures costs up to another 32 MiB of CPU-side RGBA8
allocation lifetime in addition to the GPU budget. This keeps the small
atlas available to glyphs and lets fractional device-pixel placements use
the original texture directly. Rounding offsets would introduce visible
jumps. Ignoring revision changes could display stale content.

The [scroll regression](../../examples/luminous-precision/src/replay/scroll.rs)
checks layer reuse and upload counts separately. Timings include GPU completion
on an offscreen target and do not measure display scanout.
