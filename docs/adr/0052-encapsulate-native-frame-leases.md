---
status: accepted
---

# Encapsulate synchronized native frame leases on the surface handle

[ADR-0047](0047-present-display-link-drawables.md) presents the drawable supplied by a window-associated `CAMetalDisplayLink` from the final render command. The first wiring kept that policy in the composition root. `oxiview-app` called `MacOsControl::metal_frames`, held the platform drawable source, and drove Metal-specific `WindowSurface` methods to render and submit. `AppWindow::with_display_sync` existed only on macOS. The composition root therefore named macOS types, and a later desktop port would have added another presenter branch in the same crate. [Crate layout](0021-crate-layout-strategic-ddd.md)

## Decision

`oxiview-base` defines the safe `NativeFrameSource` and `NativeFrameLease` traits, plus `NativeRenderObserver` telemetry. `NativeSurfaceHandle` carries an optional frame source beside the reclaimable surface owner. The platform adapter attaches that source when it creates the window endpoint. `oxiview-render-wgpu::WindowSurface` claims the lease in `prepare_frame_for` and validates, submits, or recovers it inside `render`. `oxiview-app` keeps a platform-neutral presenter: a window surface and a display-sync flag. It does not name Metal frame types.

The rendering adapter downcasts the leased resource with its existing native bindings. Scheduling and completion telemetry cross the lease through `NativeRenderObserver`, which outlives submission. No new `unsafe` is added outside the platform and rendering adapters. [Handle contract](../../crates/oxiview-base/src/surface.rs) · [Window surface](../../crates/oxiview-render-wgpu/src/surface.rs) · [Composition root](../../crates/oxiview-app/src/lib.rs) · [Reclaimable handles](0048-reclaimable-native-surface-handles.md)

## Considered Options

- **Keep per-OS presenter glue in `oxiview-app`.** The composition root would continue to borrow each platform's drawable source and call adapter-specific render methods. That matches the code that first landed with ADR-0047, but it couples the composition root to macOS types and leaves `AppWindow::with_display_sync` cfg-gated. Windows and Linux presentation would extend the same match.
- **Type-erased safe frame leases on `NativeSurfaceHandle`.** The platform publishes one optional source. The renderer owns claiming, validation, submission, and recovery. The composition root stays platform-neutral, and each adapter keeps its native types private. Downcasts stay inside the renderer that already has the matching bindings.

## Consequences

M10 continuous rendering, the M14 Windows port, and the M15 Linux port can attach their own frame sources without teaching `oxiview-app` a new drawable type. [Roadmap](../roadmap.md)

`oxiview-platform-macos` no longer exports `MetalDrawable`, `MetalFrame`, `MetalFrames`, or `MetalTimingSample`, and `MacOsControl::metal_frames` is gone. Diagnostic `MetalTiming`, `MacOsPlatform::with_metal_drawables`, `MacOsPlatform::with_metal_timing`, and `MacOsControl::metal_timing` stay available to the log viewer and Motion Lab.

`oxiview-render-wgpu` no longer exports Metal presentation types or the methods the composition root used to drive them. Synchronized and ordinary frames share `prepare_frame_for` and `render`.

`AppWindow::with_display_sync` is available on every target. The headless runner accepts it and still presents through the CPU renderer. A native presenter applies the flag when the surface can synchronize windowed presentation to scanout. The base crate gains no unsafe declaration beyond the single constructor already permitted for the native surface handle.
