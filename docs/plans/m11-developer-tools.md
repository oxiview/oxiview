# M11 — Developer tools

M11 gives oxiview built-in developer tools owned by the framework: an in-process Inspector window for the retained UI tree and computed box models, a live signal dependency graph and trigger trace, per-frame stage profiling with Chrome/Perfetto trace export, deterministic event recording and headless replay, and opt-in Rust binary hot patching via `subsecond`. The new [devtools-lab](../../examples/devtools-lab/README.md) task board exercises every capability on macOS and in headless replay, and the same workflows join the bilingual [oxiview-ui-design](../../examples/oxiview-ui-design/README.md) showcase. [Roadmap](../roadmap.md) · [Developer tools](../adr/0016-devtools-in-framework.md) · [Inspector by snapshot](../adr/0074-cross-thread-inspector-by-snapshot.md) · [Hot patching adapter](../adr/0075-subsecond-hot-patching-adapter.md) · [Event recording and replay](../adr/0076-event-recording-and-deterministic-replay.md) · [M10 acceptance record](m10-compositing-and-external-content.md#acceptance-record)

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| 1. Reactive introspection | Add optional labels (`Signal::set_label`, `Memo::set_label`, `EffectHandle::set_label` accepting `&'static str` or `Cow<'static, str>`), `#[track_caller]` creation `Location`, and always-on write/run counters in `oxiview-reactive`. Expose `graph_snapshot() -> Result<GraphSnapshot>` with opaque stable `ReactiveNodeId`s for scopes, signals, and computations (Effect/Memo). Add a bounded runtime-toggled trigger trace (`set_trigger_trace(Option<usize>)`, `take_trigger_trace()`), and re-export through the facade's `reactive` module. | Unit tests cover signal→memo→effect graph shape, node removal on disposal, causing-signal attribution in trigger traces, ring capacity bounds, and zero recording when disabled. `cargo xtask bench --m3` shows no regression beyond threshold. |
| 2. Core UI inspection | Add read-only `UiTree::inspect(&self, InspectOptions) -> InspectSnapshot` over committed state in paint order (id, parent, depth, debug name/kind, semantics role and name, window-space bounds, box model, style summary, state flags, focusable, scroll offset, and embedded `UiDiagnostics`). Add geometric `UiTree::inspect_hit(point)` including non-interactive nodes, and `UiTree::set_inspector_highlight(Option<InspectHighlight>)` painting a top-most box-model overlay and label without adding nodes or affecting hit testing. | Tests verify snapshot fields on a nested Flex/Grid tree, unchanged layout-pass and paint counters after `inspect()`, exactly one frame request per highlight set/clear followed by idle, and unchanged application hit testing under an active highlight. |
| 3. `oxiview-devtools`, frame profiling, and Chrome trace export | Create `oxiview-devtools` (`context = "developer-tools"`) registered in `xtask/layers.toml`. Add runtime-toggled per-frame stage profiling (events, reactive flush, layout, scene paint, render/submit, total) in `oxiview-window` / `oxiview-app` measured exclusively with the window endpoint clock and stored in a bounded ring. Add `oxiview_devtools::trace::chrome_trace_json(frames, trigger_trace)` emitting Chrome Trace Event JSON (`traceEvents`, `ph: "X"`, µs `ts`/`dur`, `pid`, `tid` = window id). | Headless tests verify 3 driven frames produce 3 ordered stage profiles and idle adds none. Exported JSON parses with `serde_json` and matches a golden structural test with all required Chrome/Perfetto fields. |
| 4. Event recording and headless replay | Implement versioned JSON event recording (`format_version: 1`, `.oxirec.json`) with an owned `RecordedEvent` mirror of `WindowEvent` and `Unsupported { kind }` fallback in `oxiview-devtools::recording`. Hook `EventRecorder` into `ManagedWindow::observe`. Add `oxiview_app::replay_headless(recording, app_factory) -> ReplayReport` behind `oxiview-app/devtools`. | Tests verify JSON round-trip equality, typed version-mismatch errors, identical final Scene digests across two replays of a recorded headless session (pointer, keys, IME commit, resize, clipboard reply) matching the live session digest, and refusal of unsupported events unless `allow_partial` is set. |
| 5. Hot patching adapter | Create unsafe-eligible adapter `oxiview-hotpatch` (`subsecond =0.7.10`, `subsecond-types =0.7.10`, `tungstenite =0.28.0`) with an anti-corruption devserver message parser, single guarded `subsecond::apply_patch` call, `connect_from_env()`, `on_patch()`, and `hot_call()`. Wire `oxiview-app/hot-patch` to wake windows via `WindowWaker`, remount views inside a fresh child scope while preserving host/app-owned signals, and rebuild failed/panicking windows with `hot_patch.window_rebuilt`. Expose `oxiview::hot` and update unsafe conventions, `AGENTS.md`, and style/boundary gates. | Unit tests parse `HotReload` and other message fixtures, reject mismatched `pid`/`build_id`, and pin env-var names without `dx`. Simulated patch tests verify app-owned signal survival and idle settlement on remount, plus window rebuild on builder failure. `cargo xtask deps` and `cargo xtask targets` pass. |
| 6. Inspector window and app wiring | Build the Linear Precision Inspector window in `oxiview-devtools` with **Elements** (Tree + search, properties `VirtualTable`, box-model readout), **Signals** (DAG graph, selected-node details, trigger trace list), **Performance** (`Flamegraph`/stage list, start/stop, native file-panel trace export), and **Recording** (start/stop, save via file panel, event count) tabs. Wire `AppRunOptions::with_devtools(DevtoolsOptions)` behind `oxiview-app/devtools` with `Cmd+Alt+I` (macOS) / `Ctrl+Shift+I` (other) and menu toggle, throttled per-frame snapshot pushes, and click-to-pick consumption. Expose `oxiview::devtools` and distinguish it from `extra-devtools`. | Headless multi-window tests verify shortcut toggle, Elements tree listing, selection highlight in the target scene, pick-mode consumption without invoking app handlers, Signals labeled nodes and trigger edges after clicks, valid trace JSON export via stubbed file-panel reply, and zero idle frames in both windows. |
| 7. Window-free `--m11` benchmarks | Add `benches/m11.rs` covering `m11/inspect_snapshot_10k_nodes`, `m11/reactive_graph_snapshot_5k`, `m11/flush_with_trigger_trace`, `m11/record_event`, and `m11/replay_1k_events`. Register `--m11` in `xtask`, `.agents/hooks/confirm_gates.py` (`--m11` window-free, `--m11 --record` gated), hooks tests, verify skill, performance conventions, and `AGENTS.md`. | `cargo xtask bench --m11` runs all five workloads and reports missing baselines cleanly. Hook tests and `cargo xtask verify` pass without running `--record`. |
| 8. Deliver `devtools-lab` | Ship `examples/devtools-lab`, a task board with labeled signals, keyed `For` list, `TextField`, animated progress bar, counters, devtools enabled, and optional `hot-patch`. Provide `--headless` full-journey replay, `--render` review PNGs, and `--native-smoke`. Register in `xtask/layers.toml` and `confirm_gates.py`, and document manual `dx serve --hotpatch` steps using `~/.cargo/bin/dx` (noting PATH `dx` may be Deno). | `cargo run --release -p devtools-lab -- --headless` exits 0 covering Inspector open, select, pick, signal trace, trace export to `target/`, record→replay digest parity, simulated hot patch state survival, and zero idle frames. `cargo xtask verify` passes. |
| 9. Showcase in `oxiview-ui-design` | Add a bilingual (`EN` / `中文`) **Developer Tools** section to [oxiview-ui-design](../../examples/oxiview-ui-design/README.md) with pages for Inspector, Signal Graph, Performance & Trace Export, Record & Replay, and Hot Patching, each with copyable Rust snippets. | `cargo run --release -p oxiview-ui-design -- --headless` visits every new page × locale × appearance, passes glyph and containment audits, and settles to zero frames upon leaving each page. |
| 10. Pixel snapshots for review | Add CPU pixel snapshot tests `m11-inspector-highlight`, `m11-inspector-elements-light`, `m11-inspector-elements-dark`, `m11-inspector-signals`, and `m11-devtools-lab-board` and run them to generate pending review artifacts. | `cargo xtask snapshot --review` lists all five pending snapshots with `actual.png` and `diff.png` under `target/xtask/snapshots/`, ready for owner confirmation before acceptance. |

## Execution model

```mermaid
flowchart LR
    target["Target window thread · UiTree, reactive runtime, profiler"]
    recorder["EventRecorder · ManagedWindow::observe"]
    inspector["Inspector window thread · Elements, Signals, Perf, Recording"]
    hot["Hot-patch WS thread · oxiview-hotpatch"]
    waker["WindowWaker"]
    replay["Headless replay · HeadlessControl"]

    target -->|"throttled snapshots (1/presented frame)"| inspector
    inspector -->|"commands (highlight, pick, profile, record)"| target
    target --> recorder
    recorder -->|".oxirec.json"| replay
    hot -->|"jump table applied"| waker
    waker -->|"remount or rebuild"| target
```

Each window keeps single-threaded ownership of its `UiTree` and reactive runtime. When the Inspector window is open, the target window thread builds read-only plain-data snapshots at most once per presented frame and sends them over a channel; idle windows emit no snapshots and schedule zero frames. Inspector commands (highlight, pick mode, profiling toggle, recording toggle) flow back to the target window thread. Event recording taps `ManagedWindow::observe` using endpoint clock timestamps and replays deterministically through `HeadlessControl`. Under `hot-patch`, the background WebSocket thread applies verified jump tables and wakes all windows through `WindowWaker` so each window remounts its view inside a fresh child scope without losing host-owned signals.

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Inspector window and highlight overlay | Separate native window via `AppContext`, `Cmd+Alt+I` and menu toggle | Multi-window headless replay and CPU snapshots | Scheduled for M14 / M15 (`Ctrl+Shift+I`) |
| Signal dependency graph and trigger trace | Thread-local runtime introspection | Identical thread-local runtime introspection | Identical (pure domain) |
| Frame profiling and Chrome trace export | Endpoint clock stage timings, saved via native file panel | Virtual clock stage ordering and stubbed file panel | Scheduled for M14 / M15 |
| Event recording and deterministic replay | Live capture via `ManagedWindow::observe`, saved as `.oxirec.json` | Live capture and `replay_headless` with Scene digest verification | Scheduled for M14 / M15 |
| Subsecond hot patching | `oxiview-hotpatch` via `dx serve --hotpatch` (`~/.cargo/bin/dx`) | Pure protocol parsing and `simulate_patch()` remount/rebuild tests | Scheduled for M14 / M15 |

## Verification

Ordinary verification is window-free and covers `devtools-lab` and `oxiview-ui-design` headless replays, `--m11` benchmarks, and workspace checks. Native smoke tests and manual `dx serve --hotpatch` sessions open windows and require owner readiness under the [engineering conventions](../../AGENTS.md). Only a human-approved recording may establish performance baselines or accept snapshots. [Performance conventions](../conventions/testing-performance.md) · [Pixel snapshots](../conventions/testing-snapshots.md)

```sh
cargo run --release -p devtools-lab -- --headless
cargo run --release -p oxiview-ui-design -- --headless
cargo xtask bench --m3
cargo xtask bench --m11
cargo xtask verify
```

```sh
cargo run --release -p devtools-lab -- --native-smoke
cargo run --release -p oxiview-ui-design -- --native-smoke
```

## Acceptance record
