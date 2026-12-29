---
name: verify
description: Use after routine, rendering, or performance changes, or when verification, snapshots, or performance baselines fail; select xtask commands and interpret reports.
---

# Verification

Run all commands from the repository root. Verify locally only.

## Select commands

- During routine iteration, run `cargo xtask fmt`, `cargo xtask style`, `cargo xtask lint`, or `cargo xtask test` as needed; run `cargo xtask deps` for dependency changes.
- For cross-platform dependency or portability changes, run `cargo xtask targets` to check Linux and Windows with Clippy. [ADR-0058](../../../docs/adr/0058-local-cross-target-gates-and-parallel-verification.md)
- Before delivery, run `cargo xtask verify`, which includes `doctor`, `fmt`, `style`, `lint`, `targets`, `test`, `deps`, and `docs`. Run the internal `docs` check through `verify`.
- For changes to public documentation or website inputs, follow [documentation and website synchronization](../../../docs/conventions/documentation.md#verification-and-handoff). Run `npm --prefix website run check:sync` and report any outstanding website or translation differences. Check the live build separately when applicable.
- For rendering changes, run `cargo xtask test`, inspect relevant pixel snapshots and CPU/GPU parity tests, then run `cargo xtask verify`.
- For performance changes, run `cargo xtask bench` or `cargo xtask verify --full`; ordinary verify skips benchmarks. See the [benchmark conventions](../../../docs/conventions/testing-performance.md) for measurement requirements.
- For window-free measurements use `cargo xtask bench --m2` for layout, `--m3` for reactivity and components, `--m4` for text, `--m5` for focus, Actions and themes, `--m6` for editing, `--m7` for virtual collections, `--m8` for interrupted motion and timelines, `--m9` for menus and panels, `--m10` for continuous-layer core and GPU frames, or `--m11` for developer tools. The [M6 fuzz targets](../../../fuzz/README.md) share their regression seeds with stable tests.
- For M7, `cargo xtask bench --m7-native` checks actual 120 Hz presentation and `cargo xtask bench --m7-hitches` checks the 1.2 ms/s limit with Apple Instruments. Both use a two-second warm-up and a ten-second scroll. The M1 idle interval takes thirty seconds. For desktop measurements, announce the workload and expected duration and wait for owner readiness. [Desktop rule](../../../AGENTS.md) · [M7 measurement](../../../docs/conventions/testing-performance.md#m7-virtualization-and-native-scrolling)
- For multiple windows and desktop services run `cargo run --release -p desktop-workbench -- --headless` and `cargo xtask bench --m9`. The [M9 plan](../../../docs/plans/m9-multiple-windows-and-desktop-services.md) describes the separate AppKit exercise and its desktop readiness requirement.
- For interruptible animation run `cargo run --release -p motion-lab -- --headless` and `cargo xtask bench --m8`. The [M8 plan](../../../docs/plans/m8-interruptible-animation.md) describes the native motion and idle check.
- For environment issues, run `cargo xtask doctor`. Report installation commands for missing tools; do not install automatically. For arguments, use `cargo xtask --help` or `cargo xtask help <subcommand>`.

## Read results

Each invocation overwrites `target/xtask/report.json`; preserve results needed for reporting before the next run. When several agents work at once, follow the [multi-agent protocol](../../../docs/conventions/ai-governance.md#multi-agent-protocol): one writer per worktree, scoped checks in subagents, and full `verify` only in the coordinator. Read each check's `name`, `status`, `duration_ms`, `failure_summary`, and `artifacts`, then inspect `target/xtask/<check-name>.log` as needed. `--json` restricts xtask stdout to JSON.

Exit codes: 0 for success; 1 for failed checks; 2 for environment, argument, or xtask errors (takes precedence over 1). verify returns early if doctor fails; other failures are aggregated. Benchmark details are in `performance` and `bench-results.json`, with raw measurements in `bench-1.log` through `bench-3.log`.

## Snapshot failures

1. Run `cargo xtask snapshot --review`; read the reasons and artifact paths.
2. Show the human `actual.png` and `diff.png` and explain the differences. A missing baseline also requires confirmation.
3. Fix unintended changes first. Run `cargo xtask snapshot --accept <name>` only after explicit human confirmation; use `<crate>/<name>` for duplicate names. `--accept all` requires confirmation of every pending item.
4. Rerun tests and verify, then review baseline changes. See the [pixel snapshot conventions](../../../docs/conventions/testing-snapshots.md).

## Performance regressions

First investigate code, benchmark inputs, machine load, and toolchain differences. Run `cargo xtask bench --record` only after the human confirms the change is expected; then run `cargo xtask bench` to confirm reproducibility and review the baseline. A missing initial baseline also requires human confirmation. Never use accept or record to hide failures.

Report the actual commands, exit codes, failure reasons, and unverified areas. Do not report pending metrics as passing.
