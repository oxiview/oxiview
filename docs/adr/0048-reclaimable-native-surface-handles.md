---
status: accepted
---

# Reclaim native surface resources after the last owner releases them

Amended by [ADR-0072](0072-native-view-handle-constructor.md): `oxiview-base` may also declare the unsafe `NativeViewHandle` constructor for native child views.

M1 exported a copyable Metal layer address. A copy could outlive its window, so the macOS adapter retained the layer and its hosting delegate for the lifetime of the process. M9 lets an application open and close many windows in one run. Their native resources must become reclaimable. This decision supersedes [ADR-0025](0025-owned-native-surface-handle.md).

## Decision

`NativeSurfaceHandle` in `oxiview-base` is cloneable and shares an `Arc` to a platform-owned keepalive. The base trait is a safe marker with `Send + Sync` bounds. The single unsafe constructor connects the exposed address to that owner and requires validity, synchronization and safe release across threads. Adapters keep the native types and native operations private. [Handle contract](../../crates/oxiview-base/src/surface.rs)

On macOS the owner retains the `CAMetalLayer` and its stateless hosting delegate. The local QuartzCore SDK declares `CALayer.delegate` weak. The delegate returns nil for `window`, so the pinned wgpu Metal backend's ancestor walk stops before reaching AppKit. AppKit keeps an owning handle on the main thread through display link invalidation and view detachment. It uses explicit Core Animation transactions for layer creation, attachment and detachment. An endpoint, handle clone or renderer may then be the last owner of the standalone layer and delegate. Final release can take place on that owner's thread. The native owner references neither AppKit objects nor the window queue. Controls track live windows weakly and retain only counters and opt-in diagnostic observations for post-run reads. [macOS adapter](../../crates/oxiview-platform-macos/src/macos.rs)

The window invalidates the handle at close. Stale clones continue to own native resources and cannot acquire a new renderer lease. A single lease serializes renderer use of the layer across clones. The renderer keeps its lease while replacing the wgpu surface after loss. Teardown joins drawable acquisition, discards pending textures and drops the wgpu surface before releasing the lease. Both adapters release their drawables inside autorelease pools because QuartzCore can autorelease the layer during drawable destruction. The pinned wgpu-hal 30.0.2 Metal backend disables `allowsNextDrawableTimeout` during configuration. The render adapter restores it immediately so QuartzCore can return from `nextDrawable` if the pool stays exhausted during teardown. [Renderer](../../crates/oxiview-render-wgpu/src/surface.rs) · [Acquisition worker](../../crates/oxiview-render-wgpu/src/acquisition.rs) · [Display-link drawable](../../crates/oxiview-platform-macos/src/macos/metal_frames.rs)

## Consequences

Owners can move handles between threads and must clone explicitly when handing ownership to another consumer. A second renderer gets an error while a window surface holds the lease. Close keeps the resources needed by in-flight native work alive until that work releases them. The API remains unstable until a second platform validates the boundary. [API stability](../conventions/api-stability.md)
