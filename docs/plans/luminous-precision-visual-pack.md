# Luminous Precision visual pack delivery plan

Deliver the opt-in **Luminous Precision** optical design system, its six supporting engine primitives, the [oxiview-luminous](../../crates/oxiview-luminous/src/lib.rs) component library, and a 1:1 native desktop showcase application ([luminous-precision](../../examples/luminous-precision/README.md)) on a dedicated branch (`feat/luminous-precision`), with one verified commit per stage. [Design specification](../conventions/luminous-precision.md) · [ADR-0079](../adr/0079-luminous-precision-visual-pack.md)

## Delivery plan

The table records the original eight stages and their view numbers. The
[current showcase](../../examples/luminous-precision/README.md#views-and-input)
has three pages. Main Stage and Motion Gallery are followed by Clear Glass
Studio, which retains shortcut `4`. The Before/After page was retired.

| Stage | Implementation | Acceptance |
| --- | --- | --- |
| 1 · Specification & ADR | Author [luminous-precision.md](../conventions/luminous-precision.md), [ADR-0079](../adr/0079-luminous-precision-visual-pack.md), ADR index update, glossary terms, and this delivery plan. | `cargo xtask verify` passes (`docs` links, ADR index, symlinks, formatting). |
| 2 · Scene & dual renderers (G2, G3) | Add `StrokeStyle::with_trim_offset` closed-loop wrapping in `oxiview-scene`; add `Primitive::MaskedBackdropBlur` and `NodeKind::AlphaMask` across `oxiview-scene`, `oxiview-render-cpu`, and `oxiview-render-wgpu`. | Unit tests for seam wrapping and mask validation; CPU/`wgpu` pixel-parity tests; `cargo xtask verify` passes. |
| 3 · Style & retained core (G1, G4, G5, G6) | Add `Style.border_gradient`, `UiTree::set_alpha_mask`, cycle-checked `UiTree::set_subtree_reference`, on-demand `AnimationDriver`, and `Presence` delayed exit in `oxiview-style` and `oxiview-core`. | Headless `UiTree` tests for gradient borders, subtree reference magnification/cycle rejection, `0.0 FPS` idle settlement, and `Presence` Reduce Motion fallback; `cargo xtask verify` passes. |
| 4 · `oxiview-luminous` foundation & chrome | Register and scaffold `oxiview-luminous` (`pure-domain = true`) and `oxiview` `luminous` feature; implement dual-appearance OKLCH palette, `AuroraLightFieldSpec` + WGSL/CPU fallback, `CometBorderTrail`, `ProximityRimCard`, `LuminousButton`, `DualSpeedSegmented`, `SquishSwitch`, `StatusCapsule`, `LuminousKeycap`, `LuminousScrollArea`, `OpticalDock`, `FlipMorphDialog`, and `OpticalCommandPalette`. | Contrast pair assertions, constant-arc-length geometry tests, pointer spring vs. `0 ms` keyboard lock tests, and `cargo xtask verify` pass. |
| 5 · Data, telemetry & topology | Implement `BlurTextHeadline`, `RollingOdometer`, `LuminousTelemetryChart` + `RangeScrubber`, `SpringOscilloscope`, and draggable `SignalPulseDag` + `2.5x` `OpticalLoupe`. | Deterministic virtual-clock tests for odometer transitions, 100k LTTB scrubbing, DAG wire routing, multi-hop pulses, and `0.0 FPS` idle; `cargo xtask verify` passes. |
| 6 · 8 advanced optical primitives | Implement `BorderTrailLab`, `CursorGlowingGrid`, `DynamicStatusIsland`, `ProgressiveBlurScroll`, `PrismLampHeader`, `AnimatedBeamHub`, `TextScrambleLab`, and `MultiPlaneParallaxCard`. | Headless interaction and Reduce Motion fallback tests across all 8 components; `cargo xtask verify` passes. |
| 7 · 1:1 native showcase & acceptance | Build `examples/luminous-precision` replicating the full interactive studio (Top Bar, View ① Main Stage + 8-Case Matrix + Dock + FLIP + `⌘K`, View ② 3-Screen Native Gallery, View ③ Before/After Split Comparison) with shared `wgpu` WGSL Aurora + CPU fallback, `--headless` replay, and `--render <dir>` offscreen PNG export. | `cargo run -p luminous-precision -- --headless`, `--render target/xtask/luminous-precision-render`, `confirm_gates.py --self-test`, and `cargo xtask verify` pass. Native 120 Hz window review follows owner confirmation. |
| 8 · `ClearGlassStudio` dual-rail frosted & liquid glass workbench | Implement `ClearGlassStudio`, `ClearGlassStudioHandle`, and procedural high-DR alpine wallpaper (`ScenicBackdropPreset`, `render_scenic_backdrop`) in `oxiview-luminous`; mount as Case `09` (`span-12`) in View ①'s 9-Case Matrix and as dedicated View ④ (`Clear Glass Studio`) with Dock icon, `4` shortcut, `⌘K` command, and `07`/`08` side-by-side PNG renders. | Hermetic Stage 8 `UiTree` tests (`Frosted` `σ=30pt` vs `Clear` `σ=16pt`, Focus mode, liquid-glass hover pill, preset sync, Reduce Motion, `0.0 FPS` settle), `--headless`, and 8-frame `--render` pass. |

## Execution model

```mermaid
flowchart LR
    A["Input & Window FrameClock (Duration)"] --> B["oxiview-luminous (pure-domain)"]
    B --> C["oxiview-core (UiTree, AnimationDriver, Presence, SubtreeReference)"]
    C --> D["oxiview-scene (BorderGradient, TrimOffset, MaskedBackdropBlur, AlphaMask)"]
    D --> E["oxiview-render-wgpu (Vello GPU + blur.wgsl)"]
    D --> F["oxiview-render-cpu (vello_cpu deterministic snapshots)"]
    G["examples/luminous-precision (oxiview::gpu WGSL Aurora)"] --> C
```

## Verification

Window-free checks run at every stage:

```sh
cargo xtask verify
cargo run -p luminous-precision -- --headless
cargo run -p luminous-precision -- --render target/xtask/luminous-precision-render
```

Native desktop review requires owner confirmation before opening a visible window:

```sh
cargo run --release -p luminous-precision
```

## Acceptance record

The [review and repair record](luminous-precision-review.md) tracks the eight-stage findings, regression checks and native frame submission samples. Final visual approval and sustained 120 Hz presentation remain open.
