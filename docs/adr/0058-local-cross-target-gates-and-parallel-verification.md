---
status: accepted
---

# Verification: local Windows/Linux static Clippy gates and parallel test scheduling

## Context

The framework prioritizes macOS, with native Windows and Linux ports scheduled for M14 and M15. With no CI budget, verification runs on the macOS development machine through `cargo xtask`. [ADR-0018](0018-macos-first-headless-backend-hedge.md) · [ADR-0019](0019-local-only-verification.md) · [Roadmap](../roadmap.md)

After M9 and the post-M9 architecture decoupling ([ADR-0054](0054-window-runtime-and-open-node-attachments.md), [ADR-0055](0055-public-facade-and-managed-window-host.md)), the workspace had 20 framework crates, 88 test binaries, and 26 pixel snapshots. `cargo test --workspace` ran the test binaries sequentially, and the CPU rasterization and glyph shaping dependencies `vello_cpu`, `fearless_simd`, `swash`, `skrifa`, and `harfrust` built at `opt-level = 0`. Only `vello_common` already had a higher optimization level. Ordinary `cargo xtask verify` took about 161 seconds warm and 477 seconds cold, slowing small-batch commits.

Without Windows or Linux CI runners, macOS-specific `cfg` assumptions, Unix-only imports, and host build requirements could enter platform-neutral crates undetected. For example, `fontique`'s default Linux `fontconfig` probe uses `pkg-config` during the build.

## Decision

1. **Run a local Windows and Linux static Clippy gate.** Set `cross-targets = ["x86_64-unknown-linux-musl", "x86_64-pc-windows-msvc"]` in `xtask/layers.toml`. `cargo xtask targets` checks every registered framework crate unless it is marked `host-only = true`. Only `oxiview-platform-macos` is exempt, so the gate covers 19 of 20 crates, including `oxiview-render-wgpu`, `oxiview-app`, and the public `oxiview` facade. It runs `cargo clippy --target <triple> ... -- -D warnings` to emit `.rmeta` metadata without cross-linking, VMs, or cross-platform test execution. `cargo xtask doctor` checks for the required target standard libraries in `rustlib`. If either is missing, it exits with code `2` and prints the `rustup target add` command for the developer to run. `cargo xtask verify` runs `targets` after `lint`. [ADR-0020](0020-cargo-workspace-xtask-stable.md)

2. **Use `fontconfig-dlopen` for Linux font discovery.** Enable `fontique`'s `fontconfig-dlopen` feature in `oxiview-text` for `target_os = "linux"`. Linux builds load `libfontconfig` dynamically at runtime and fall back to pure-Rust `fonts.conf` parsing when the library is unavailable. This removes the need for host `pkg-config` or a Linux C sysroot for font discovery in cross-target checks and minimal Linux builds. [ADR-0010](0010-pure-rust-text-stack.md)

3. **Schedule test binaries inside `xtask` and optimize rasterization and shaping in debug builds.** Build `vello_cpu`, `fearless_simd`, `swash`, `skrifa`, and `harfrust` at `opt-level = 2` alongside `vello_common` in the `dev` and `test` profiles. Keep `oxiview-*` crates at `opt-level = 0` with full debug assertions. `cargo xtask test` compiles workspace test binaries once with `cargo test --workspace --no-run --message-format=json`. It runs the Cargo-locking artifact boundary tests sequentially first, then runs the remaining binaries in a bounded worker pool with a single GPU-adapter slot. It runs `cargo test --doc` for library crates containing doctest fences or `include_str!`. The scheduler runs the full suite, including pixel snapshots, CLI replay, GPU tests, and `compile_fail` doctests.

## Considered Options

- **Require `cargo-nextest`.** This would add a mandatory developer tool and leave `xtask` responsible for sequencing Cargo-locking tests and enforcing a single Metal GPU-adapter slot.
- **Move snapshot and CLI replay tests out of ordinary verification.** Skipping these tests or placing them in a separate slow tier would weaken the pre-commit gate under local-only verification. [ADR-0019](0019-local-only-verification.md)
- **Defer cross-target checks to M14 and M15 or run tests under emulation, Wine, or VMs.** Deferral would let portability issues accumulate across 19 crates. Running emulated tests would add runtime infrastructure before native platform backends exist. Clippy's metadata checks catch API, `cfg`, and dependency incompatibilities in seconds.
- **Require a Linux C sysroot and cross `pkg-config` on macOS for `fontique`.** This adds fragile host configuration for font discovery that `fontconfig-dlopen` can handle through dynamic loading and its pure-Rust XML fallback.

## Consequences

- Every `cargo xtask verify` runs Clippy with `-D warnings` for Windows (`x86_64-pc-windows-msvc`) and Linux (`x86_64-unknown-linux-musl`) across registered crates eligible for cross-target checking. Newly scaffolded crates in `xtask/layers.toml` enter the gate by default.
- Parallel execution and optimized rasterization and shaping let ordinary verification preserve every existing test and snapshot gate at a fraction of the previous wall-clock time using the built-in runner.
- Developers setting up a machine must install the two Rust target standard libraries reported by `cargo xtask doctor`.
