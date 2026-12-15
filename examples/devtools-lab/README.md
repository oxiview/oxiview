# DevTools Lab

DevTools Lab is a Linear Precision task-board application that exercises every M11 Developer Tools capability in `oxiview`:

- **Labeled reactive graph**: `tasks`, `filter_index`, `draft_title`, `appearance_index`, `next_id`, `interaction_count`, derived memos (`completed_count`, `progress_ratio`), and labeled effects (`sync_progress_bar`, `sync_filtered_tasks`, `render_counters`, `render_progress_label`, `render_task_status_*`) wired for the Inspector's Signals dependency DAG and trigger trace.
- **Retained UI controls**: keyed `For` task rows with toggle and filter controls, a `TextField` task composer, an animated `Progress` bar that settles under Reduce Motion and when idle, and tabular live counters.
- **In-process Inspector**: enabled via `AppRunOptions::with_devtools(DevtoolsOptions)` (`Cmd+Alt+I` on macOS, `Ctrl+Shift+I` on other platforms).
- **Opt-in hot patching**: behind `--features hot-patch`, mounts the task board via `AppWindow::hot_hosted` so `subsecond` patches remount the view tree while preserving host-owned reactive signals.

## CLI modes

| Mode | Command | Opens window? | Purpose |
| --- | --- | --- | --- |
| Headless journey | `cargo run --release -p devtools-lab -- --headless` | No | Runs the deterministic full-journey check: opens Inspector via shortcut, selects a node in Elements and verifies the target Scene highlight, verifies Pick Mode consumes pointer input without invoking app handlers, records reactive trigger traces with causing signals, profiles frames and exports Chrome Trace JSON to `target/xtask/devtools-lab-trace.json`, records and replays `.oxirec.json` with Scene digest parity, and verifies 0 idle frames in both windows. |
| Headless + hot patch | `cargo run --release -p devtools-lab --features hot-patch -- --headless` | No | Runs the full headless journey plus a `oxiview::hot::simulate_patch()` remount check verifying host-owned signal survival and 0 idle frames. |
| Review PNG export | `cargo run --release -p devtools-lab -- --render [DIR]` | No | Exports CPU-rendered PNGs (`board-light.png`, `board-dark.png`, `inspector-elements-light.png`, `inspector-elements-dark.png`, `inspector-signals-light.png`) into `DIR` (default `target/xtask/devtools-lab-render`). |
| Native smoke | `cargo run --release -p devtools-lab -- --native-smoke` | Yes (macOS) | Opens a bounded native macOS window (12 s watchdog), verifies initial paint, and checks 0 idle frame events over 1.5 s. Requires owner desktop readiness. |
| Interactive | `cargo run -p devtools-lab` | Yes (macOS) | Opens the interactive task board on macOS. Press `Cmd+Alt+I` to toggle the Inspector window. |

## Manual Rust hot-patching procedure (`dx serve --hotpatch`)

Hot patching uses `subsecond` (`oxiview-hotpatch`) connected to a local `dioxus-cli` 0.7.x devserver.

1. **Install `dioxus-cli` 0.7.x** (if not already installed):
   ```sh
   cargo install dioxus-cli --version 0.7.*
   # or with cargo-binstall:
   cargo binstall dioxus-cli@0.7
   ```
2. **Invoke `~/.cargo/bin/dx` explicitly**:
   > **Note:** On macOS systems with Deno installed via Homebrew, `dx` on `PATH` (for example `/opt/homebrew/bin/dx`) may resolve to Deno's `dx` wrapper rather than `dioxus-cli`. Always invoke `~/.cargo/bin/dx` directly (or verify `~/.cargo/bin/dx --version`).
3. **Launch DevTools Lab under hot patching**:
   ```sh
   ~/.cargo/bin/dx serve --hotpatch --package devtools-lab --features hot-patch
   ```
4. **Verify state survival**:
   - Click a task row or add a task in the running window so the completion counter and progress bar change.
   - Edit a layout string, padding, or badge label in `examples/devtools-lab/src/view.rs` and save.
   - `dx` patches the running binary in place, `oxiview-hotpatch` wakes the window, and `AppWindow::hot_hosted` remounts `build_board_view` in a fresh child scope while keeping `BoardState` signals intact.
