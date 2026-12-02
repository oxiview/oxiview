---
status: accepted
---

# Filter retained subtrees and local backdrops in premultiplied linear light

## Context

A frosted panel needs the pixels already painted behind it, including other subtrees. A blurred subtree needs a transparent surface of its own so its children can overlap before the filter runs. Both effects must follow the node's transform, rounded clips and display scale. The Scene already defines isolated groups and painter order. [Retained blending](0063-radial-sweep-gradients-and-blend-modes.md)

## Decision

`NodeKind::LayerBlur(sigma)` opens an isolated group. Its children paint onto transparent black. Clips declared inside the group mask those draws. When the group closes, the renderer filters the result, applies the clips inherited at the group boundary once, and composites over the parent. This keeps antialiased clip edges from acquiring a halo outside the clip.

`Primitive::BackdropBlur { rect, radii, sigma }` samples earlier pixels of the current isolation surface. Its rounded border box and enclosing clips limit the **write** region. The input includes the kernel's surrounding pixels, even across the panel boundary. Replacement interpolates all four premultiplied channels by mask coverage so translucent backdrops retain their filtered alpha.

The Scene accepts finite, nonnegative Gaussian standard deviations in local logical points. Zero emits no filter command or isolated surface. Both adapters use the same normalized, separable Gaussian weights. The horizontal and vertical standard deviations in device pixels are the local sigma multiplied by the lengths of the corresponding affine rows. This preserves uniform rotation and scaling and defines a device-axis approximation for shear or rotated nonuniform scale. Each pass samples up to three standard deviations, rounded up and capped at 64 physical pixels on either side. Samples beyond the render target clamp to its edge. The tap cap bounds work even for extreme finite style values.

The style properties `blur` and `backdrop_blur` default to zero and accept the same values in version 1 themes. A positive `blur` establishes a stacking context enclosing the node and its descendants. A frosted node paints its outer shadows, applies its backdrop filter and then paints its background tint, decorations and content. Motion samples interpolate both standard deviations. System Reduce Motion settles the transition. Increased system contrast or a window-level `UiTree::set_reduced_transparency(true)` selects an opaque appearance-aware surface beneath the tint. The native preference port currently reports increased contrast and Reduce Motion. Hosts with a separate Reduce Transparency signal can supply it through the window setter.

Vello GPU's `push_filter_layer` takes the content of a newly opened group as its input. Its `fill_blurred_rounded_rect` paints a blurred shape. Sampling the existing destination for a backdrop requires a readable target at that point in painter order. The GPU adapter submits the preceding Vello batch before reusing its upload storage, then uses the shared kernel for both filter types. A local panel allocates a horizontal intermediate spanning its write region and vertical halo. A rasterized coverage mask retains the geometry of transformed rounded corners and intersecting clips.

## Consequences

The CPU adapter snapshots its full current Vello isolation surface and convolves the affected tile and input halo in premultiplied linear floats. Vello's public readback yields straight sRGB8, so a CPU filter boundary incurs one conversion through that precision. The GPU adapter uses two device-side passes on RGBA16F textures. A subtree with no enclosing clip can require a full-target intermediate. Scenes with zero blur retain the ordinary render paths. [Linear color and the Scene port](0012-scene-abstraction-wgpu-vello.md)
