---
name: review-checklist
description: Use when reviewing oxiview changes or checking style judgment rules, .oxi markup, dependencies, safety boundaries, public APIs, tests, and observability before a commit. In this repository it replaces generic review checklists and supplies the Standards axis when the global code-review skill runs.
---

# Code review

1. Identify the change scope and its authorized milestone step ([issue tracker](../../../docs/agents/issue-tracker.md)); implement or accept only that step.
2. Run `cargo xtask verify` so mechanical checks (`fmt`, `style`, `lint`, `targets`, `test`, `deps`, `docs`) are enforced by tool. Skip anything it enforces. When several agents share the checkout, follow the [multi-agent protocol](../../../docs/conventions/ai-governance.md#multi-agent-protocol).
3. Read Section 1 of the [Rust style guide](../../../docs/conventions/style-guide.md) and, when `.oxi` files, `view!` / `oxi_view!` / `oxi_module!`, `oxiview-syntax`, or `oxiview-lsp` are in scope, Section 1 of the [.oxi style guide](../../../docs/conventions/oxi-style-guide.md). Apply every judgment rule below to the diff; the guides are the source of truth and this list only names where to look.

## Judgment rules

- `RO-RS-1` deep modules and port-only inversion: one axis of change per module, traits only at cross-context port seams, no intra-crate `dyn Trait` interactors; check role rings and `pure-domain` isolation against [layers.toml](../../../xtask/layers.toml) and [ADR-0060](../../../docs/adr/0060-clean-architecture-invariants-and-pure-domain-gates.md), and reachable `pub` items for leaked third-party vocabulary ([dependency conventions](../../../docs/conventions/dependencies.md)).
- `RO-RS-2` single level of abstraction, CQS, and closed state sums: `&self` queries and `*State` / `*Snapshot` readers without hidden mutation; `Input -> Action / Signal -> Deferred UiCommands -> Flush -> Scene`; closed `enum`s instead of correlated booleans.
- `RO-RS-3` Rustdoc contracts: logical points vs. physical pixels, coordinate space, color space, monotonic vs. wall-clock time, thread affinity, and `# Errors`.
- `RO-RS-4` comments and file order: `//!` headers, *why* / invariant comments, top-to-bottom item order, canonical [GLOSSARY.md](../../../GLOSSARY.md) terms.
- `RO-RS-5` type roles and verbs: `*Style`, `*Patch`, `*Options` (never `*Config`), `*Spec`, `*Guard`, `*Lease`, `*Handle`, crate `Error`; `get_`-free readers; clean pre-release replacement under [API stability](../../../docs/conventions/api-stability.md).
- `RO-RS-6` hot paths: scratch buffers reuse capacity, `<domain>.<operation>` spans with scalar fields only and no spans in inner loops, `.clamp(lo, hi)` only after `.is_finite()` ingress filtering or proven `lo <= hi`.
- `RO-RS-7` hermetic behavioral tests: `<subject>_<scenario>_<expected_outcome>` names, boundary and failure branches, virtual `Duration`s, `HeadlessPlatform` and `Driver`, no raw `thread::sleep`.
- `RO-OXI-1` Builder vs. `view!` vs. `.oxi` module vs. fragment selection (`oxi_view!` `<= 15` lines and `<= 3` captures).
- `RO-OXI-2` thin markup: `Signal` derivations, formatting, and side effects live in `.rs` helpers.
- `RO-OXI-3` Linear Precision styling split: semantic `theme_type` tokens before structural `LayoutStyle` fields, sparse patches.
- `RO-OXI-4` cohesive `props={...}` structs and *why*-only `//` comments.

## Boundary gates

- **Unsafe and FFI**: adapter-only scope, explicit inner `unsafe {}` blocks, adjacent English `// SAFETY:` proofs, `# Safety` caller obligations, unwind-free FFI callbacks ([safety conventions](../../../docs/conventions/unsafe-panic-errors.md)).
- **Panic-free production paths**: no runtime panics in library and frame-loop paths beyond the lint-enforced `unwrap` / `expect` / `panic!` ban, including indexing, `assert!`, `todo!`, and division by zero; narrow `#[expect(..., reason = "...")]` on permitted exceptions.
- **Linear Precision UI**: official controls, extension components, and first-party chrome meet the [acceptance criteria](../../../docs/conventions/ui-design.md#acceptance) in Light and Dark, keyboard focus, disabled, busy, IME preedit, and Reduce Motion states.
- **Snapshots and benchmarks**: applicable snapshots ([snapshot conventions](../../../docs/conventions/testing-snapshots.md)) and benchmark runs for hot-path changes ([performance conventions](../../../docs/conventions/testing-performance.md)); human confirmation before `--accept` or `--record`.
- **Documentation and website**. Apply the [synchronization checklist](../../../docs/conventions/documentation.md). Review the affected public claims, both locale outputs, source excerpts, captures and launch destinations. Require fresh evidence or a specific no-impact explanation.
- **ADRs**: decisions that are hard to reverse, surprising without context, and carry real trade-offs include an ADR and index update ([Git conventions](../../../docs/conventions/git-workflow.md)).

## Report

List findings by severity, each with `file:line`, the rule identifier or gate, evidence, impact, and suggested fix. Distinguish confirmed defects from open questions. If there are no findings, say so explicitly and report the verification commands run and remaining coverage gaps.
