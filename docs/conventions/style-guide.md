# Rust style and engineering guide

Optimize every module, signature, and comment for local reasoning by the next reader, without chasing cross-crate call graphs.
Delegate mechanical invariants to automated verification rather than human or agent memory.
Spend authoring and review attention where static tools cannot judge: deep module seams, physical units, and hot-path frame discipline.

Every rule carries an explicit enforcement badge:

- **`[Review-Only]`** — Semantic or architectural judgment that static tools cannot verify. All `[Review-Only]` rules are co-located in Section 1 so authors and reviewers focus cognitive and context budget where tools cannot help.
- **`[Tool: <check>]`** — Enforced automatically today on every `cargo xtask verify` (`rustc`, `clippy`, `xtask fmt`, `xtask deps`, `xtask targets`, `xtask docs`, and boundary tests).
- **`[Tool-Pending: Phase 2 — <check>]`** — Deterministic rule ratified in Phase 1 for automated enforcement via `[workspace.lints]`, `clippy.toml`, or `xtask style` in Phase 2, then promoted to `[Tool: ...]`.

Pure Rust Builders and function components are the primary API surface ([ADR-0059](../adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md)); when authoring or reviewing optional `.oxi` files (`oxi_module!`, `oxi_view!`) or inline `view!` markup, also follow the [.oxi and view! style guide](oxi-style-guide.md).

---

## 1. Judgment Rules (`[Review-Only]`)

### 1.1 Deep Modules and Narrow Seams `[Review-Only]`

Absorb platform lifecycle, layout protocol details, reactive binding wiring, and GPU resource state behind small, self-contained interfaces ([architecture](../architecture.md), [api-stability.md](api-stability.md)). Expose owned domain types and complete domain operations rather than pass-through wrappers, shallow getter/setter bags, or leaked third-party vocabulary (`kurbo`, `peniko`, `taffy`, `parley`, `wgpu`, `objc2`).

```rust
// Good: caller states intent in domain terms; staging and layout invalidation stay internal.
pub fn commit_text(&mut self, id: NodeId, text: &str) -> Result<(), UiError>;

// Avoid: leaks internal storage seams and forces callers to sequence multi-step invariants.
pub fn editor_buffer_mut(&mut self, id: NodeId) -> Option<&mut parley::PlainEditor<Brush>>;
pub fn mark_text_layout_dirty(&mut self, id: NodeId);
```

### 1.2 Physical Units, Coordinate Spaces, and Failure Contracts in Rustdoc `[Review-Only]`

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

### 1.3 Comments, Module Headers, and File Item Order `[Review-Only]`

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

### 1.4 Canonical Type Roles and Method Verbs `[Review-Only]`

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

### 1.5 Hot-Path Discipline, Tracing Levels, Buffer Reuse, and Safe Float Bounds `[Review-Only]`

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

### 1.6 Behavioral, Hermetic Tests `[Review-Only]`

Name unit and integration tests `<subject>_<scenario>_<expected_outcome>` (for example, `overlay_escape_key_dismisses_topmost_modal`). Test observable contracts, boundary values, and error branches through public APIs rather than private struct fields so internal refactors keep tests intact. Drive time, motion sampling, and input replay deterministically with virtual `Duration`s, the headless platform backend (`HeadlessPlatform`), and `Driver`.

---

## 2. File Organization, Module Layout, and Visibility

Follow Section 1.3 for top-to-bottom item ordering and semantic `//!` headers. Tool checks enforce the structural bounds below:

- **Production file length**: keep non-test `.rs` files under `crates/*/src/**` (excluding `tests.rs` and `*_tests.rs`) at or below a **hard cap of `800` lines**, targeting **`<= 550` lines** by splitting cohesive submodules along domain seams `[Tool-Pending: Phase 2 — xtask style]`.
- **Inline test block length**: keep inline `#[cfg(test)] mod tests` blocks inside production files at or below **`80` lines**; place larger test suites in sibling `tests.rs` or `<topic>_tests.rs` files `[Tool-Pending: Phase 2 — xtask style]`.
- **Modern module paths**: use `foo.rs` paired with `foo/bar.rs`; omit `foo/mod.rs` inside `crates/*/src/**` `[Tool-Pending: Phase 2 — xtask style]`.
- **Module doc header presence**: begin every non-test `.rs` file in `crates/*/src/**` with a non-empty `//!` module doc comment `[Tool-Pending: Phase 2 — xtask style]`.
- **Narrowest visibility and public Rustdoc**: default items to private, `pub(super)`, or `pub(crate)` rather than unreachable intermediate `pub`, enforced via `unreachable_pub = "deny"` and `missing_docs = "deny"` `[Tool-Pending: Phase 2 — rustc]`.
- **Workspace formatting**: format all Rust sources under [rustfmt.toml](../../rustfmt.toml) (`edition = "2024"`, `style_edition = "2024"`) `[Tool: xtask fmt]`.

---

## 3. Signatures, Naming, and Value Contracts

Follow Section 1.4 for type-role and verb semantics. Automated checks enforce the signature gates below:

- **`*Options` naming**: name configuration types `*Options`; forbid `pub struct`, `pub enum`, and `pub type` items ending in `Config` inside `crates/` `[Tool-Pending: Phase 2 — xtask style]`.
- **Getter prefix ban**: forbid zero-argument `pub fn get_*(&self)` reader methods inside `crates/` `[Tool-Pending: Phase 2 — xtask style]`.
- **Boolean parameter cap**: forbid `pub fn` items taking **2 or more** bare `bool` parameters inside `crates/`; pass domain enums or an `*Options` struct instead `[Tool-Pending: Phase 2 — xtask style]`.
- **Positional parameter cap**: accept at most **6** positional parameters (`too-many-arguments-threshold = 6` in `clippy.toml`), grouping related arguments into an `*Options` or domain struct `[Tool-Pending: Phase 2 — clippy]`.
- **`#[must_use]` contracts**: annotate pure builders (`View`, `AppWindow`), value specifications (`*Style`, `*Patch`, `*Options`, `*Spec`), and RAII tokens (`*Guard`, `*Lease`) with `#[must_use]`, and enforce `clippy::return_self_not_must_use = "deny"` `[Tool-Pending: Phase 2 — xtask style + clippy]`.
- **Bounded-context dependency direction**: enforce crate allowlists, third-party consumer restrictions, license policy, and vendor patch checksums via [xtask/layers.toml](../../xtask/layers.toml), [deny.toml](../../deny.toml), and [dependencies.md](dependencies.md) `[Tool: xtask deps]`.
- **Cross-target compilation**: compile every non-host-only crate cleanly under Clippy `-D warnings` for Windows (`x86_64-pc-windows-msvc`) and Linux (`x86_64-unknown-linux-musl`) `[Tool: xtask targets]`.

---

## 4. Lint Suppressors, Safety, and Library Purity

- **Zero `#[allow(...)]` policy**: forbid `#[allow]` and unreasoned attributes via `clippy::allow_attributes = "deny"` and `clippy::allow_attributes_without_reason = "deny"`. Express narrow, justified exceptions with `#[expect(lint, reason = "...")]` so the compiler fails automatically once the underlying lint clears, and rely on `clippy.toml` (`allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`) instead of file-level test suppressions `[Tool-Pending: Phase 2 — clippy]`.
- **Adapter-confined `unsafe`**: restrict `unsafe` to approved platform and rendering adapters plus the single `NativeSurfaceHandle` constructor declaration in `oxiview-base` ([unsafe-panic-errors.md](unsafe-panic-errors.md)) `[Tool: xtask + surface_boundary]`; require explicit inner `unsafe {}` blocks (`unsafe_op_in_unsafe_fn = "deny"`), adjacent `// SAFETY:` proofs (`clippy::undocumented_unsafe_blocks = "deny"`), and `# Safety` Rustdoc sections (`clippy::missing_safety_doc = "deny"`) `[Tool-Pending: Phase 2 — rustc/clippy]`.
- **Panic-free library production paths**: enforce `unwrap_used = "deny"`, `expect_used = "deny"`, and `panic = "deny"` `[Tool: clippy]`, together with `todo = "deny"`, `unimplemented = "deny"`, and `dbg_macro = "deny"` `[Tool-Pending: Phase 2 — clippy]`.
- **Terminal-quiet libraries**: enforce `print_stdout = "deny"` and `print_stderr = "deny"` across library crates; CLI binaries, `xtask`, examples, and last-resort process-abort boundaries opt in narrowly with `#[expect(..., reason = "...")]` `[Tool-Pending: Phase 2 — clippy]`.
- **Curated readability lints**: enforce `cast_lossless` and `redundant_clone` `[Tool: clippy]`, plus `cloned_instead_of_copied`, `explicit_iter_loop`, `manual_let_else`, `semicolon_if_nothing_returned`, and `uninlined_format_args` `[Tool-Pending: Phase 2 — clippy]`.
- **Milestone-tracked deferred work**: reference an explicit milestone in every `TODO` or `FIXME` comment inside `crates/` (for example, `// TODO(M12): ...`) `[Tool-Pending: Phase 2 — xtask style]`.

---

## 5. Structured Observability (`tracing`)

Follow Section 1.5 for event/span level semantics and hot-path allocation rules.

- **Canonical `<domain>.<operation>` span names**: every `info_span!`, `debug_span!`, and `trace_span!` literal in `crates/*/src/**` must use a dotted lowercase `snake_case` `<domain>.<operation>` name from one of the 11 framework domains below `[Tool-Pending: Phase 2 — xtask style]`.

| Domain | Owning crates | Standard span names | Standard scalar fields |
| --- | --- | --- | --- |
| `platform` | `oxiview-platform`, `oxiview-platform-macos`, `oxiview-platform-headless` | `platform.event_batch`, `platform.menu_sync`, `platform.clipboard` | `window_id` |
| `window` | `oxiview-window` | `window.turn`, `window.frame`, `window.resize`, `window.present` | `window_id`, `frame_id`, `present_outcome` |
| `app` | `oxiview-app` | `app.window_open`, `app.theme_reload`, `app.watcher_event` | `window_id` |
| `reactive` | `oxiview-reactive` | `reactive.flush`, `reactive.scope_dispose` | `dirty_nodes` |
| `ui` | `oxiview-core` | `ui.dispatch`, `ui.hit_test`, `ui.paint`, `ui.paint_update`, `ui.reconcile`, `ui.overlay_place` | `window_id`, `frame_id`, `dirty_nodes` |
| `style` | `oxiview-style` | `style.theme_compile`, `style.resolve`, `style.motion_step` | `dirty_nodes` |
| `layout` | `oxiview-layout` | `layout.inputs`, `layout.compute`, `layout.scroll_settle` | `window_id`, `dirty_nodes` |
| `text` | `oxiview-text` | `text.shape`, `text.draw`, `text.edit_apply` | `glyphs` |
| `widgets` | `oxiview-widgets` | `widgets.virtual_sync`, `widgets.collection_measure` | `dirty_nodes` |
| `scene` | `oxiview-scene` | `scene.encode`, `scene.retain_update` | `primitives` |
| `render` | `oxiview-render-cpu`, `oxiview-render-wgpu` | `render.acquire_drawable`, `render.upload_glyphs`, `render.rasterize`, `render.submit` | `window_id`, `frame_id`, `glyphs`, `primitives`, `present_outcome` |

---

## 6. Testing and Documentation Hygiene

Follow Section 1.6 for `<subject>_<scenario>_<expected_outcome>` naming and deterministic headless test design, alongside [testing-snapshots.md](testing-snapshots.md) and [testing-performance.md](testing-performance.md).

- **No raw sleeps in crate tests**: synchronize tests with virtual clocks, channels, or barriers; forbid raw `thread::sleep` calls in `crates/**` tests unless narrowly scoped with `#[expect(..., reason = "...")]` for OS filesystem-watcher integration `[Tool-Pending: Phase 2 — xtask style]`.
- **Documentation links, symlinks, frontmatter, and README parity**: validate relative Markdown links across `AGENTS.md`, `docs/`, skills, and workspace `README`s, single-line skill frontmatter, relative `CLAUDE.md` / `GEMINI.md` / `.claude/skills` symlinks, and bilingual `README` parity `[Tool: xtask docs]`.
