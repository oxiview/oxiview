---
status: accepted
---

# Opt-in WebGPU target for Widget Gallery

Date 2026-12-29. This amends the browser exclusion in [ADR-0001](0001-goals-and-non-goals.md), the window-thread model in [ADR-0003](0003-window-threading-model.md) and the device ownership model in [ADR-0013](0013-external-content-compositing.md) for the [W0–W7 increment](../plans/wasm-webgpu.md) only.

## Decision

Allow an explicit `wasm32-unknown-unknown` build of Widget Gallery and the
probes it needs. Keep the Rust view, editor, layout, Scene, SDF and Vello GPU
paths shared. Use one browser-owned WebGPU canvas. The static document owns
the canvas and an auxiliary text input for browser composition and clipboard
events. It supplies no visible widgets. Exclude WebView, WebGL, CPU presentation
and JavaScript UI frameworks.

The browser event loop owns the reactive scope, window task, device, queue
and canvas surface. Poll locally and never block or synthesize thread safety
for DOM or GPU objects. Initialize resources asynchronously and present
before yielding the drawable callback. A replacement device gets fresh caches
while the mounted application retains its state.

## Consequences

This choice requires separate callback, loss and lifetime tests. It gives
up browsers without hardware WebGPU rather than maintaining a second renderer.
Static assets include licensed fonts. Browser toolchain checks and measured
results stay separate from desktop prerequisites, baselines and milestones.
Native behavior and distribution remain the default. Expanding the supported
application or platform scope requires a new decision.
