# DevTools Lab

DevTools Lab is a Linear Precision task-board application that exercises every M11 Developer Tools capability in `oxiview`:

- **Labeled reactive graph**: `tasks`, `filter_index`, `draft_title`, `appearance_index`, `next_id`, `interaction_count`, derived memos (`completed_count`, `progress_ratio`), and labeled effects (`sync_progress_bar`, `sync_filtered_tasks`, `render_counters`, `render_progress_label`, `render_task_status_*`, `render_task_row_*`) wired for the Inspector's Signals dependency DAG and trigger trace.
- **Retained UI controls**: keyed `For` task rows with toggle and filter controls, a `TextField` task composer, an animated `Progress` bar that settles under Reduce Motion and when idle, and tabular live counters.
- **In-process Inspector**: enabled via `AppRunOptions::with_devtools(DevtoolsOptions)` (`Cmd+Alt+I` on macOS, `Ctrl+Shift+I` on other platforms).
- **Opt-in hot patching**: behind `--features hot-patch`, mounts the task board via `AppWindow::hot_hosted` so `subsecond` patches remount the view tree while preserving host-owned reactive signals.

## CLI modes

| Mode | Command | Opens window? | Purpose |
| --- | --- | --- | --- |
| Headless journey | `cargo run --release -p devtools-lab -- --headless` | No | Runs the deterministic full-journey check: opens Inspector via shortcut, selects a node in Elements and verifies the target Scene highlight, verifies Pick Mode consumes pointer input without invoking app handlers, records reactive trigger traces with causing signals, profiles frames and exports Chrome Trace JSON to `target/xtask/devtools-lab-trace.json`, records and replays `.oxirec.json` with Scene digest parity, and verifies 0 idle frames in both windows. |
| Simulated hot patch | `cargo run --release -p devtools-lab --features hot-patch -- --headless` | No | Runs the full headless journey and simulates a remount. Checks host state, exact frame digest and idle settlement. |
| Live hot patch | [Run the two-edit check](#live-hot-patch-check) | No | Uses a real `dx` devserver and checks that changed Rust code renders in the same process. |
| Review PNG export | `cargo run --release -p devtools-lab -- --render [DIR]` | No | Exports CPU-rendered PNGs (`board-light.png`, `board-dark.png`, `inspector-elements-light.png`, `inspector-elements-dark.png`, `inspector-signals-light.png`) into `DIR` (default `target/xtask/devtools-lab-render`). |
| Native smoke | `cargo run --release -p devtools-lab -- --native-smoke` | Yes (macOS) | Opens the board and Inspector (12 s watchdog), checks the initial tasks and Inspector presentation, then verifies 0 idle frame events across both windows over 1.5 s. Requires owner desktop readiness. |
| Interactive | `cargo run -p devtools-lab` | Yes (macOS) | Opens the interactive task board on macOS. Press `Cmd+Alt+I` to toggle the Inspector window. |

## Live hot-patch check

Use Dioxus CLI 0.7.10 to match the workspace's `subsecond` version. Check `~/.cargo/bin/dx --version` first. A Homebrew installation of Deno can also provide a command called `dx`. If needed, install the matching CLI with `cargo install dioxus-cli --version 0.7.10 --locked`.

From the workspace root on macOS, run the window-free check in the default debug profile. The driver toggles task 2 before waiting for a real patch.

```sh
~/.cargo/bin/dx serve --platform macos --renderer native --hot-patch \
  --package devtools-lab --features hot-patch --locked --skip-assets \
  --addr 127.0.0.1 --open false --interactive false \
  --args="--headless --live-hot-patch"
```

1. At the first prompt, change the heading literal `"DevTools Lab"` in [`build_header`](src/view.rs) to `"DevTools Lab + Live"` and save.
2. At the second prompt, restore just that literal and save. Each prompt waits up to 120 seconds.
3. Check for `[PASS] live-hot-patch` and the same process ID at both prompts. The first edit must change the rendered frame, and restoring the heading must restore its original digest. Both remounts must preserve the counters and return to zero idle frames. Stop the devserver with Ctrl+C.

## Interactive macOS check

The following command opens a native window and requires [desktop readiness](../../AGENTS.md).

```sh
~/.cargo/bin/dx serve --platform macos --renderer native --hot-patch \
  --package devtools-lab --features hot-patch --locked --addr 127.0.0.1
```

Toggle a task, then change and restore the heading as above. The title should update in place while the progress bar and task counters keep their values. `AppWindow::hot_hosted` calls the patched builder in a fresh child scope and keeps `BoardState` in the host scope.
