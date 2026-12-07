# API stability

[ADR-0021](../adr/0021-crate-layout-strategic-ddd.md) makes all internal crates unstable, inheriting workspace `version = "0.0.0"` and `publish = false`. Cross-context interfaces must still use owned types; instability does not permit third-party type leakage.

## Pre-release evolution

While a package carries any non-official or pre-release version (`0.x.y`, including `0.0.0`, or any `-alpha`, `-beta`, `-rc`, or other prerelease identifier prior to `1.0.0`), breaking API and structural changes are permitted without restriction ([ADR-0053](../adr/0053-multi-harness-conventions-and-prerelease-evolution.md)):

- Replace superseded types, traits, signatures, and crate boundaries directly whenever they simplify the architecture or deepen module interfaces.
- Update all in-workspace callers and tests in the same change.
- Omit `#[deprecated]` wrappers, compatibility shims, legacy aliases, and migration guides for pre-release changes.

## Official release tiers (`>= 1.0.0`)

Once the public `oxiview` facade publishes its first official `1.0.0` release, it exposes two stability tiers:

- **stable**: public APIs explicitly covered by the stability commitment and not gated by unstable features, maintained under release compatibility rules. Ordinary features may control compilation of stable capabilities but do not waive compatibility commitments.
- **unstable**: requires explicit opt-in through a disabled-by-default `unstable-<domain-or-capability>` feature, using lowercase English and hyphens (for example `unstable-layout`). Document the reason for instability. These APIs may change in minor releases without compatibility guarantees. Stable API signatures must not depend on types available only through unstable features.

Under [roadmap principle 2](../roadmap.md), abstractions with only one implementation are unstable. Consider stabilization only after a second implementation and tests demonstrate the boundary; future replaceability of an internal implementation is not verification. The `0.0.0` placeholder on crates.io is neither the framework's first official release nor a stable API commitment; pre-release crates.io snapshots use monotonic `< 1.0.0` versions above `0.0.0` tagged at `refs/tags/release/<version>` before publication ([ADR-0073](../adr/0073-tagged-registry-release-snapshots.md), [Git workflow](git-workflow.md#registry-releases-and-tags)).

Encapsulate third-party types in anti-corruption layers. The single exception is the pinned `wgpu` crate, which applications reach only through the opt-in `gpu` facade feature so they can share the framework's GPU device ([ADR-0070](../adr/0070-public-wgpu-through-the-gpu-feature.md), [ADR-0013](../adr/0013-external-content-compositing.md)).

## Deprecation and official release preparation

Beginning with `1.0.0`, deprecate stable APIs with `#[deprecated(since = "version", note = "replacement and migration instructions")]`, provide alternatives in API documentation and release migration notes, and retain the API for at least one full subsequent minor release before removing it at a major version boundary.

Before the first official `1.0.0` release, introduce `cargo-semver-checks`, compare stable APIs against the previous official release, and add an installation check to `cargo xtask doctor`. The tool is not currently installed or integrated; doctor checks only Rust and cargo-deny. Do not claim compatibility validation that was not performed.
