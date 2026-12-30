---
status: accepted
---

# Make backdrop quality and shared sampling explicit

Date 2026-12-30. Extends [ADR-0064](0064-layer-and-backdrop-gaussian-blur.md)
and [ADR-0083](0083-isolated-filtered-surfaces.md).

## Context

An overlapping pane samples earlier glass, including the preceding tint
and outline. Replacing a sequence of filters with one sample of the original
background changes the result. A separate issue is the cost and truncated
support of a wide Gaussian on high-density displays. At 2×, a 30 pt sigma
would need 180 neighbors per side to reach three standard deviations.
The existing kernel stops at 64.

## Decision

Keep the existing bounded kernel for ordinary backdrop draws, masked
backdrops and layer blur. The default style uses `BlurQuality::Exact`.
Exact refers to that reference kernel, including its radius limit.

Applications may choose a different `Style::backdrop_quality` in Rust.

- `Adaptive` filters a box-prefiltered grid with separable Gaussian
  weights. Linear sampling combines neighboring taps. The filter adjusts
  its variance for reduction and reconstruction. The grid follows physical
  pixel coordinates within the isolation surface.
- `DualKawase` uses a box prefilter, weighted downsampling and upsampling.
  The GPU uses the adaptive Gaussian for unequal axis sigmas. It can
  produce different highlights or edges from a Gaussian.
- Both opt-in methods cap device sigma at 256 px. Small or strongly
  anisotropic filters use the direct Gaussian. The CPU uses a wider
  Gaussian reference with support up to 768 px per side. It does not
  reproduce the GPU approximation pixel for pixel.

`Primitive::BackdropGroup` explicitly samples the preceding content once,
through the union of its rounded panes. Clipping limits the output.
Separate primitives preserve the cascade. A single accelerated pane may
fuse matching solid tint and stroke draws into full-resolution reconstruction
when their transforms, coverage and clips permit it.

For opt-in wide filters, the first batch of solid rounded fills and
strokes can use an instanced render pass on a complete local attachment.
It preserves painter order and blends in premultiplied linear light.
Analytic edge coverage also affects visible pixels of those shapes outside
the filter. If any shape requires a partial clip, an unsupported transform
or a complex brush, the whole batch uses Vello.

The GPU may restore saved pixels underneath small foreground updates on
an isolated surface. It must compare all earlier draws, including the
filter, clip stack and transforms. A moving backdrop invalidates that
reuse. Saved texels count against the layer cache budget. When a
surface with a sampling halo exceeds half that budget, render the full
halo into scratch storage and retain only the clipped rectangle. This
leaves room for another pixel phase when both output rectangles fit.

For a small change under a single bounded Gaussian, a flat surface of
pixel-aligned solid rectangles may replay the affected region. The union
of old and new damage grows by one filter radius for output, then by
another for input. Repaint the complete surface when the output crosses
the pane boundary, the input crosses the canvas or the input covers
more than half the canvas.

## Consequences

The faster paths trade exact edge coverage and sampling for lower GPU
work. Grouping distant panes filters the space between them, so keep
groups local. Never infer a shared group solely from matching blur radii.
Keep metrics for static reuse separate from dynamic recomputation, and
record quality alongside timing. GPU timestamp queries are diagnostic
only and remain opt-in. See the [measurement procedure](../../examples/animation-fps/README.md#overlapping-backdrop-blur).
