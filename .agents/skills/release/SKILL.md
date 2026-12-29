---
name: release
description: Use when auditing which crates belong on crates.io, preparing a release snapshot, tagging release/<version>, or publishing workspace crates to crates.io.
---

# Registry releases

Publish consistent snapshots to `crates.io` while keeping `main` at `version = "0.0.0"` and `publish = false` ([ADR-0073](../../../docs/adr/0073-tagged-registry-release-snapshots.md), [Git conventions](../../../docs/conventions/git-workflow.md#registry-releases-and-tags)).

## 1. Audit and confirm

1. Inspect `crates/*`, root [Cargo.toml](../../../Cargo.toml) (`[patch.crates-io]`), [CHANGELOG.md](../../../CHANGELOG.md), `git tag -l "release/*"`, and `cargo search oxiview --limit 30`.
2. Build the publication set: all workspace crates under `crates/*`, plus `oxiview-vello-cpu` from [vendor/vello_cpu](../../../vendor/vello_cpu) whenever the local `vello_cpu` patch is active. Keep `xtask` and `examples/*` at `publish = false`. Check availability on `crates.io` for any new crate names.
3. Propose a monotonic SemVer pre-release `<version>` strictly greater than `0.0.0` and the latest published version (for example `0.0.1-alpha.2` or `0.1.0-alpha.1`), and promote ready `[Unreleased]` entries in [CHANGELOG.md](../../../CHANGELOG.md) into `## [<version>] - YYYY-MM-DD` on `main` (or before tagging) so the version heading matches `refs/tags/release/<version>`.
4. Confirm `<version>` and the package list with the owner before modifying manifests or publishing.
5. When promoting the changelog entry, review the [website release copy](../../../website/content/release.json) against the confirmed publication set. Follow the [documentation checks](../../../docs/conventions/documentation.md#verification-and-handoff) before tagging.

## 2. Prepare manifests off `main`

1. Start from a clean `main` checkout in detached `HEAD` (or a temporary branch not under `release/*`, such as `prep-release`).
2. In root `Cargo.toml`:
   - Set `[workspace.package]` `version = "<version>"`, `repository = "https://github.com/oxiview/oxiview"`, `keywords = ["gui", "ui", "native", "desktop"]`, `categories = ["gui"]`, and `publish = false`.
   - Pin every internal `oxiview*` entry in `[workspace.dependencies]` (including `oxiview-testing`) to `version = "=<version>"`.
   - While `vendor/vello_cpu` is active: add `exclude = ["vendor/vello_cpu"]` to `[workspace]`, rename `[profile.dev.package.vello_cpu]` to `[profile.dev.package.oxiview-vello-cpu]`, point `vello_cpu` in `[workspace.dependencies]` to `{ package = "oxiview-vello-cpu", version = "=<version>", path = "vendor/vello_cpu", ... }`, remove `[patch.crates-io]`, update `vendor/vello_cpu/Cargo.toml` (`name = "oxiview-vello-cpu"`, `version = "<version>"`, `publish = ["crates-io"]`, `exclude = [".upstream-checksums.toml"]`, remove package-local `resolver`), and replace `[[patches]]` in [xtask/layers.toml](../../../xtask/layers.toml) with `"oxiview-vello-cpu"` in `oxiview-render-cpu`'s `[[external]]` allowlist.
   - Refresh `Cargo.lock` with `cargo metadata --format-version 1 > /dev/null` so external third-party versions do not drift.
3. Across `crates/*/Cargo.toml`:
   - Set `repository.workspace = true`, `keywords.workspace = true`, appropriate `categories`, a concise English `description`, `publish = ["crates-io"]`, and `exclude = ["tests/**", "benches/**", "examples/**"]` (plus `readme = "README.md"` on `oxiview` and `[package.metadata.docs.rs]` targets/features).
   - Create relative `LICENSE-APACHE -> ../../LICENSE-APACHE` and `LICENSE-MIT -> ../../LICENSE-MIT` symlinks in each `crates/*` directory, and update `crates/oxiview/README.md` for `<version>`.

## 3. Verify and tag before publishing

1. Run `cargo xtask verify` (all checks must pass with exit code `0`) and run `cargo package --list` across every publishable package (passing `--target-dir target` for `vendor/vello_cpu/Cargo.toml` so no nested `vendor/*/target` directory is created).
2. Commit the clean release snapshot (`build(release): package <version> snapshot for crates.io`) with no `target/` artifacts and no unsolicited trailers.
3. Create the lightweight release tag **before** running `cargo publish`, move onto the tag in detached `HEAD`, and delete any temporary preparation branch so `release/<version>` exists strictly as `refs/tags/release/<version>` (never as a branch):

```sh
git tag "release/<version>" HEAD
git checkout --detach "refs/tags/release/<version>"
# If a temporary branch such as prep-release was used:
git branch -D prep-release
```

Done when `git status` is clean, `HEAD` equals `git rev-parse "refs/tags/release/<version>"`, and `git show-ref "release/<version>"` lists only `refs/tags/release/<version>`.

## 4. Publish in topological order

From the tagged detached `HEAD`, publish every package in strict topological DAG order (normal, optional, target-specific, and dev-dependencies all pointing forward) with full Cargo verification (never `--no-verify`):

1. `cargo publish --manifest-path vendor/vello_cpu/Cargo.toml --target-dir target` (while active)
2. Foundation, syntax, reactivity, and hot patching (`oxiview-base`, `oxiview-syntax`, `oxiview-reactive`, `oxiview-hotpatch`), then proc-macros and LSP (`oxiview-macros`, `oxiview-lsp`)
3. Ports and leaf adapters (`oxiview-scene`, `oxiview-layout`, `oxiview-platform`, `oxiview-text`, `oxiview-style`, `oxiview-media-macos`)
4. `oxiview-testing` (before crates that declare it in `[dev-dependencies]`)
5. Rendering and platform adapters (`oxiview-render-cpu`, `oxiview-render-wgpu`, `oxiview-platform-headless`, `oxiview-platform-macos`, `oxiview-platform-windows`)
6. Runtime, core, widgets, developer tools, composition root, and facade last (`oxiview-window`, `oxiview-core`, `oxiview-widgets`, `oxiview-widgets-extra`, `oxiview-devtools`, `oxiview-app`, `oxiview`)

## 5. Smoke-test, restore `main`, and report manual tag push

1. Create a standalone consumer project under `~/.tmp/` (outside the workspace) depending on `oxiview = { version = "<version>", features = ["extra", "gpu"] }`, run `cargo +1.100.1 test` to confirm registry resolution and compilation, and delete the temporary directory.
2. Restore the workspace checkout to `main` (`git checkout main`) and confirm `git status` is clean.
3. Do **not** run `git push`. Report the published package count and `<version>`, the local tag `refs/tags/release/<version>` and its full 40-character commit SHA, and instruct the owner how to push the tag manually:

```sh
git push origin refs/tags/release/<version>:refs/tags/release/<version>
```
