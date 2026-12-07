---
status: accepted
---

# Tagged off-main release snapshots before crates.io publication

Date: 2026-12-07

## Context

[ADR-0021](0021-crate-layout-strategic-ddd.md) keeps workspace packages on `main` at `version = "0.0.0"` and `publish = false`, and the root manifest uses `[patch.crates-io]` for the local `vello_cpu` linear-compositing patch. Early `0.0.0-pre-alpha-<hash>` snapshots were prepared on local `release/*` branches: SemVer ranked them below the `0.0.0` placeholder on crates.io, Cargo stripped `[patch.crates-io]` during packaging, and keeping `release/*` as branches collided with tag names while leaving mutable refs for immutable registry artifacts.

## Decision

1. **Keep `main` unpublishable.** `main` retains `version = "0.0.0"`, `publish = false`, and local `[patch.crates-io]` overrides. Release-manifest changes are never merged back into `main`.
2. **Monotonic pre-release versions and exact internal pins.** Registry snapshots prior to `1.0.0` use monotonic SemVer pre-releases greater than `0.0.0` (starting with `0.0.1-alpha.1`) and exact `=<version>` requirements across all published `oxiview*` packages. While the local `vello_cpu` patch remains necessary, publish `vendor/vello_cpu` as `oxiview-vello-cpu` at the same version and exclude `vendor/vello_cpu` from workspace membership on the release commit.
3. **Tag `refs/tags/release/<version>` before `cargo publish`.** Commit the verified release manifests off `main` after `cargo xtask verify` passes, create the lightweight Git tag `release/<version>` on that exact commit, delete any temporary preparation branch so `release/*` exists strictly as tags (never branches), and run `cargo publish` from the tagged commit in topological order without `--no-verify`. Every uploaded `.crate` archive therefore records the tagged commit SHA in `.cargo_vcs_info.json`.
4. **Restore `main` and leave tag pushing manual.** After verifying a standalone out-of-workspace consumer against `crates.io`, switch the working tree back to `main`. Never push tags automatically; report the tag name, commit SHA, and manual `git push origin refs/tags/release/<version>:refs/tags/release/<version>` command to the owner.

## Considered Options

- **Bump versions and `publish = ["crates-io"]` on `main`.** Forces `main` to carry registry-only workarounds (such as replacing `[patch.crates-io]`) and weakens ADR-0021's `0.0.0` / `publish = false` workspace invariant.
- **Maintain `release/*` branches.** Mutable branches can diverge from published `.crate` archives and create Git refname ambiguity against `release/*` tags.
- **Tag off-`main` release commits before publishing, then restore `main`.** Chosen: preserves `main` invariants, gives every published `.crate` an immutable tag commit in `.cargo_vcs_info.json`, and avoids branch/tag collisions.

## Consequences

- `origin` carries `main` plus immutable `refs/tags/release/*` tags for published snapshots, with no `release/*` branches.
- Pre-release snapshots remain covered by [ADR-0053](0053-multi-harness-conventions-and-prerelease-evolution.md) breaking-evolution rules until `1.0.0`.
