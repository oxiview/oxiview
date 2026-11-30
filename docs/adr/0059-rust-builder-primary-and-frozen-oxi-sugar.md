---
status: accepted
---

# Rust Builders are the primary API and `.oxi` sugar has a frozen grammar

## Context

Ordinary Rust Builder chains and function components have been the core API
since ADR-0006, which made inline `view!` optional. ADR-0037 added precompiled
`.oxi` modules and fragments through `oxiview-syntax`, `oxiview-macros`, and
`oxiview-lsp`. It treated Rust and `.oxi` as equally supported ways to organize
source. The markup lowers to the same Builder calls as handwritten Rust.
[ADR-0006](0006-builder-api-and-function-components.md) · [ADR-0037](0037-optional-precompiled-oxi.md)

Pure Rust Builders proved more expressive and easier to compose as the
framework added M8 interruptible motion, M9 multi-window desktop services,
Linear Precision controls in `oxiview-widgets`, the public `oxiview` facade and
`WindowHost`, window-level `Overlay` projection, and dual-mode controls that
support `Signal` bindings and imperative updates alongside `ScrollArea` and
typed `NodeSemantics`. Builders work directly with `rust-analyzer` and Rust's
ownership rules, closures, and generics. Evolving `.oxi` as a co-equal language
would add grammar, macro, and language-server work for each new capability.
[M8](../plans/m8-interruptible-animation.md) · [M9](../plans/m9-multiple-windows-and-desktop-services.md) · [Linear Precision](0051-adopt-linear-precision.md) · [ADR-0055](0055-public-facade-and-managed-window-host.md) · [ADR-0056](0056-window-overlay-plane-and-modal-focus-stack.md) · [ADR-0057](0057-typed-semantics-reactive-controls-and-scroll-area.md)

`oxiview-syntax` serves both compile-time procedural macros and live analysis in
`oxiview-lsp`. The language server consumes incomplete UTF-8 source as a user
types and relies on valid byte offsets even during parser recovery. That input
needs the same attention to range invariants and fuzzing as the M6 editing
core. [Fuzz targets](../../fuzz/README.md)

## Decision

1. **Use pure Rust Builders as the sole primary and canonical API surface.**
   Design framework primitives, official widgets in `oxiview-widgets`, and
   public `oxiview` facade APIs around Rust Builders and function components.
   Use them first in architecture designs, milestone acceptance criteria, and
   primary documentation. Every new capability must work through this surface
   without requiring or introducing bespoke `.oxi` syntax.
2. **Freeze `.oxi` and `view!` as optional compile-time sugar.** Retain `view!`,
   `oxi_view!`, `oxi_module!`, `oxiview-syntax`, and `oxiview-lsp` for
   markup-oriented leaf layouts. Keep the existing lowering rules for tags,
   `props`, and `style`. Control flow and type checking stay in Rust. The frozen
   grammar excludes new control-flow syntax, template directives, custom type
   checking, and runtime semantics. Existing lowering emits Builder method
   calls and Rust struct literals directly, so new `View` methods and `Style`
   fields are available through the existing syntax. [ADR-0037](0037-optional-precompiled-oxi.md)
3. **Verify source byte ranges and offsets in `oxiview-syntax`.** In Rust, `.oxi`
   module, and `.oxi` fragment modes, every range from `oxiview_syntax::analyze`
   must have its start at or before its end. Every endpoint and standalone
   offset must be within the input and land on a UTF-8 character boundary,
   including during error recovery. Module unit tests, property tests, and
   regression tests against checked-in corpus seeds enforce the contract in
   `cargo xtask verify`. The `oxi_syntax` libFuzzer target exercises it with
   coverage-guided input. [Fuzz targets](../../fuzz/README.md)

## Considered Options

- **Expand `.oxi` into a full UI language.** Control flow, reactive directives,
  and widget-specific syntax would duplicate Rust's expression language, split
  IDE support between `rust-analyzer` and `oxiview-lsp`, and compound maintenance
  costs across M10–M16.
- **Remove `.oxi`, `oxiview-syntax`, and `oxiview-lsp`.** The `snake-oxi`,
  `snake-m5-oxi`, `markdown-editor-oxi`, and `log-viewer-oxi` examples and inline
  `view!` already lower to zero-cost Rust Builders using a self-contained parser
  of roughly 1,500 lines. Freezing the grammar preserves those authoring options
  without the cost of extending the language.
- **Keep `.oxi` co-equal without explicit scope limits or fuzz gates.** This
  leaves feature expectations ambiguous and exposes `oxiview-lsp` to byte-slicing
  bugs on malformed mid-edit source.

## Consequences

- Framework authors design and review APIs as Rust types and Builders with
  behavior encapsulated behind their interfaces. New `View` methods, `Style`
  fields, and function components require no `.oxi` grammar changes.
- Existing `.oxi` applications and the Neovim integration continue to work with
  the current syntax. Deterministic unit tests and corpus regressions,
  `proptest`, and the `oxi_syntax` fuzz target cover the shared parser.
  [Neovim integration](../../editors/oxi.nvim/README.md) · [Fuzz targets](../../fuzz/README.md)
