---
status: accepted
---

# Subsecond hot patching in an isolated unsafe-eligible adapter

Date: 2026-12-15

Implements the Rust binary hot-patching requirement in [ADR-0016](0016-devtools-in-framework.md) while preserving the workspace unsafe boundary ([ADR-0021](0021-crate-layout-strategic-ddd.md), [ADR-0060](0060-clean-architecture-invariants-and-pure-domain-gates.md)).

## Context

`subsecond` (0.7.10, MIT/Apache-2.0) provides runtime jump-table hot patching for stable Rust binaries built with `dioxus-cli` (`dx serve --hotpatch`), with a small dependency surface (`serde`, `thiserror`, `libc`, `libloading`, `memmap2`). Applying a jump table through `subsecond::apply_patch` is an `unsafe fn`. The official `dioxus-devtools` crate pulls `dioxus-core` and `dioxus-signals`, which do not belong in oxiview.

## Decision

- Add a dedicated adapter crate `oxiview-hotpatch` in context `developer-tools` (role `adapter`) and register it as an unsafe-eligible adapter alongside the platform, rendering, and media adapters.
- Pin `subsecond = "=0.7.10"`, `subsecond-types = "=0.7.10"`, and `tungstenite = { version = "=0.28.0", default-features = false, features = ["handshake"] }` in root `[workspace.dependencies]`, allowing them exclusively in `oxiview-hotpatch` via `xtask/layers.toml`. Do not depend on `dioxus-devtools` or other `dioxus-*` crates.
- Implement a minimal serde anti-corruption mirror of the devserver WebSocket JSON message protocol inside `oxiview-hotpatch`. Expose no `subsecond` or `tungstenite` types in public signatures.
- Restrict `unsafe` in `oxiview-hotpatch` to the single `subsecond::apply_patch` call, guarded by matching `pid` and `build_id` checks and documented with `// SAFETY:`.
- Expose hot patching behind the disabled-by-default `hot-patch` feature (`oxiview-app/hot-patch` and facade `oxiview::hot`).
- **State preservation contract:** When a patch lands, the background WebSocket thread notifies every window thread via `WindowWaker`. Each window re-runs its view builder through `hot_call` inside a fresh child scope and swaps the root view, so signals owned outside the view scope (in host or application state) survive. If the builder returns an error or panics, the window is closed and reopened from its original factory, resetting state and emitting a `hot_patch.window_rebuilt` tracing event.

## Considered Options

- **Depend directly on `dioxus-devtools`.** Rejected because it pulls `dioxus-core` and `dioxus-signals` into the dependency graph and calls `unwrap()` on patch application.
- **Place `subsecond` directly inside `oxiview-app`.** Rejected because `oxiview-app` is the composition root and must retain `unsafe_code = "deny"`.
- **Isolate `subsecond` and WebSocket client in `oxiview-hotpatch`.** Chosen. Keeps unsafe code minimal, auditable, and strictly behind the opt-in `hot-patch` feature.

## Consequences

- `docs/conventions/unsafe-panic-errors.md`, `AGENTS.md`, and any style/boundary checks enumerating unsafe-eligible adapters must include `oxiview-hotpatch`.
- Automated verification runs without `dx` using pure message-parsing fixtures and a test-only `simulate_patch()` hook. Native hot-patch runs require the developer to install `dioxus-cli` 0.7.x manually.
