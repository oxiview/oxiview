# Coding standards

Global review skills read this file to locate oxiview's standards.

## Standards sources

- **Review procedure**: the repository [review-checklist](../../.agents/skills/review-checklist/SKILL.md) skill. When the global `code-review` skill runs its Standards axis, pass this checklist and the documents it cites to the Standards sub-agent instead of a generic smell list.
- **Rust**: [style guide](../conventions/style-guide.md); its `[Review-Only]` rules carry stable `RO-*` identifiers.
- **`.oxi` and `view!` markup**: [.oxi style guide](../conventions/oxi-style-guide.md).
- **Boundaries**: [unsafe, panic, and errors](../conventions/unsafe-panic-errors.md), [dependencies](../conventions/dependencies.md), [API stability](../conventions/api-stability.md), and [xtask/layers.toml](../../xtask/layers.toml).
- **UI**: [Linear Precision](../conventions/ui-design.md) for official controls and first-party chrome.
- **Tests**: [pixel snapshots](../conventions/testing-snapshots.md) and [benchmarks](../conventions/testing-performance.md).

## Mechanical rules

`cargo xtask verify` enforces formatting, structural limits, naming, Clippy, cross-target Clippy, dependency direction, and documentation links. Reviews skip anything it enforces and focus on `[Review-Only]` judgment rules.

## Spec sources

The spec for a change is the authorized step in its milestone plan under [docs/plans/](../plans/), or a `.scratch/<feature-slug>/spec.md` named by the user ([issue tracker](issue-tracker.md)).
