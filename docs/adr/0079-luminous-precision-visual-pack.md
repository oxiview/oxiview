---
status: accepted
---

# Opt-in Luminous Precision visual pack and optical rendering primitives

Date: 2026-12-25

## Context

[ADR-0051](0051-adopt-linear-precision.md) established Linear Precision as the baseline house style for `oxiview-widgets` and `oxiview-widgets-extra`. While Linear Precision delivers clean contrast and desktop ergonomics, high-craft native developer tools and creative workbenches benefit from an expressive optical visual language—combining constant-arc-length comet border trails, cursor-steered radial border rims, alpha-masked progressive backdrop blur, zero-copy vector magnification loupes, dynamic spring-morphed status islands, and GPU-driven OKLCH light fields—without imposing compile-time, visual, or breaking changes on existing Linear Precision applications.

Auditing `oxiview-scene`, `oxiview-style`, `oxiview-core`, `oxiview-render-cpu`, and `oxiview-render-wgpu` confirmed that most building blocks (`ExternalTexture`, `StrokeStyle::with_trim`, `Brush::RadialGradient`/`SweepGradient`, `BlendMode::Screen`/`PlusLighter`, `BackdropBlur`, `LayerBlur`, `NodeKind::Reference`, `Spring`, and FLIP `shared_layout`) already exist, while six targeted engine gaps block 1:1 optical fidelity and dual-renderer parity.

## Decision

1. **Create an independent, opt-in pure-domain widget crate `oxiview-luminous`** (`context = "widgets"`, `role = "context"`, `pure-domain = true` in [layers.toml](../../xtask/layers.toml)), allowed to depend on `oxiview-base`, `oxiview-reactive`, `oxiview-scene`, `oxiview-text`, `oxiview-layout`, `oxiview-platform`, `oxiview-style`, `oxiview-core`, `oxiview-widgets`, and `oxiview-widgets-extra`.
2. **Expose it through the `oxiview` facade behind a disabled-by-default `luminous` feature** (`oxiview::luminous`), keeping `crates/oxiview` a thin re-export facade ([ADR-0060](0060-clean-architecture-invariants-and-pure-domain-gates.md)). Keep `wgpu` out of `oxiview-luminous`: `oxiview-luminous` owns the pure-domain `AuroraLightFieldSpec`, WGSL source string, and deterministic CPU fallback rasterizer, while GPU pipeline execution binds through `oxiview::gpu` ([ADR-0070](0070-public-wgpu-through-the-gpu-feature.md)) at the application composition boundary.
3. **Keep the design specification separate from Linear Precision** in [luminous-precision.md](../conventions/luminous-precision.md) so the two systems can evolve independently and Luminous Precision can be evaluated before any future promotion to default house style.
4. **Extend the lower layers with six minimal, dual-renderer primitives**:
   - **G1 (`oxiview-style` + `oxiview-core`)**: Add `Style.border_gradient: Option<BackgroundGradient>` (and `StylePatch` support) so rounded node borders paint radial, sweep, or linear brushes using the existing scene stroke/ring paths.
   - **G2 (`oxiview-scene`)**: Add `StrokeStyle.trim_offset: f64` (`with_trim_offset`) wrapping partial trim ranges modulo contour arc length so closed-loop trails cross the `0.0 / 1.0` seam continuously.
   - **G3 (`oxiview-scene` + `oxiview-render-cpu` + `oxiview-render-wgpu`)**: Add `Primitive::MaskedBackdropBlur { rect, radii, sigma, mask }` and `NodeKind::AlphaMask { rect, radii, brush }` with matching premultiplied-linear alpha modulation in both CPU and `wgpu` renderers.
   - **G4 (`oxiview-core`)**: Expose cycle-checked `UiTree::set_subtree_reference` backed by `NodeKind::Reference` for zero-copy vector magnification (`OpticalLoupe`).
   - **G5 (`oxiview-core`)**: Expose node-scoped on-demand `AnimationDriver` frame-clock callbacks that drive `FrameDemand` only while active and settle cleanly to `0.0 FPS`.
   - **G6 (`oxiview-core`)**: Add `Presence` exit-hold lifecycle support so unmounting overlays and morphing content can run exit transitions with `hit_test = false` before removal (or unmount immediately under Reduce Motion).

## Considered Options

- **Fold optical components directly into `oxiview-widgets` / `oxiview-widgets-extra`.** Rejected because it would couple Linear Precision's baseline snapshots and default visual identity to a distinct optical aesthetic before promotion is validated.
- **Allow `wgpu` directly inside `oxiview-luminous`.** Rejected because it would violate [ADR-0060](0060-clean-architecture-invariants-and-pure-domain-gates.md) (`pure-domain = true`) and [ADR-0070](0070-public-wgpu-through-the-gpu-feature.md), breaking deterministic CPU-only testing.
- **Approximate `ProgressiveBlur` with solid dark gradient overlays and simulate `BorderTrail` with polar `SweepGradient`.** Rejected because opaque dark fades break glass backdrops and polar angular sweeps exhibit severe linear-velocity distortion on wide rows.

## Consequences

- Default `oxiview` consumers pay zero compile-time, dependency, or binary cost unless they opt into `features = ["luminous"]`.
- Every new scene/style/core primitive (`border_gradient`, `trim_offset`, `MaskedBackdropBlur`, `AlphaMask`, `set_subtree_reference`, `AnimationDriver`, `Presence`) benefits both Linear Precision and Luminous Precision applications and maintains strict CPU/`wgpu` parity.
- Full-page interactive validation and visual acceptance live in the dedicated `examples/luminous-precision` showcase.
