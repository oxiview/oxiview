# Context mapping and dependency boundaries

oxiview targets native macOS, Windows and Linux desktop platforms by default. [ADR-0081](adr/0081-opt-in-widget-gallery-webgpu.md) adds an opt-in WebGPU target for Widget Gallery. [ADR-0082](adr/0082-luminous-precision-webgpu.md) extends it to Luminous Precision. This document explains the bounded contexts, published language, and ports/adapters organization in [ADR-0021](adr/0021-crate-layout-strategic-ddd.md); it does not define framework features.

[`xtask/layers.toml`](../xtask/layers.toml) is the sole source of truth for dependency direction. Maintain each crate's context, role, and direct dependency allowlist there when adding or changing crates; neither this document nor the checker duplicates those rules. Planned crates that do not exist are skipped; unregistered workspace members are errors. M-1 S3 does not create empty framework crates.

## Contexts and ports

Reactivity, rendering, text, layout, platform, styling, the window runtime, UI core, and widgets each form a bounded context. The shared foundation provides cross-context data types; Scene is the published language between the node tree and rendering backends. Contexts such as platform and rendering express required capabilities through their own ports. Adapters implement ports; ports do not depend on concrete implementations.

The following conceptual dependency graph points from consumers to providers. Shared-foundation edges and test dependencies are omitted; the rules file defines the exact allowlists.

```mermaid
flowchart TD
    facade[Public facade] --> app[Composition root]
    facade --> widgets[Widgets]
    facade --> macros[Procedural macros]
    widgets --> core[UI core]
    app --> core
    app --> window[Window runtime]
    core --> window
    core --> ports[Reactivity / Scene / Text / Layout / Platform / Styling]
    window --> runtime_ports[Reactivity / Scene / Platform]
    app --> ports
    app --> render[Rendering adapters]
    app --> platform[Platform adapters]
    render --> scene[Scene port]
    platform --> platform_port[Platform port]
    ports --> base[Shared foundation]
    runtime_ports --> base
```

Adapters use their own ports and permitted lower layers. The composition root selects implementations and wires ports together. Each crate's `role` in [`xtask/layers.toml`](../xtask/layers.toml) (`foundation`, `port`, `context`, `adapter`, `composition-root`, `facade`, `tooling`) forms a strict concentric acyclic dependency hierarchy: `foundation` (`oxiview-base`) has zero workspace dependencies; `port`s depend only on `foundation` (plus the single published-language edge `oxiview-style -> oxiview-scene`); `context`s (`oxiview-reactive`, `oxiview-window`, `oxiview-core`, `oxiview-widgets`, `oxiview-widgets-extra`) orchestrate state and window turns above `foundation` and `port`s with zero `adapter` or `composition-root` edges; `adapter`s depend only on `foundation` and their own `port`; `composition-root` (`oxiview-app`) is the sole runtime crate touching both `context`/`port`s and concrete `adapter`s; `facade` (`oxiview`) stays a zero-logic re-export and `$crate` macro boundary free of `struct`/`enum`/`trait`/`impl`/`fn` definitions and direct `adapter` dependencies; and `tooling` sidecars (`oxiview-syntax`, `oxiview-macros`, `oxiview-lsp`, `oxiview-testing`) stay isolated from runtime `adapter`s and `composition-root`. Pure domain crates (`pure-domain = true`: `oxiview-base`, `oxiview-reactive`, `oxiview-scene`, `oxiview-layout`, `oxiview-style`, `oxiview-core`, `oxiview-widgets`, `oxiview-widgets-extra`) form a deterministic Functional Core whose production code never accesses ambient OS clocks, filesystems, networks, processes, environment variables, or OS thread spawning; monotonic `Duration`s, preferences, fonts, and host events enter explicitly from the Imperative Shell (`oxiview-platform*`, `oxiview-window`, `oxiview-app`, and system font discovery in `oxiview-text`). UI core depends on the retained-tree ports and on the window runtime. The window runtime owns the window turn: `Scheduler`, `FrameTiming`, `Application`, `Presenter`, `WindowRunOptions`, and `WindowTask`. Its direct providers are reactivity, Scene, platform, and the shared foundation. Widgets compose retained Views above core and remain free of any window-runner dependency. Painted trees publish frame demand through `WindowFrameContext` and `WindowFrameSlot`. The public `oxiview` facade crate is realized. Its root exports runners, retained views, reactive signals, and geometry. Domain modules are `base`, `reactive`, `style`, `text`, `layout`, `input`, `widgets`, `desktop`, `window`, and `headless`. `view!`, `oxi_view!`, and `oxi_module!` forward `$crate`, so an application can depend on `oxiview` alone. Native platform adapters and GPU renderers stay behind the composition root. `ManagedWindow` and `WindowHost` own logical viewport scaling, text-input publication, caret deadlines, and scheduler demand for a retained tree. `oxiview_window::Application` remains the low-level window turn. Examples may still call internal crates directly. [Clean Architecture invariants](adr/0060-clean-architecture-invariants-and-pure-domain-gates.md) · [Public facade and managed window host](adr/0055-public-facade-and-managed-window-host.md) · [Window runtime and node storage](adr/0054-window-runtime-and-open-node-attachments.md)

The distribution tools have a separate composition root. Only `oxiview-setup` may consume the public facade from that context. The setup UI and maintenance executable share the Windows installer adapter. The adapter and the CLI depend on the portable installer core. The facade never depends on any distribution crate. See [ADR-0078](adr/0078-native-windows-installer.md).

## Implemented UI and presentation path

`oxiview-core` owns each window's retained UI tree. Internally that tree keeps node identity and the hot `Node` record in an arena, with visual, spatial, interaction, and command state in separate subdomains. Self-drawn overlays remain attached to their logical parent and reactive scope in the arena while projecting layout, Scene painting, hit testing, and scroll boundaries onto a window-level plane with same-pass collision placement and a modal focus and shortcut stack. Optional `oxiview-macros`
syntax expands to the same Rust Builders as handwritten views. Signals and
node-owned scopes in `oxiview-reactive` drive bound properties and structural
updates. The Taffy adapter reads typed layout inputs from the tree.
[M2 layout](plans/m2-node-tree-and-layout.md) · [M3 views](plans/m3-reactivity-and-components.md) · [Window overlays](adr/0056-window-overlay-plane-and-modal-focus-stack.md)

M3+1 adds precompiled view fragments and named view, style and Rust declarations
in optional `.oxi` files. The procedural macro crate uses `oxiview-syntax` for
file and inline views. The standalone `oxiview-lsp` uses the same grammar and
keeps editor indexes outside the application runtime. [M3+1 sources](plans/m3-plus-1-oxi.md)

The [view abstract syntax tree (AST)](../crates/oxiview-syntax/src/view/ast.rs)
represents element tags, attributes, children and embedded Rust expressions.
The parser builds it for both inline and external views. The compiler lowers
it to Builders, while the [source binding pass](../crates/oxiview-syntax/src/bindings.rs)
retains the original token ranges for navigation. For example, the `style`
attribute selects the inherent method on the value returned by the current
node factory. Component declarations and ordinary Rust items use syn's Rust
syntax nodes during module compilation.

For text, core uses `oxiview-text` to shape paragraphs and measure their
first-line baseline. Small hinted glyphs and bitmap strikes carry owned
image data. Scalable glyphs carry their font, variation coordinates and
local baseline position through the Scene. Native and offscreen GPU
rendering share a Vello adapter and device-owned glyph atlas.
[M4 text and rendering](plans/m4-text-and-snake.md) · [Renderer selection](adr/0038-vello-gpu-and-glyph-atlas.md)

Each window tree owns its focus, state variants, typed node semantics, Action registrations and layered Keymaps. Typed roles, check and selection states, busy and validation flags, and numeric ranges form the published semantic contract reserved in core for future platform accessibility adapters. Platform adapters supply physical and logical key identities and an initial preference snapshot followed by ordered changes. The styling port validates typed theme files. Core resolves them against the window's preferences, active states and local declarations. A development file watcher in the composition root publishes a valid revision to the window thread. Snake persists the player's settings separately from framework state. [M5 contracts](plans/m5-focus-keyboard-and-themes.md) · [Accessibility deferral](adr/0014-accessibility-deferred.md) · [Runnable demo](../examples/snake-m5-oxi/README.md)

The styling port owns the Linear Precision palette, type roles and metrics. An official widget supplies its own default theme rules. Official controls bind node-scoped `Signal`s through deferred `UiCommands` and `UiCommandSender` mutations while retaining imperative `&mut UiTree` methods. Each window tree lazily owns one `TextSystem`, created on first text use, so a tree without text does not discover fonts. `UiTree::with_text_system` installs a deterministic system before mount, and `View::text_system` overrides that system for a subtree. Mounting an official control installs the Linear Precision control theme as an idempotent fallback when the tree does not already have one. The retained tree applies the application's overrides and resolves appearance per window. A custom-painted collection reads the same palette when it refreshes a visible item. Font shaping uses the same advances for painting, caret positioning and IME. [House style](conventions/ui-design.md) · [Typed semantics, reactive controls, and scroll areas](adr/0057-typed-semantics-reactive-controls-and-scroll-area.md) · [Widget Gallery](../examples/widget-gallery/README.md)

The text port owns the Unicode editing model, range validation, preedit, history and paragraph geometry. Core mounts the model on a focusable node and uses the same layout for drawing, pointer selection and candidate rectangles. Committed revisions synchronize semantic text values and commit handlers, while external signal updates arriving during active inline preedit stage on the retained editor node until composition finishes. The window endpoint exchanges session-tagged input and owned snapshots with AppKit, Win32 or the headless driver. The Markdown example owns file revisions, search, preview compilation and the conversion from document graphics to Scene primitives. [M6 design](plans/m6-text-editing-and-markdown.md) · [Committed text and preedit](adr/0042-publish-committed-editor-text.md)

Platform adapters supply scroll phases and logical distances. Core owns clipped viewports, gesture routing, offsets shared by rendering and hit testing, opt-in automatic child-extent measurement, lazy scroll signals, and synchronous viewport listeners with single-pass post-layout settlement. Layout indexes fixed and measured extents. The widget crate provides self-managed scroll areas, bound scrollbars, and virtualized collections that mount visible rows and cells, hold keyed selection, and supply the controls used in Oxiview Logs. The example owns log parsing, file generations, filtering, ordering and Follow. File watchers in the composition root deliver owned notifications to the log reader and theme loader. [Virtual collections](../crates/oxiview-widgets/src/collection.rs) · [Log viewer](../examples/log-viewer-oxi/README.md)

On Windows x64, the Win32 adapter owns the HWND and an event queue per window. The window thread renders into a FIFO swapchain or hands a CPU bitmap to the owner thread. Native surface creation and recreation are dispatched to the owner. The window endpoint computes the next display opportunity even in a modal move or resize loop. [Win32 ownership](adr/0077-win32-presentation-ownership.md) · [Windows delivery plan](plans/m14-windows-desktop.md)

On macOS, the window thread owns input dispatch, painting and submission.
The default presenter acquires a surface texture on a worker and wakes the
window thread when it is available. For synchronized presentation,
`NativeSurfaceHandle` carries the frame source to the rendering adapter,
which claims the display-link drawable and presents it from the final
render command. Both paths keep AppKit on the main thread. Live resize
configures, paints and acknowledges synchronously.
[Surface readiness](adr/0036-fifo-drawable-readiness.md) · [Display-link drawables](adr/0047-present-display-link-drawables.md) · [Frame leases](adr/0052-encapsulate-native-frame-leases.md)

The styling port owns scalar motion, gesture velocity and timeline scheduling. A window's UI core samples transitions at its predicted presentation time. Layout and paint properties use the existing invalidation paths. Transform and opacity samples update retained Scene groups shared by CPU and GPU presentation. Hit testing uses the inverse of the displayed transform. [Motion and retained composition](adr/0050-sample-motion-in-the-retained-tree.md) · [M8 delivery plan](plans/m8-interruptible-animation.md)

The composition root can host several windows in one event loop. A declarative view or a `WindowHost` runs as a `ManagedWindow` on its window thread. A window factory runs on its assigned thread. Dedicated windows block on their own endpoint. A shared thread polls one turn per ready window and sleeps until a notification or deadline. Each window owns its scheduler, reactive scope, executor and presenter. A factory opening a peer on that same shared thread can capture `Rc` state. Dynamic opens send creation work to the main thread and can return a receipt for initialization, failure or cancellation. [Multi-window runner](../crates/oxiview-app/src/multi_window.rs) · [M9 delivery plan](plans/m9-multiple-windows-and-desktop-services.md)

The platform port carries owned desktop commands and events. AppKit attaches a sheet to the requesting window and installs the key window's menu. Headless exposes the same routing to its driver. AppKit keeps the material behind the Metal canvas so transparent Scene regions reveal it. A reclaimable surface handle keeps the native layer and its delegate alive while a renderer is using them, and carries an optional synchronized frame source to that renderer. [Desktop port](../crates/oxiview-platform/src/desktop.rs) · [Surface ownership](adr/0048-reclaimable-native-surface-handles.md) · [Frame leases](adr/0052-encapsulate-native-frame-leases.md)

## Anti-corruption layers

Convert third-party implementation types through the owning context's anti-corruption layer so implementation choices do not propagate into other contexts' public APIs. The rules file's external tables restrict direct consumers of third-party libraries, supporting exact package names and trailing `*` prefix matching. New restrictions do not require checker changes. Because package dependency graphs alone cannot prove type-level boundaries, `xtask style` complements `xtask deps` by inspecting reachable `pub` items (`pub use`, `pub type`, `pub` struct and enum fields, and `pub fn` / public trait signatures) across `crates/*/src/**` for leaked third-party implementation paths ([ADR-0060](adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)). Semantic domain modeling and verifying that styling uses `oxiview-scene` only for color and geometry types remain under code review.

[ADR-0013](adr/0013-external-content-compositing.md) explicitly requires a shared GPU device and allows wgpu in the application-facing API. This is a specific exception to ADR-0021's general anti-corruption principle. This step only registers the composition root's dependency permissions as requested; it adds no API and grants no additional permissions to other contexts.

## Check semantics and verification

`cargo xtask deps` implements the common Check interface and is included in `cargo xtask verify`. The checker reads workspace members and direct dependency declarations from `cargo metadata --format-version 1 --no-deps`, independently of default-feature resolution. It checks normal, build, dev, optional, and target-specific dependencies, matching renamed dependencies by their real package names. Transitive third-party dependencies are not subject to direct-consumer restrictions, which would otherwise mistake upstream internals for project cross-context usage.

Ordinary dependency allowlists apply to all three dependency kinds. Test tools marked dev-only are a general exception only in dev-dependencies; this does not allow other direction violations to bypass checks through dev-dependencies. Engineering tools may be exempt from outgoing-edge checks, but other crates may not depend on them. Each violation reports the consumer, dependency package, dependency kind, target condition, and violated rule.

The same check first runs `cargo deny fetch db` to refresh the advisory database, then `cargo deny --offline check` to check licenses, advisories, duplicate versions, and sources against the freshly fetched database. An explicit fetch failure is an environment error (exit code 2), with guidance to check networking, proxies, and cache permissions. A stale database is never presented as a pass. Rule violations or dependency review failures exit with 1; success exits with 0. Retry after connectivity is restored.

License, advisory, and source policies live in the root [`deny.toml`](../deny.toml). Permissive licenses use an allowlist; unlisted licenses, including copyleft, are rejected. Multi-licensed dependencies may select an allowed branch. Duplicate versions produce warnings only; crates.io is the only permitted remote source.

Reports go to `target/xtask/report.json`; full logs go to `target/xtask/deps.log`. `--json` keeps stdout machine-readable. Tests create isolated workspaces under `target/xtask/deps-fixture-*` and clean them up afterward; they add no members to the main workspace and require no network access.


## Browser ownership

The [Widget Gallery](plans/wasm-webgpu.md) and [Luminous Precision](adr/0082-luminous-precision-webgpu.md) builds each bind one canvas per
browser session. The platform adapter translates browser events into owned
platform events. The composition root polls a local window task and hands its
Scene to the rendering adapter. DOM objects and GPU handles stay on their
owning event loop. The static loader uses relative assets. No native runner,
blocking event wait or desktop device singleton participates in this path.
