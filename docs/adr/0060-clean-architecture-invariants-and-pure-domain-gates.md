---
status: accepted
---

# Clean Architecture invariants: concentric role rings, anti-corruption public signatures, and pure domain isolation

## Context

[ADR-0021](0021-crate-layout-strategic-ddd.md) organized the workspace into flat `oxiview-*` bounded contexts, published-language ports, concrete platform and rendering adapters, and the `oxiview-app` composition root, checked via per-crate dependency allowlists in [`xtask/layers.toml`](../../xtask/layers.toml). [ADR-0054](0054-window-runtime-and-open-node-attachments.md) extracted the window turn into `oxiview-window` and partitioned `UiTree` into five borrow-splittable pipeline subdomains backed by `SparseColumn<T>`. [ADR-0055](0055-public-facade-and-managed-window-host.md) realized the application-facing `oxiview` facade.

Package-level allowlists alone leave four architectural drift risks open as later milestones expand the workspace:

1. Manual edits to per-crate `allow` arrays in `xtask/layers.toml` can invert dependency direction unless crate `role`s themselves obey a machine-checked concentric ring law.
2. A crate permitted to depend on a third-party implementation library (`kurbo`, `taffy`, `parley`, `objc2`) can accidentally leak upstream types through `pub use`, `pub type`, public fields, or public function signatures.
3. Core retained-tree, reactive, styling, layout, Scene, and widget crates can silently reach for ambient OS clocks (`std::time::Instant`), environment variables, filesystem APIs, or OS thread spawning—breaking deterministic headless replay (`HeadlessPlatform`, `Driver`) and frame-time predictability.
4. Without explicit Rust-native Clean Architecture guidance, contributors or agents can either accumulate logic inside the `oxiview` facade or import Java/OOP Clean Architecture patterns (`Box<dyn Interactor>`, single-implementation internal service traits) that defeat split borrows and 120 FPS cache locality.

## Decision

1. **Concentric role dependency law (`xtask deps`).** Elevate `role` in [`xtask/layers.toml`](../../xtask/layers.toml) to an enforced acyclic concentric hierarchy alongside explicit package allowlists:
   - `foundation` (`oxiview-base`): zero internal workspace dependencies.
   - `port` (`oxiview-scene`, `oxiview-text`, `oxiview-layout`, `oxiview-platform`, `oxiview-style`): depends only on `foundation` (plus the single published-language edge `oxiview-style -> oxiview-scene`), never on `context`, `adapter`, `composition-root`, or `facade`.
   - `context` (`oxiview-reactive`, `oxiview-window`, `oxiview-core`, `oxiview-widgets`): acyclic domain and window-turn orchestration ring above `foundation` and `port`, completely isolated from concrete `adapter`s and `composition-root`.
   - `adapter` (`oxiview-platform-macos`, `oxiview-platform-headless`, `oxiview-render-cpu`, `oxiview-render-wgpu`): depends only on `foundation` and its own `port` (`platform` or `scene`), never on `context`, `composition-root`, `facade`, or peer `adapter`s.
   - `composition-root` (`oxiview-app`): sole runtime crate permitted to depend on both `context`/`port` crates and concrete `adapter`s.
   - `facade` (`oxiview`): thin public re-export boundary over `composition-root`, `widgets`, `core`, `window`, `port`s, `foundation`, and `oxiview-macros`, never depending directly on concrete `adapter`s.
   - `tooling` (`oxiview-syntax`, `oxiview-macros`, `oxiview-lsp`, `oxiview-testing`): compile-time, editor, and test sidecars isolated from runtime `adapter`s and `composition-root`.

2. **Anti-corruption public signature gate (`xtask style`).** Parse `crates/*/src/**` with `syn` and ban third-party implementation crate paths (`kurbo`, `peniko`, `taffy`, `parley`, `fontique`, `swash`, `skrifa`, `harfrust`, `icu_segmenter`, `glifo`, `vello*`, `objc2*`, `block2`, `notify*`) from reachable public items (`pub use`, `pub type`, `pub` struct and enum fields, `pub fn` signatures, and public trait signatures). Preserve only [ADR-0013](0013-external-content-compositing.md)'s explicit `wgpu` exception in `oxiview-render-wgpu` and `oxiview-app`.

3. **Functional Core / Imperative Shell isolation (`xtask style`).** Mark deterministic core crates (`oxiview-base`, `oxiview-reactive`, `oxiview-scene`, `oxiview-layout`, `oxiview-style`, `oxiview-core`, `oxiview-widgets`) with `pure-domain = true` in `xtask/layers.toml`. Forbid their non-test production code (`src/**`) from referencing ambient OS clocks (`std::time::{Instant, SystemTime}`), filesystem/network/process/environment APIs (`std::fs`, `std::net`, `std::process`, `std::env`), or OS thread spawning (`std::thread::{spawn, Builder}`). Monotonic timestamps (`Duration`), system preferences, discovered fonts, and external inputs enter explicitly via values or ports from the imperative shell (`oxiview-platform*`, `oxiview-window`, `oxiview-app`, and system font discovery in `oxiview-text`). [ADR-0005](0005-fine-grained-reactivity.md) permits OS thread spawning only in the explicit `BackgroundPool::new` worker-pool constructor.

4. **Thin public facade gate (`xtask style`).** Restrict `role = "facade"` (`crates/oxiview`) to `mod` declarations, `pub use` re-exports, `pub type` aliases, and `$crate`-hygienic `macro_rules!` wrappers—forbidding `struct`, `enum`, `trait`, `impl`, and `fn` definitions ([ADR-0055](0055-public-facade-and-managed-window-host.md)).

5. **Rust-native, port-only dependency inversion.** Invert dependencies with traits or closed enums *only* at cross-context port boundaries (`Platform`, `Presenter`, layout and text ports). Inside a bounded context, express logic with concrete owned types, closed `enum` sum types that make illegal states unrepresentable, pure functions, and `SparseColumn<T>` data-oriented storage ([ADR-0054](0054-window-runtime-and-open-node-attachments.md))—never Java-style `Box<dyn Interactor>` wrappers or single-implementation internal traits on frame-loop hot paths ([style-guide.md](../conventions/style-guide.md)).

## Considered Options

- **Rely on manual review and package `allow` lists alone**: leaves `layers.toml` edits, transitive `pub use` type leaks, and ambient `Instant::now()` calls in `oxiview-core` undetected by `cargo xtask verify`.
- **Adopt object-oriented Clean Architecture interactors and per-module traits inside crates**: adds heap allocation and dynamic dispatch, blocks split borrows across `UiTree` subdomains, and obscures local reasoning without strengthening cross-crate boundaries.
- **Mark `oxiview-text` as `pure-domain`**: `oxiview-text` encapsulates optional host system font discovery (`fontique` `system` feature) behind lazy `TextSystem` initialization ([ADR-0055](0055-public-facade-and-managed-window-host.md)), so it remains a `port` outside `pure-domain` while headless callers supply deterministic font systems explicitly.

## Consequences

- Concentric role direction, public anti-corruption signatures, pure-domain determinism, and facade thinness are specified as deterministic `xtask` verification gates rather than reviewer memory ([style-guide.md](../conventions/style-guide.md)).
- Every `pure-domain` crate executes deterministically under virtual `Duration`s and `HeadlessPlatform` with zero ambient host OS state.
- Intra-context code stays concrete, borrow-splittable, and allocation-lean across 120 FPS window turns.
