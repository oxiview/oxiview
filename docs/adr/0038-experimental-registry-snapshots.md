---
status: accepted
---

# Experimental crates.io snapshots

The owner authorized a crates.io snapshot of the current experimental framework.
The existing public name `oxiview` has a 0.0.0 name reservation with an empty
default API. Independent Rust applications need registry-resolvable dependencies
to evaluate the framework.

## Decision

Prepare the public facade and all implemented `oxiview-*` components on a
release branch from the selected source revision. Use
`0.0.0-pre-alpha-<seven-character-source-hash>` throughout. Pin each internal
registry dependency exactly so one application resolves a consistent snapshot.
The publication allowlist is the framework facade and the 17 implemented
`oxiview-*` packages. The development workspace also contains examples and xtask.

The facade exposes the existing composition root, framework modules and optional
macros behind the disabled-by-default `unstable-desktop` feature. Its public
macro wrappers carry the consuming dependency's hygienic crate path through
precompilation. The composition root owns the framework reexports.
[Component API](0006-builder-api-and-function-components.md) · [Precompiled sources](0037-optional-precompiled-oxi.md)

## Verification

Compare the default facade to the published placeholder with
`cargo semver-checks`, run local workspace verification, package the entire
publication set, and compile a downstream application. Exercise Rust Builders,
`view!`, named .oxi modules and captured fragments. Publication is complete
when crates.io indexes each exact version and a consumer resolves the released
facade and its components from that registry.
