---
status: accepted
---

# Keep Win32 presentation resources alive through owner-thread retirement

This amends [ADR-0048](0048-reclaimable-native-surface-handles.md) for Win32. A window handle is reusable by the operating system. Cloning its numeric value cannot extend the window lifetime. Unlike a retained Metal layer, an HWND must be destroyed by its creator.

## Decision

Generalize the existing unsafe surface constructor to bind the native kind, address and owner. Keep the two existing declaration exceptions in the foundation. The Windows adapter supplies an HWND and module instance, queues synchronous native operations to the main thread and signals lease release. The renderer creates and recreates the raw target on that owner thread. The window thread owns presentation and the shared device. During resize the owner continues servicing native operations and synchronous system messages, including messages from DXGI. Do not hold the endpoint queue lock across callbacks.

Closing invalidates new acquisitions and delivers the terminal event. Retire the HWND only after endpoint detach and the last exclusive presentation lease. Invalidated handle clones cannot reacquire the target. This permits wakers and stale clones to survive teardown without retaining a native window indefinitely.

At startup prefer hardware DX12, then hardware Vulkan, then a compatible software device. An ordinary window can use CPU rasterization and a top-down GDI bitmap when no compatible GPU path starts. Explicit GPU requirements still fail if unmet. Once flip presentation starts, keep recovery within the GPU path. Direct GDI painting after a flip-model present on the same HWND is [unsupported](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ne-dxgi-dxgi_swap_effect).

## Consequences

The owner queue adds a round trip at surface creation and CPU presentation. It avoids sharing thread-affine handles through the public facade. Keeping the HWND until all handle clones drop could hold the event loop open indefinitely. Replacing the window for seamless GPU-to-CPU migration would require preserving input focus, modal state and window identity across replacement.
