---
status: accepted
---

# Public wgpu access through the opt-in `gpu` facade feature

Date: 2026-12-04

Resolves the conflict that [ADR-0013](0013-external-content-compositing.md) left open with [ADR-0021](0021-crate-layout-strategic-ddd.md), the [API stability conventions](../conventions/api-stability.md) and [ADR-0022](0022-foundation-libraries.md)'s re-export option. The M-1 and M0 plans required this decision before M10.

## Context

ADR-0013 lets applications render 3D scenes, video frames and custom content on the framework's wgpu device. The resulting textures then take part in UI composition. ADR-0021 keeps third-party types out of public APIs. Today wgpu appears only in the signatures of `oxiview-render-wgpu` and `oxiview-app` ([ADR-0060](0060-clean-architecture-invariants-and-pure-domain-gates.md)), and the `oxiview` facade has no GPU entry point ([ADR-0055](0055-public-facade-and-managed-window-host.md)). The process-wide device is created with default features and limits. When the device is lost it is recreated, and every texture created on it is lost too. The workspace pins `wgpu =30.0.2` and `vello_gpu =0.4.0`, and Vello couples the two versions.

## Decision

- Add a disabled-by-default `gpu` feature to the `oxiview` facade. It exposes `oxiview::gpu`, which re-exports the pinned `wgpu` crate and provides an owned `GpuContext` holding the shared adapter information, `Device`, `Queue` and a device generation.
- Before creating the first window, an application declares the features and limits it requires. The composition root merges these requirements into the request for the process-wide device. It reports a typed error when the adapter cannot meet them.
- After device loss and recreation, the generation increments and every `GpuContext` holder receives a notification. Applications recreate their GPU resources for the new generation. A texture from an earlier generation is rejected and never sampled.
- wgpu is the only third-party crate allowed in public signatures, and it is reachable only through `oxiview::gpu`. The style gate and `xtask/layers.toml` add this facade path. Every other ADR-0021 boundary stays in place.
- Changing the pinned wgpu version is a breaking change to the facade. It is recorded in the dependency history together with the matching Vello version.

## Considered Options

- **Exchange native texture handles** (IOSurface, `MTLTexture`, DXGI shared handles, dma-buf). This keeps wgpu private, but every platform needs its own adapter, and applications lose the shared device that ADR-0013 promises.
- **A framework-owned wrapper for textures and command encoding.** This keeps third-party types out of the API, but it reproduces a growing subset of wgpu, and applications cannot reuse existing wgpu renderers.
- **Re-export wgpu behind an opt-in feature.** This option was chosen. Applications use wgpu directly on the shared device, and applications that do not enable `gpu` see no GPU types.

## Consequences

- Applications that enable `gpu` must use the same wgpu version as oxiview.
- Application render work goes through the same serialized device as window rendering, so expensive application passes can delay UI frames. The M10 benchmarks measure that contention.
- Requirement errors and device-generation changes become part of the public contract and need headless test coverage.
