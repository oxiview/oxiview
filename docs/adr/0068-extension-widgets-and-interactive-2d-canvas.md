---
status: accepted
---

# Extension widgets and the hybrid interactive 2D canvas

## Context

`oxiview-widgets` supplies the standard Linear Precision desktop controls that general applications expect by default. Specialized visualization and developer surfaces—data charts, layered DAG topologies, node-based workflow editors, side-by-side diffs, and profiler flamegraphs—require domain-specific coordinate transforms, data decimation, graph layout algorithms, and custom painting. Bundling those domains into the default `oxiview-widgets` feature set would increase compile time and binary footprint for form and document applications, while leaving them in ad-hoc examples prevents reuse across applications and future M11 developer tools. [Component libraries plan](../plans/native-design-system-and-component-libraries.md) · [Clean Architecture invariants](0060-clean-architecture-invariants-and-pure-domain-gates.md)

## Decision

Create `oxiview-widgets-extra` as a pure-domain `context` crate (`context = "widgets"`, `role = "context"`, `pure-domain = true`) above `oxiview-core` and `oxiview-widgets`, with an empty `default = []` feature set. Group specialized 2D domains behind independent opt-in features:

- `canvas`: `Viewport2D` world-to-viewport affine camera, zoom-around-anchor clamping, adaptive grid painting, pointer/wheel pan-zoom, marquee box selection, minimap synchronization, and hybrid mounting of `Scene` vector primitives alongside world-positioned retained `UiTree` views.
- `charts`: deterministic linear and categorical scales, human-readable tick generation, Largest-Triangle-Three-Buckets (LTTB) and min-max envelope decimation for high-density series, synchronized crosshair readouts, legend visibility controls, and Linear Precision line, area, bar, scatter, donut, and sparkline views.
- `graph`: deterministic layered DAG auto-layout (`DagView`) with directional Bézier and orthogonal edge routing, plus an interactive `NodeEditor` supporting typed input/output ports, live wire dragging, embedded standard `oxiview-widgets` controls inside node cards, multi-selection group moves, and undo/redo history.
- `devtools`: `DiffView` supporting both unified and synchronized split side-by-side diff layouts with collapsible context hunks, and `Flamegraph` supporting 2D hierarchical span inspection, click-to-zoom focus, and search highlighting.

Expose `oxiview-widgets-extra` optionally through the public `oxiview` facade (`extra`, `extra-canvas`, `extra-charts`, `extra-graph`, `extra-devtools`) under `oxiview::extra` without enabling it in `oxiview`'s default feature set. Keep all layout, scale, decimation, and diff algorithms deterministic and free of ambient OS clocks or I/O so headless `vello_cpu` snapshots, missing-glyph checks, and contrast audits cover every extension surface.

## Consequences

Applications that depend on `oxiview` with default features compile zero extension modules. Consumers that opt into `extra-charts`, `extra-graph`, or `extra-devtools` pull in only the selected domain and its shared `canvas` foundation.

Sharing `Viewport2D` and `InteractiveCanvas` across charts, graphs, and flamegraphs centralizes finite-float clamping, inverse hit-testing, and Reduce Motion handling, while mounting real `UiTree` controls inside graph node cards reuses focus, keyboard navigation, and inline IME from core rather than reimplementing immediate-mode sub-widgets.
