# Rust style and engineering guide

Optimize every module, signature, and comment for local reasoning by the next reader, without chasing cross-crate call graphs.
Delegate mechanical invariants to automated verification rather than human or agent memory.
Spend authoring and review attention where static tools cannot judge: deep module seams, clean domain data flow, physical units, and hot-path frame discipline.

Every rule carries an explicit enforcement badge:

- **`[Review-Only]`** — Semantic or architectural judgment that static tools cannot verify. All `[Review-Only]` rules are co-located in Section 1 so authors and reviewers focus cognitive and context budget where tools cannot help. Each rule heading carries a stable `RO-RS-<n>` identifier; review findings and the [review checklist](../../.agents/skills/review-checklist/SKILL.md) cite rules by identifier, and `xtask docs` checks that the checklist cites every identifier.
- **`[Tool: <check>]`** — Enforced automatically today on every `cargo xtask verify` (`rustc`, `clippy`, `xtask fmt`, `xtask style`, `xtask deps`, `xtask targets`, `xtask docs`, and boundary tests).

Pure Rust Builders and function components are the primary API surface ([ADR-0059](../adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md)); when authoring or reviewing optional `.oxi` files (`oxi_module!`, `oxi_view!`) or inline `view!` markup, also follow the [.oxi and view! style guide](oxi-style-guide.md).

---

## 1. Judgment Rules (`[Review-Only]`)

### 1.1 Deep Modules, Single Responsibility, and Port-Only Dependency Inversion `[Review-Only]` `RO-RS-1`

- **Deep modules and narrow seams**: absorb platform lifecycle, layout protocol details, reactive binding wiring, and GPU resource state behind small, self-contained interfaces ([architecture](../architecture.md), [api-stability.md](api-stability.md)). Expose owned domain types and complete domain operations rather than pass-through wrappers, shallow getter/setter bags, or leaked third-party vocabulary (`kurbo`, `peniko`, `taffy`, `parley`, `wgpu`, `objc2`).
- **Single Responsibility Principle (SRP)**: give each module a single axis of change—such as `UiTree`'s separate `arena`, `visual`, `spatial`, `interaction`, and `commands` pipeline subdomains ([ADR-0054](../adr/0054-window-runtime-and-open-node-attachments.md)).
- **Idiomatic port-only Dependency Inversion**: invert dependencies with traits or closed enums *only* at cross-context port seams (`Platform`, `Presenter`, layout and text ports; [ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)). Inside a bounded context, use concrete owned types, pure functions, and `SparseColumn<T>` data-oriented storage—never single-implementation `Box<dyn Interactor>` boilerplate on hot paths.

```rust
// Good: caller states intent in domain terms; staging and layout invalidation stay internal.
pub fn commit_text(&mut self, id: NodeId, text: &str) -> Result<(), UiError>;

// Avoid: leaks internal storage seams and forces callers to sequence multi-step invariants.
pub fn editor_buffer_mut(&mut self, id: NodeId) -> Option<&mut parley::PlainEditor<Brush>>;
pub fn mark_text_layout_dirty(&mut self, id: NodeId);
```

### 1.2 Single Level of Abstraction, CQS Unidirectional Flow, and Closed State Sums `[Review-Only]` `RO-RS-2`

- **Single Level of Abstraction (SLA)**: keep high-level pipeline and window-turn functions focused on sequencing named domain steps (`resolve -> layout -> overlay -> encode`) rather than inlining low-level bit manipulation, index arithmetic, or coordinate math.
- **Command-Query Separation (CQS) and unidirectional data flow**: `&self` queries and `*State` / `*Snapshot` readers perform zero hidden mutations or queued side effects. State transitions flow strictly `Input -> Action / Signal -> Deferred UiCommands -> Flush -> Scene`.
- **Illegal states unrepresentable**: model mutually exclusive lifecycle, drag, or composition modes as closed `enum` sum types carrying only that state's data, rather than correlated `Option`s or boolean flags whose combinations can contradict one another.

```rust
// Good: closed sum type makes "capturing without a target node" unrepresentable.
pub enum PointerRouting {
    Hovering { hovered: Option<NodeId> },
    Captured { owner: NodeId, button: PointerButton },
}

// Avoid: correlated booleans and Options allow contradictory combinations.
pub struct PointerRouting {
    pub is_captured: bool,
    pub capture_owner: Option<NodeId>,
    pub capture_button: Option<PointerButton>,
}
```

### 1.3 Physical Units, Coordinate Spaces, and Failure Contracts in Rustdoc `[Review-Only]` `RO-RS-3`

Public APIs that accept or return geometry, scale, color, or time state their physical contract explicitly in Rustdoc:

- **Scale**: logical points (`f64` / `f32` prior to display scale factor) vs. physical device pixels.
- **Coordinates**: local node-box space vs. window viewport space vs. screen space.
- **Color**: premultiplied linear light vs. straight sRGB (and house-style token resolution under [ui-design.md](ui-design.md)).
- **Time**: monotonic backend `Duration` (such as predicted presentation or input capture timestamps in [GLOSSARY.md](../../GLOSSARY.md)) vs. wall-clock time.
- **Errors and thread affinity**: include `# Errors` listing recoverable failure triggers on `Result`-returning public APIs, and state thread affinity (`Main thread`, `Window thread (!Send)`, or `Send + Sync`) wherever non-obvious.

```rust
/// Hit-tests `point` in logical window viewport points against the last displayed Scene.
///
/// Inverse node transforms from the active motion sample are applied automatically.
/// Must be called on the owning `Window thread` (`!Send`).
///
/// # Errors
///
/// Returns [`UiError::UnmountedRoot`] if the window tree has no mounted root node.
pub fn hit_test_viewport(&self, point: Point) -> Result<Option<NodeId>, UiError>;
```

### 1.4 Comments, Module Headers, and File Item Order `[Review-Only]` `RO-RS-4`

Write `//!` module headers of 1–4 sentences stating the module's single responsibility, thread affinity, and structural invariants. Write inline comments to explain *why*—non-obvious trade-offs, OS/GPU protocol quirks, or ordering invariants—and omit comments that narrate syntax.

Order items top-to-bottom in each file so readers encounter public contracts before private mechanics:

1. `//!` module documentation
2. `mod` declarations and `pub use` re-exports
3. `use` imports
4. Constants, traits, and public types
5. Inherent and trait `impl` blocks
6. Private helper functions and types
7. `#[cfg(test)] mod tests;`

```rust
// Good: records a non-obvious ordering invariant across IME sessions.
// External signal updates arriving during active inline preedit stage here until
// AppKit commits or cancels the session, preserving uncommitted cursor byte offsets.
editor.staged_external = Some(next_value);

// Avoid: restates the next line of Rust.
// Set staged_external to Some(next_value).
editor.staged_external = Some(next_value);
```

### 1.5 Canonical Type Roles and Method Verbs `[Review-Only]` `RO-RS-5`

Encode ownership, mutability, and lifecycle semantics directly in type suffixes and method prefixes:

- **Type suffixes**:
  - `*Style` — complete declarative visual or layout specification (`Style`, `TextStyle`, `TitleBarStyle`).
  - `*Patch` — sparse optional override applied idempotently (`StylePatch`, `LayoutPatch`).
  - `*Options` — construction, mounting, or execution configuration with sensible defaults (`WindowRunOptions`, `OverlayOptions`; never introduce `*Config`).
  - `*Spec` — immutable mathematical, curve, or timing definition (`MotionSpec`).
  - `*State` / `*Snapshot` — read-only point-in-time observation (`ScrollState`, `TextInputSnapshot`) with no hidden mutation.
  - `*Guard` — stack-bound RAII token whose `Drop` restores state or releases a lock/scope.
  - `*Lease` — bounded exclusive borrow of a resource across a turn or frame presentation.
  - `*Handle` — cloneable or generational identifier or controller (`EffectHandle`, `NativeSurfaceHandle`).
  - `Error` — one top-level `Error` enum per internal crate, re-exported through the public `oxiview` facade as `<Domain>Error` ([unsafe-panic-errors.md](unsafe-panic-errors.md)).
- **Method prefixes and parameter clarity**:
  - Omit `get_` on readers (`viewport()`, `scale_factor()`).
  - Use `as_*` for free borrows (`&self -> &U`), `to_*` for value conversions or allocations, `into_*` for self-consuming conversions, and `try_*` for fallible or non-blocking operations returning `Result` or `Option`.
  - Use the property noun (`.style(...)`, `.padding(...)`) or `with_*` (`.with_display_sync()`) on `self -> Self` fluent builders; use `set_*` (`.set_checked(...)`) on `&mut self` in-place mutations.
  - Replace ambiguous boolean arguments at public boundaries with two-variant domain enums.

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollMotion {
    Immediate,
    Animated,
}

impl ScrollArea {
    #[must_use]
    pub fn overscroll(mut self, policy: OverscrollPolicy) -> Self { /* ... */ }

    pub fn scroll_to(&mut self, offset: f64, motion: ScrollMotion) { /* ... */ }
    pub fn viewport(&self) -> Rect { /* ... */ }
}
```

### 1.6 Hot-Path Discipline, Tracing Levels, Buffer Reuse, and Safe Float Bounds `[Review-Only]` `RO-RS-6`

Keep steady-state window turns deterministic, allocation-free on inner loops, and resilient to hostile floating-point inputs:

- **Coarse stage spans and scalar fields**: place `tracing` spans once at coarse pipeline stage boundaries, recording only integer, boolean, or `&'static str`/`&str` scalar fields. Keep `Signal::get`/`set`, per-node tree walks, and per-glyph loops free of spans, string formatting, and heap allocations.
- **Event and span level semantics**:
  - `error!` — unrecoverable window, GPU device, or thread failure prior to safe shutdown.
  - `warn!` — degraded recovery, adapter fallback, or rejected external/theme input.
  - `info!` — one-shot lifecycle milestones (window creation, renderer selection, theme reload).
  - `debug_span!` — coarse per-turn or per-frame pipeline stages (`window.frame`, `ui.paint`, `layout.compute`).
  - `trace_span!` — fine sub-stages and individual handler dispatches (`ui.hit_test`, `render.acquire_drawable`).
- **Scratch buffer reuse**: retain `Vec`, arena, and `SparseColumn` allocations across frames and reset them with `.clear()`.
- **Finite ingress and ordered `clamp` bounds**: `f32::clamp` and `f64::clamp` panic when `min > max` or either bound is `NaN`. Sanitize external, scroll, or style floats with `.is_finite()` at ingress and establish `lo <= hi` immediately before every `.clamp(lo, hi)`.

```rust
pub fn clamp_scroll_offset(raw_offset: f64, content_height: f64, viewport_height: f64) -> f64 {
    let offset = if raw_offset.is_finite() { raw_offset } else { 0.0 };
    let lo = 0.0_f64;
    let max_scroll = content_height - viewport_height;
    let hi = if max_scroll.is_finite() { max_scroll.max(lo) } else { lo };
    offset.clamp(lo, hi)
}
```

### 1.7 Behavioral, Hermetic Tests `[Review-Only]` `RO-RS-7`

Name unit and integration tests `<subject>_<scenario>_<expected_outcome>` (for example, `overlay_escape_key_dismisses_topmost_modal`). Test observable contracts, boundary values, and error branches through public APIs rather than private struct fields so internal refactors keep tests intact. Drive time, motion sampling, and input replay deterministically with virtual `Duration`s, the headless platform backend (`HeadlessPlatform`), and `Driver`.

---

## 2. File Organization, Module Layout, and Visibility

Follow Section 1.4 for top-to-bottom item ordering and semantic `//!` headers, and Section 1.2 for single-level function abstraction. Tool checks enforce the structural bounds below:

- **Production file length**: keep non-test `.rs` files under `crates/*/src/**` (excluding `tests.rs` and `*_tests.rs`) at or below a **hard cap of `800` lines**, targeting **`<= 550` lines** by splitting cohesive submodules along domain seams `[Tool: xtask style]`.
- **Function length and cognitive complexity**: keep functions at or below a **hard cap of `100` lines** (`too-many-lines-threshold = 100` in `clippy.toml`, `clippy::too_many_lines = "deny"`), targeting **`<= 50` lines** via composed single-abstraction helpers, and at or below a **cognitive complexity of `25`** (`cognitive-complexity-threshold = 25` in `clippy.toml`, `clippy::cognitive_complexity = "deny"`), preferring early-return guard clauses (`let ... else`) over deep nesting `[Tool: clippy]`.
- **Inline test block length**: keep inline `#[cfg(test)] mod tests` blocks inside production files at or below **`80` lines**; place larger test suites in sibling `tests.rs` or `<topic>_tests.rs` files `[Tool: xtask style]`.
- **Modern module paths**: use `foo.rs` paired with `foo/bar.rs`; omit `foo/mod.rs` inside `crates/*/src/**` `[Tool: xtask style]`.
- **Module doc header presence**: begin every non-test `.rs` file in `crates/*/src/**` with a non-empty `//!` module doc comment `[Tool: xtask style]`.
- **Thin public facade**: restrict `role = "facade"` (`crates/oxiview`) to `mod` declarations, `pub use` re-exports, `pub type` aliases, and `$crate`-hygienic `macro_rules!` wrappers—forbidding `struct`, `enum`, `trait`, `impl`, and `fn` definitions ([ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)) `[Tool: xtask style]`.
- **Narrowest visibility and public Rustdoc**: default items to private, `pub(super)`, or `pub(crate)` rather than unreachable intermediate `pub`, enforced via `unreachable_pub = "deny"` and `missing_docs = "deny"` `[Tool: rustc]`.
- **Workspace formatting**: format all Rust sources under [rustfmt.toml](../../rustfmt.toml) (`edition = "2024"`, `style_edition = "2024"`) `[Tool: xtask fmt]`.

---

## 3. Signatures, Naming, and Value Contracts

Follow Section 1.2 for closed state modeling and Section 1.5 for type-role and verb semantics. Automated checks enforce the signature and boundary gates below:

- **`*Options` naming**: name configuration types `*Options`; forbid `pub struct`, `pub enum`, and `pub type` items ending in `Config` inside `crates/` `[Tool: xtask style]`.
- **Getter prefix ban**: forbid zero-argument `pub fn get_*(&self)` reader methods inside `crates/` `[Tool: xtask style]`.
- **Boolean parameter cap**: forbid `pub fn` items taking **2 or more** bare `bool` parameters inside `crates/`; pass domain enums or an `*Options` struct instead `[Tool: xtask style]`.
- **Closed state structs and boolean bloat cap**: enforce `clippy::struct_excessive_bools = "deny"` (`max-struct-bools = 3` in `clippy.toml`); replace correlated boolean state flags with closed `enum` sum types, and document genuine orthogonal bitsets or capabilities (`KeyModifiers`, `InteractionState`, `DesktopCapabilities`) with narrow `#[expect(clippy::struct_excessive_bools, reason = "...")]` `[Tool: clippy]`.
- **Positional parameter cap**: accept at most **6** positional parameters (`too-many-arguments-threshold = 6` in `clippy.toml`), grouping related arguments into an `*Options` or domain struct `[Tool: clippy]`.
- **`#[must_use]` contracts**: annotate pure builders (`View`, `AppWindow`), value specifications (`*Style`, `*Patch`, `*Options`, `*Spec`), and RAII tokens (`*Guard`, `*Lease`) with `#[must_use]`, and enforce `clippy::return_self_not_must_use = "deny"` `[Tool: xtask style + clippy]`.
- **Anti-corruption public signature gate**: ban third-party implementation crate paths (`kurbo`, `peniko`, `taffy`, `parley`, `fontique`, `swash`, `skrifa`, `harfrust`, `icu_segmenter`, `glifo`, `vello*`, `objc2*`, `block2`, `notify*`) from reachable public items (`pub use`, `pub type`, `pub` struct and enum fields, `pub fn` and public trait signatures) across `crates/*/src/**`, allowing `wgpu` in `oxiview-render-wgpu` and the opt-in `oxiview_app::gpu` and `oxiview::gpu` modules under [ADR-0070](../adr/0070-public-wgpu-through-the-gpu-feature.md) ([ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)) `[Tool: xtask style]`.
- **Concentric role dependency law**: enforce the acyclic concentric `role` hierarchy in [xtask/layers.toml](../../xtask/layers.toml) (`foundation` with zero workspace dependencies; `port` depending only on `foundation` plus `oxiview-style -> oxiview-scene`; `context` acyclic above `foundation` and `port` with zero `adapter` or `composition-root` edges; `adapter` depending only on `foundation` and its own `port`; `composition-root` as the sole runtime crate touching both `context`/`port`s and `adapter`s; `facade` isolated from `adapter`s; and `tooling` isolated from runtime `adapter`s and `composition-root`; [ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)) `[Tool: xtask deps]`.
- **Bounded-context dependency direction**: enforce crate allowlists, third-party consumer restrictions, license policy, and vendor patch checksums via [xtask/layers.toml](../../xtask/layers.toml), [deny.toml](../../deny.toml), and [dependencies.md](dependencies.md) `[Tool: xtask deps]`.
- **Cross-target compilation**: compile every non-host-only crate cleanly under Clippy `-D warnings` for Windows (`x86_64-pc-windows-msvc`) and Linux (`x86_64-unknown-linux-musl`) `[Tool: xtask targets]`.

---

## 4. Lint Suppressors, Safety, and Library Purity

- **Zero `#[allow(...)]` policy**: forbid `#[allow]` and unreasoned attributes via `clippy::allow_attributes = "deny"` and `clippy::allow_attributes_without_reason = "deny"`. Express narrow, justified exceptions with `#[expect(lint, reason = "...")]` so the compiler fails automatically once the underlying lint clears, and rely on `clippy.toml` (`allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`) instead of file-level test suppressions `[Tool: clippy]`.
- **Adapter-confined `unsafe`**: restrict `unsafe` to approved platform and rendering adapters (including the macOS media adapter) plus the `NativeSurfaceHandle::from_native` and `NativeViewHandle::from_macos_ns_view` constructor declarations in `oxiview-base` ([unsafe-panic-errors.md](unsafe-panic-errors.md)) `[Tool: xtask + surface_boundary]`; require explicit inner `unsafe {}` blocks (`unsafe_op_in_unsafe_fn = "deny"`), adjacent `// SAFETY:` proofs (`clippy::undocumented_unsafe_blocks = "deny"`), and `# Safety` Rustdoc sections (`clippy::missing_safety_doc = "deny"`) `[Tool: rustc/clippy]`.
- **Pure domain isolation (Functional Core / Imperative Shell)**: forbid non-test production sources (`src/**`) in `pure-domain = true` crates (`oxiview-base`, `oxiview-reactive`, `oxiview-scene`, `oxiview-layout`, `oxiview-style`, `oxiview-core`, `oxiview-widgets`, `oxiview-widgets-extra`) from referencing ambient OS clocks (`std::time::{Instant, SystemTime}`), filesystem/network/process/environment APIs (`std::fs`, `std::net`, `std::process`, `std::env`), or OS thread spawning (`std::thread::{spawn, Builder}`). Monotonic timestamps (`Duration`), preferences, fonts, and external inputs enter explicitly via values or ports from the imperative shell (`oxiview-platform*`, `oxiview-window`, `oxiview-app`, and system font discovery in `oxiview-text`; [ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)) [ADR-0005](../adr/0005-fine-grained-reactivity.md) permits OS thread spawning only in the explicit `BackgroundPool::new` worker-pool constructor. `[Tool: xtask style]`.
- **Panic-free library production paths**: enforce `unwrap_used = "deny"`, `expect_used = "deny"`, and `panic = "deny"` `[Tool: clippy]`, together with `todo = "deny"`, `unimplemented = "deny"`, and `dbg_macro = "deny"` `[Tool: clippy]`.
- **Terminal-quiet libraries**: enforce `print_stdout = "deny"` and `print_stderr = "deny"` across library crates; CLI binaries, `xtask`, examples, and last-resort process-abort boundaries opt in narrowly with `#[expect(..., reason = "...")]` `[Tool: clippy]`.
- **Curated readability lints**: enforce `cast_lossless` and `redundant_clone` `[Tool: clippy]`, plus `cloned_instead_of_copied`, `explicit_iter_loop`, `manual_let_else`, `semicolon_if_nothing_returned`, and `uninlined_format_args` `[Tool: clippy]`.
- **Milestone-tracked deferred work**: reference an explicit milestone in every `TODO` or `FIXME` comment inside `crates/` (for example, `// TODO(M12): ...`) `[Tool: xtask style]`.

---

## 5. Structured Observability (`tracing`)

Follow Section 1.6 for event/span level semantics and hot-path allocation rules.

- **Canonical `<domain>.<operation>` span names**: every `info_span!`, `debug_span!`, and `trace_span!` literal in `crates/*/src/**` must use a dotted lowercase `snake_case` `<domain>.<operation>` name from one of the 11 framework domains below `[Tool: xtask style]`.

| Domain | Owning crates | Standard span names | Standard scalar fields |
| --- | --- | --- | --- |
| `platform` | `oxiview-platform`, `oxiview-platform-macos`, `oxiview-platform-windows`, `oxiview-platform-headless` | `platform.event_batch`, `platform.menu_sync`, `platform.clipboard` | `window_id` |
| `window` | `oxiview-window` | `window.turn`, `window.frame`, `window.resize`, `window.present` | `window_id`, `frame_id`, `present_outcome` |
| `app` | `oxiview-app` | `app.window_open`, `app.theme_reload`, `app.watcher_event` | `window_id` |
| `reactive` | `oxiview-reactive` | `reactive.flush`, `reactive.scope_dispose` | `dirty_nodes` |
| `ui` | `oxiview-core` | `ui.dispatch`, `ui.hit_test`, `ui.paint`, `ui.paint_update`, `ui.reconcile`, `ui.overlay_place` | `window_id`, `frame_id`, `dirty_nodes` |
| `style` | `oxiview-style` | `style.theme_compile`, `style.resolve`, `style.motion_step` | `dirty_nodes` |
| `layout` | `oxiview-layout` | `layout.inputs`, `layout.compute`, `layout.scroll_settle` | `window_id`, `dirty_nodes` |
| `text` | `oxiview-text` | `text.shape`, `text.draw`, `text.edit_apply` | `glyphs` |
| `widgets` | `oxiview-widgets`, `oxiview-widgets-extra` | `widgets.virtual_sync`, `widgets.collection_measure` | `dirty_nodes` |
| `scene` | `oxiview-scene` | `scene.encode`, `scene.retain_update` | `primitives` |
| `render` | `oxiview-render-cpu`, `oxiview-render-wgpu` | `render.acquire_drawable`, `render.upload_glyphs`, `render.rasterize`, `render.submit` | `window_id`, `frame_id`, `glyphs`, `primitives`, `present_outcome` |

---

## 6. Testing and Documentation Hygiene

Follow Section 1.7 for `<subject>_<scenario>_<expected_outcome>` naming and deterministic headless test design, alongside [testing-snapshots.md](testing-snapshots.md) and [testing-performance.md](testing-performance.md).

- **No raw sleeps in crate tests**: synchronize tests with virtual clocks, channels, or barriers; forbid raw `thread::sleep` calls in `crates/**` tests unless narrowly scoped with `#[expect(..., reason = "...")]` for OS filesystem-watcher integration `[Tool: xtask style]`.
- **Documentation links, symlinks, frontmatter, and README parity**: validate relative Markdown links across `AGENTS.md`, `docs/`, skills, and workspace `README`s, single-line skill frontmatter, relative `CLAUDE.md` / `GEMINI.md` / `.claude/skills` symlinks, and bilingual `README` parity `[Tool: xtask docs]`.
