---
name: scaffold
description: Use when creating an oxiview crate, retained control, .oxi view, desktop capability, or platform and rendering adapter boundary.
---

# Scaffolding

## Create a crate

1. Confirm creation is authorized for the current milestone. Read the [architecture](../../../docs/architecture.md) and the context, role, and allow fields in [layers.toml](../../../xtask/layers.toml).
2. The crate must already be registered. If it is not, discuss bounded contexts and dependency rules before registering it. Use `oxiview-*` or the public facade name `oxiview`.
3. Run `cargo xtask new-crate <name> --context '<context>'` from the repository root, using the exact context value from the rules. An unregistered name, mismatched context, or existing directory exits with 2. The command neither edits the rules nor overwrites directories.
4. Check that only `crates/<name>/Cargo.toml` and `src/lib.rs` were generated: inherited workspace package fields (including publish) and lints, with English crate-level documentation naming the context and role. Wildcard members include the crate automatically.
5. Add only dependencies needed for the current task, following the [dependency conventions](../../../docs/conventions/dependencies.md). Define versions in root workspace.dependencies and inherit them in crates; do not prefill future dependencies or functionality.
6. Run `cargo xtask verify` and review files and Cargo.lock. If unsafe is necessary, follow the [safety boundaries](../../../docs/conventions/unsafe-panic-errors.md); do not relax lints in advance.

## Add a retained control

1. Implement a reusable control in `oxiview-widgets`. Follow the [Button implementation](../../../crates/oxiview-widgets/src/controls.rs) for a handle, a View constructor, a theme type, and a shared Action for mouse and keyboard activation.
2. Expose the role, label, value and supported Actions through the retained node. Use core focus and disabled state. Build official controls with the semantic palette, type roles, dimensions and applicable state recipes in [Linear Precision](../../../docs/conventions/ui-design.md). Put adaptive state rules in the component's [theme fragment](../../../crates/oxiview-widgets/src/controls/theme/).
3. Drive pointer, keyboard and disabled behavior through the [control tests](../../../crates/oxiview-widgets/src/controls/tests.rs). Exercise the control in its owning milestone's application and review normal and boundary states under the [snapshot conventions](../../../docs/conventions/testing-snapshots.md).

```rust
let open = Button::default();
let open_view = open.view(fonts, "Open…", typography, move || request_open());
tree.mount(toolbar, open_view)?;
open.set_enabled(&mut tree, can_open)?;
```

## Add a desktop capability

1. Define the support query, owned request payload, successful result and failure in the [desktop port](../../../crates/oxiview-platform/src/desktop.rs). Give each completion its requesting window and request ID.
2. Dispatch OS work on the main thread. The [AppKit panel adapter](../../../crates/oxiview-platform-macos/src/macos/desktop_services.rs) shows how to attach a sheet, return cancellation and retire pending work on close.
3. Implement and test the same observable behavior in the [headless adapter](../../../crates/oxiview-platform-headless/src/desktop.rs). Exercise two windows with the same request ID, an unavailable service and a late completion.
4. Exercise the service through an application and update the [backend coverage table](../../../docs/plans/m9-multiple-windows-and-desktop-services.md#backend-coverage). The [workbench](../../../examples/desktop-workbench/README.md) runs with dedicated or shared window threads.

```rust
if context.capabilities().desktop.open_folders {
    commands.push(PlatformCommand::Desktop(DesktopRequest {
        id,
        command: DesktopCommand::OpenPanel(OpenPanelKind::Folder),
    }));
}
```

## Author or update .oxi views and styles

1. Default to pure Rust Builders for state-heavy, imperative, or reusable framework controls. Reach for `.oxi` module files or compact `oxi_view!` fragments (`<= 15` lines and `<= 3` captures) only when declarative view topology clarifies application UI under the [.oxi style guide](../../../docs/conventions/oxi-style-guide.md).
2. Keep `.oxi` markup thin: move `Signal` derivations, formatting, and side effects into `.rs` helpers, bind semantic `theme_type` tokens from [Linear Precision](../../../docs/conventions/ui-design.md) ahead of structural `LayoutStyle` fields, and pass cohesive `props={...}` structs.
3. When modifying `.oxi` grammar, expansion, or editor diagnostics, keep [oxiview-syntax](../../../crates/oxiview-syntax/src/lib.rs), [oxiview-macros](../../../crates/oxiview-macros/src/lib.rs), and [oxiview-lsp](../../../crates/oxiview-lsp/src/lib.rs) synchronized on original span byte ranges, then run `cargo xtask style` and `cargo xtask test`.

## Add a platform or rendering adapter boundary

1. Define owned capability queries, commands, surface/image descriptors, and structured `Error` types in the port crate first, keeping third-party and OS types private behind anti-corruption seams in [layers.toml](../../../xtask/layers.toml).
2. Confine `unsafe` and FFI to eligible adapters under the [safety boundaries](../../../docs/conventions/unsafe-panic-errors.md) and the constructor declarations in [ADR-0048](../../../docs/adr/0048-reclaimable-native-surface-handles.md) and [ADR-0072](../../../docs/adr/0072-native-view-handle-constructor.md): opt in with `#![expect(unsafe_code, reason = "...")]`, document `# Safety` and adjacent `// SAFETY:` invariants, and catch unwinds across FFI callbacks.
3. Mirror observable behavior in the deterministic [headless platform](../../../crates/oxiview-platform-headless/src/lib.rs) or [CPU renderer](../../../crates/oxiview-render-cpu/src/lib.rs), and run `cargo xtask targets` to verify Linux and Windows cross-target Clippy gates ([ADR-0058](../../../docs/adr/0058-local-cross-target-gates-and-parallel-verification.md)).
