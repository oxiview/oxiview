---
status: accepted
---

# Cross-thread Inspector by snapshot and Chrome trace export

Date: 2026-12-15

Implements the Inspector, signal dependency graph, and performance panel requirements in [ADR-0016](0016-devtools-in-framework.md) within the window threading model ([ADR-0003](0003-window-threading-model.md)) and crate layout ([ADR-0021](0021-crate-layout-strategic-ddd.md)).

## Context

Each oxiview window owns its `UiTree` and thread-local reactive runtime on its assigned window thread. An in-process developer Inspector needs to inspect the retained UI tree, computed box models, signal dependency graph, trigger history, and per-frame timings without sharing mutable tree references across threads or distorting the target window's on-demand frame schedule ([ADR-0004](0004-frame-scheduling.md)).

## Decision

- Add a `oxiview-devtools` crate in context `developer-tools` (role `context`), depending only on workspace domain/widget crates plus `serde` and `serde_json`.
- Run the Inspector as a separate in-process window opened through `AppContext`. The target window thread responds to requests and presented frames with **plain-data snapshots** (UI tree, reactive graph, diagnostics, frame profiles) over a channel and applies Inspector commands (node highlight, element pick, profiling toggle, event recording).
- Paint the layout-box highlight overlay directly inside the target tree as a top-most Scene addition. It inserts no UI nodes, does not participate in hit testing, and requests at most one frame per highlight change.
- Gate all Inspector UI and runtime wiring behind the opt-in `devtools` feature (`oxiview-app/devtools` and `oxiview::devtools`). Without `devtools`, no Inspector code is compiled in. Reactive labels and write/run counters stay always-on with minimal overhead; trigger tracing and frame profiling are runtime toggles costing a single branch when disabled.
- Both target and Inspector windows obey on-demand rendering and settle to zero frames when idle.
- Export performance and trigger timelines in Chrome Trace Event JSON format (`traceEvents`, `ph: "X"`, microsecond timestamps and durations), which Perfetto UI and `chrome://tracing` open directly without adding a Tracy or `tracing-subscriber` dependency. Tracy integration is deferred out of M11 scope.

## Considered Options

- **Render the Inspector inside the target window's own `UiTree`.** Avoids cross-thread messaging, but pollutes the inspected tree, layout bounds, focus ring, and frame budgets.
- **Share the target `UiTree` behind a mutex.** Breaks single-threaded ownership of the reactive runtime and risks contention on the window thread.
- **Separate Inspector window communicating by plain-data snapshots.** Chosen. Preserves window-thread isolation, keeps the target tree unpolluted, and works identically in headless multi-window replay and native macOS sessions.

## Consequences

- Snapshot serialization and cloning happen only when the Inspector is open, throttled to at most one push per presented target frame.
- All frame stage timings use the window endpoint clock (`WindowEndpoint::now` / `ManagedWindow::now`) rather than ambient wall-clock `Instant::now`, keeping headless runs deterministic.
- `oxiview::devtools` (runtime Inspector, profiling, recording) is distinct from `oxiview::extra` / `extra-devtools` (reusable `DiffView` and `Flamegraph` widgets).
