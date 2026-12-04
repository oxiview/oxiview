---
status: accepted
---

# A native view handle constructor in oxiview-base for native child views

Date: 2026-12-04

Amends [ADR-0048](0048-reclaimable-native-surface-handles.md): `oxiview-base` may declare two unsafe constructors instead of one. Implements the native child views described in [ADR-0013](0013-external-content-compositing.md).

## Context

Some system content, such as protected video and system maps, cannot render into a texture. An application has to hand the framework a native view, for example an `AVPlayerView`. objc2 types must not appear in public APIs ([ADR-0021](0021-crate-layout-strategic-ddd.md)). `unsafe` is restricted to platform and rendering adapters, plus the single `NativeSurfaceHandle` constructor declaration in `oxiview-base`. Workspace examples cannot use `unsafe`.

## Decision

- `oxiview-base` adds `NativeViewHandle::from_macos_ns_view(address, keepalive)`. The constructor is unsafe and follows the same contract as the surface handle: the address must be valid, the keepalive owns the view, and the view is released on the main thread.
- The platform adapter places the view in the window's root view, above the self-drawn canvas. It synchronizes the view's frame, visibility and rectangular clip with the presented frame.
- The new adapter crate `oxiview-media-macos` creates an `AVPlayerView` and exposes owned playback controls. It serves the M10 demonstration and later becomes the playback adapter for the design system's media wave.
- The headless backend records the geometry, visibility and focus of each child view instead of rendering it.
- In the change that introduces the constructor, update `AGENTS.md`, the [unsafe conventions](../conventions/unsafe-panic-errors.md), the [style guide](../conventions/style-guide.md) and the surface boundary gate.

## Considered Options

- **Re-export `Retained<NSView>` from a macOS-only facade module.** No new unsafe declaration would be needed, but this would add a second third-party exception in addition to [ADR-0070](0070-public-wgpu-through-the-gpu-feature.md)'s wgpu.
- **Offer only framework-defined child view kinds.** No arbitrary native views would enter the framework, but applications could not embed system content that the framework has not anticipated.
- **A second base constructor.** This option was chosen. It mirrors the existing surface handle contract and keeps native types private to adapters.

## Consequences

- Native child views remain above all self-drawn content. Self-drawn overlays that intersect one report a diagnostic, and the API documentation states this airspace limitation.
- Pointer and keyboard focus can move into a native child view and back out again. Native views hold their own IME state.
