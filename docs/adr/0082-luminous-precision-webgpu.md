---
status: accepted
---

# Luminous Precision on WebGPU

Date 2026-12-29. The owner requested a browser version of Luminous Precision.
This expands the application scope of [ADR-0081](0081-opt-in-widget-gallery-webgpu.md)
to one more example.

## Decision

Build the [showcase](../../examples/luminous-precision/README.md) as a second
opt-in WASM library with a separate static output directory. Reuse its Rust
view tree, interactions and the browser window task. Keep the default WebGPU
build and W0–W7 verification scoped to Widget Gallery.

The Aurora pass renders the existing WGSL on the canvas device. The application
retains a texture identity, shader and uniform bytes. The renderer owns the
pipeline, bindings and texture for each device generation. A replacement device
can reconstruct the texture without a CPU readback. An inactive or unchanged
field needs no new shader pass.

## Consequences

This scope allows one local WGSL texture source in the browser. It excludes
native handles, cross-device texture sharing and worker rendering. Browser
assets include licensed font subsets and the original gallery artwork, so the
initial download is larger than Widget Gallery. The bundled Chinese coverage
is limited to the demo vocabulary. The desktop renderer and default desktop
verification prerequisites stay unchanged.
