---
status: accepted
---

# Public facade, tree-owned text, and the managed window host

## Context

Applications were assembling windows from `oxiview-core`, `oxiview-style`, `oxiview-app`, and the concrete platform and GPU adapters. Every window repeated the same turn: divide physical pixels by the scale factor, diff `TextInputSnapshot`s, arm the caret blink, and copy frame demand onto the `Scheduler`. Text nodes also required a caller-supplied `TextSystem`, so a tree that never drew text still had to discover fonts, and each official control expected the application to install Linear Precision before mount.

[ADR-0021](0021-crate-layout-strategic-ddd.md) already reserved a public `oxiview` facade that would re-export the composition root. The facade now has to exist without becoming a second copy of every internal crate.

## Decision

1. **Scheme 3A facade.** The `oxiview` crate is the application-facing surface. The crate root exports runners (`run`, `run_hosted`, `run_multi_window`, and their fallible options), `AppWindow`, `AppContext`, `WindowHost`, `ManagedWindow`, retained views (`UiTree`, `View`, `node`, `text`, `show`, `for_each`, `keyed_for`), reactive values (`Signal`, `Memo`, `signal`, `memo`, `effect`), and geometry (`Point`, `Size`, `Rect`, `Color`, `Affine`, `CornerRadii`). Domain modules are `base`, `reactive`, `style`, `text`, `layout`, `input`, `widgets`, `desktop`, `window`, and `headless`. `view!`, `oxi_view!`, and `oxi_module!` forward `crate = $crate` into the macro crate, so generated builders call `oxiview::node` and `oxiview::style::Style`. A downstream crate can compile those macros with a dependency on `oxiview` alone. [Precompiled sources](0037-optional-precompiled-oxi.md)

   macOS platform types and GPU renderer types stay in their adapter crates. `desktop` exposes the platform port. `headless` exposes the deterministic driver and CPU scene rasterizer used by tests. `window` exposes the low-level turn (`Application`, `Scheduler`, `FrameTiming`) and Scene primitives, which are not GPU adapters.

2. **Tree-owned text and control theme.** A `UiTree` stores its `TextSystem` in an `OnceCell`. The cell is filled on first text use, so a tree that never measures or paints text does not discover fonts. `UiTree::with_text_system` and `UiTree::with_options_and_text_system` install a caller-owned system before mount. `View::text_system` overrides that system for one description and its descendants. Mounting an official control calls the same idempotent install as `controls::install_theme`: when `has_theme_fallback` is false, the tree receives the cached `CONTROL_THEME` for the controls enabled in that build. A tree that already has a fallback is left unchanged. [Linear Precision](0051-adopt-linear-precision.md)

3. **Managed window host.** `ManagedWindow<H>` in `oxiview-app` implements `oxiview_window::Application`. It owns the logical viewport (`physical_size / scale_factor`), the monotonic backend clock, retained dispatch, IME routing, caret deadlines coalesced with `WindowHost::next_deadline`, frame-demand publication, and deduplicated `TextInputSnapshot` commands. `AppWindow::try_view` mounts a declarative `View`. `AppWindow::try_hosted` mounts a `WindowHost`. `WindowHost` methods default to no-ops, so a signal-driven view adds no host. `oxiview_window::Application` remains the escape hatch for a custom presenter or a window that does not own a retained tree. [Window runtime](0054-window-runtime-and-open-node-attachments.md)

## Considered Options

- **Keep applications on internal crates.** Call sites already compiled, but every example depended on adapter crates and copied the viewport, snapshot, caret, and scheduler sequence. Rejected.
- **Re-export every workspace crate from `oxiview`.** One dependency would compile, and the facade would also expose `oxiview-platform-macos` and `oxiview-render-wgpu`. Rejected in favor of the curated root and domain modules.
- **Construct a `TextSystem` inside `UiTree::new`.** Font discovery would be uniform, and trees that never draw text would pay it during construction. Rejected in favor of the `OnceCell`.
- **Require `install_theme` before any official control.** The theme document would stay explicit, and every gallery, viewer, and test would repeat the call. A missed call would paint unthemed controls. Rejected in favor of the idempotent mount fallback. `install_theme` remains for an application that wants the fallback before the first control.
- **Remove `Application` and keep only `ManagedWindow`.** The host would own every window, and a Scene-only harness or a custom presenter would have to pretend to be a retained tree. Rejected. `Application` stays the low-level turn.

## Consequences

- An application crate depends on `oxiview` for runners, views, widgets, themes, and headless tests. Adapter crates remain available to code that implements `Application` directly.
- Official controls resolve Linear Precision colors after mount when the tree has no theme fallback. An application theme set before mount still wins, and a second control does not reparse or replace that fallback.
- `ManagedWindow` is the retained-tree application used by `run`, `run_hosted`, and `run_multi_window`. Per-window scale, text-input publication, caret blink, and scheduler demand live in that one type.
- Examples that still import internal crates keep working. New application code should go through the facade.
