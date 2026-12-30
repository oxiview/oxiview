# Architecture decision records

Language: **English**

| # | Decision | Dimension |
|---|------|------|
| [0001](0001-goals-and-non-goals.md) | Goals and non-goals: broad coverage, milestone progression, house style, hard performance targets (M1 latency gate partially superseded by 0026) | 1 Goals and non-goals |
| [0002](0002-own-platform-backends.md) | Platform layer: owned backends, Wayland first, capability traits | 2 Platform abstraction |
| [0003](0003-window-threading-model.md) | Threading: main thread pumps events, one window thread per window by default | 2 Platform abstraction |
| [0004](0004-frame-scheduling.md) | Frame scheduling: on-demand by default, reserved continuous rendering, display vsync (M1 FIFO admission rule superseded by [0036](0036-fifo-drawable-readiness.md)) | 3 Frame scheduling |
| [0005](0005-fine-grained-reactivity.md) | Reactivity: thread-local fine-grained signals, structural reconciliation, local executor | 4 State and reactivity |
| [0006](0006-builder-api-and-function-components.md) | Component API: Builder core, function components, props | 5 Components and API |
| [0007](0007-single-arena-node-tree.md) | Retained tree: one arena node tree, three dirty-flag levels | 6 Retained tree / invalidation |
| [0008](0008-typed-style-with-css-vocabulary.md) | Styling: typed properties, CSS vocabulary, restricted theme rules | 7 Styling and themes |
| [0009](0009-layout-protocol-taffy-default.md) | Layout: owned layout protocol, Taffy default | 8 Layout |
| [0010](0010-pure-rust-text-stack.md) | Text: pure Rust stack, hybrid rasterization, owned editing core | 9 Text stack |
| [0011](0011-ime-and-action-keymap.md) | Input: inline IME preedit, Actions, layered Keymaps | 10 IME and input |
| [0012](0012-scene-abstraction-wgpu-vello.md) | Rendering: owned Scene, wgpu + Vello, SDF fast path, linear color | 11 Rendering |
| [0013](0013-external-content-compositing.md) | Compositing: texture layers and embedded native child views | 12 Compositing and external content |
| [0014](0014-accessibility-deferred.md) | Accessibility: deferred implementation, reserved node semantics | 13 Accessibility |
| [0015](0015-interruptible-animation.md) | Animation: interruptible springs/easing, compositing fast path | 14 Animation |
| [0016](0016-devtools-in-framework.md) | Developer tools: hot reload, Inspector, performance, snapshots, replay | 15 Developer experience |
| [0017](0017-native-system-integration.md) | Native integration: title bars/materials, preferences, lifecycle, distribution | 16 Native integration |
| [0018](0018-macos-first-headless-backend-hedge.md) | Platform order: macOS first, headless safeguard, Windows/Linux later (distribution order partially superseded by [0069](0069-distribution-after-native-ports.md)) | 2 Platform abstraction |
| [0019](0019-local-only-verification.md) | Verification: local only, cargo xtask entry point, no CI | Engineering |
| [0020](0020-cargo-workspace-xtask-stable.md) | Build: Cargo workspace + xtask, pinned stable, edition 2024 | Engineering |
| [0021](0021-crate-layout-strategic-ddd.md) | Directories and crates: flat layout, oxiview- prefix, strategic DDD, ports/adapters | Engineering |
| [0022](0022-foundation-libraries.md) | Foundation library choices | Engineering |
| [0023](0023-agent-conventions-dual-harness.md) | Agent conventions: one canonical source for Claude Code and Codex (superseded by [0053](0053-multi-harness-conventions-and-prerelease-evolution.md)) | Engineering |
| [0024](0024-project-name-oxiview.md) | Project name: oxiview | Engineering |
| [0025](0025-owned-native-surface-handle.md) | Owned native surface handle and one unsafe constructor declaration in oxiview-base (superseded by [0048](0048-reclaimable-native-surface-handles.md)) | 2 Platform abstraction |
| [0026](0026-m1-native-latency-gates.md) | M1 native latency gates: one-interval submission and actual presentation within a human-recorded baseline margin | Performance |
| [0027](0027-z-index-stacking-contexts.md) | Z-index: CSS stacking contexts for supported typed properties | 7 Styling and themes / 11 Rendering |
| [0028](0028-pointer-capture-ownership-and-lifecycle.md) | Pointer capture: explicit ownership, lifecycle, and hover | 10 IME and input |
| [0029](0029-deferred-event-handler-mutations.md) | Event handlers: deferred mutations and command validation | 6 Retained tree / invalidation / 10 IME and input |
| [0030](0030-stationary-pointer-hover-updates.md) | Stationary pointer hover: explicit style opt-in | 7 Styling and themes / 10 IME and input |
| [0031](0031-hover-transition-notification-batches.md) | Hover transitions: ordered notifications with deferred mutation | 6 Retained tree / invalidation / 10 IME and input |
| [0032](0032-owned-generational-ui-node-identity.md) | UI nodes: identity, lifecycle, and structural edits | 6 Retained tree / invalidation |
| [0033](0033-hover-lifecycle-cleanup.md) | Hover lifecycle: cleanup before removal and suppression | 6 Retained tree / invalidation / 10 IME and input |
| [0034](0034-pointer-input-processing-order.md) | Pointer input: stable dispatch and ordered command application | 6 Retained tree / invalidation / 10 IME and input |
| [0035](0035-node-owned-reactive-scopes.md) | Reactive ownership: node scopes follow retained subtree moves | 4 State and reactivity / 6 Retained tree / invalidation |
| [0036](0036-fifo-drawable-readiness.md) | Pace native frames by drawable availability | 3 Frame scheduling / 11 Rendering |
| [0037](0037-optional-precompiled-oxi.md) | Optional precompiled .oxi sources share the Rust Builder contract (scoped as frozen optional sugar by [0059](0059-rust-builder-primary-and-frozen-oxi-sugar.md)) | 5 Components and API |
| [0038](0038-vello-gpu-and-glyph-atlas.md) | Use Vello GPU and a device-owned glyph atlas | 9 Text stack / 11 Rendering |
| [0039](0039-keymap-prefix-conflicts.md) | Reject ambiguous shortcut prefixes within a focus context | 10 IME and input |
| [0040](0040-local-style-over-theme-states.md) | Give explicit local properties precedence over theme state rules | 7 Styling and themes |
| [0041](0041-focus-recovery-in-tab-order.md) | Recover focus at the next eligible Tab stop | 6 Retained tree / 10 IME and input |
| [0042](0042-publish-committed-editor-text.md) | Publish committed editor text separately from inline preedit | 9 Text stack / 10 IME and input |
| [0043](0043-native-text-input-session-snapshots.md) | Answer native text-input queries from a session snapshot | 2 Platform abstraction / 10 IME and input |
| [0044](0044-keyed-virtual-table-selection.md) | Keep virtual table selections by row and column key | 5 Components and API / 10 IME and input |
| [0045](0045-nested-scroll-distance.md) | Pass unused scroll distance to enclosing viewports | 8 Layout / 10 IME and input |
| [0046](0046-native-scroll-cadence-and-hitches.md) | Measure native scrolling by visible updates and hitch time | 1 Goals and non-goals / 11 Rendering |
| [0047](0047-present-display-link-drawables.md) | Present the display link's drawable from its final render command | 3 Frame scheduling / 11 Rendering |
| [0048](0048-reclaimable-native-surface-handles.md) | Reclaim native surface resources after the last owner releases them | 2 Platform abstraction / 11 Rendering |
| [0049](0049-route-desktop-services-through-the-window-endpoint.md) | Route desktop service requests and completions through their window endpoint | 2 Platform abstraction / 16 Native integration |
| [0050](0050-sample-motion-in-the-retained-tree.md) | Sample motion in the retained tree and share presentation geometry with input | 3 Frame scheduling / 11 Rendering / 14 Animation |
| [0051](0051-adopt-linear-precision.md) | Adopt Linear Precision for official native UI | 5 Components and API / 7 Styling and themes |
| [0052](0052-encapsulate-native-frame-leases.md) | Encapsulate synchronized native frame leases on the surface handle | 2 Platform abstraction / 3 Frame scheduling / 11 Rendering |
| [0053](0053-multi-harness-conventions-and-prerelease-evolution.md) | Agent conventions: Codex, Claude Code, and Gemini parity and pre-release breaking evolution | Engineering |
| [0054](0054-window-runtime-and-open-node-attachments.md) | Window runtime, open node attachments, and five retained-tree pipeline subdomains | 3 Frame scheduling / 6 Retained tree / invalidation |
| [0055](0055-public-facade-and-managed-window-host.md) | Public facade, tree-owned text, and the managed window host | 5 Components and API / 3 Frame scheduling |
| [0056](0056-window-overlay-plane-and-modal-focus-stack.md) | Project retained overlays onto a window-level plane with a modal focus stack | 6 Retained tree / invalidation / 8 Layout / 10 IME and input |
| [0057](0057-typed-semantics-reactive-controls-and-scroll-area.md) | Typed node semantics, reactive control bindings, and self-managed scroll areas | 4 State and reactivity / 5 Components and API / 8 Layout / 13 Accessibility |
| [0058](0058-local-cross-target-gates-and-parallel-verification.md) | Verification: local Windows/Linux static Clippy gates and parallel test scheduling | Engineering |
| [0059](0059-rust-builder-primary-and-frozen-oxi-sugar.md) | Component API and tooling: pure Rust Builder primary surface, frozen .oxi sugar, and syntax fuzzing | 5 Components and API / 15 Developer experience |
| [0060](0060-clean-architecture-invariants-and-pure-domain-gates.md) | Architecture: concentric role rings, anti-corruption public signatures, and pure domain isolation | Engineering / 2 Platform abstraction / 5 Components and API |
| [0061](0061-linear-precision-visual-and-typography-refinements.md) | Refine Linear Precision state colors, typography and node shadows | 7 Styling and themes / 9 Text stack / 11 Rendering |
| [0062](0062-vector-path-strokes-and-rich-box-styling.md) | Stroke open vector paths and resolve box borders per edge | 7 Styling and themes / 8 Layout / 11 Rendering |
| [0063](0063-radial-sweep-gradients-and-blend-modes.md) | Paint radial and sweep gradients and blend retained subtrees | 7 Styling and themes / 11 Rendering |
| [0064](0064-layer-and-backdrop-gaussian-blur.md) | Filter retained subtrees and local backdrops in premultiplied linear light | 7 Styling and themes / 11 Rendering / 13 Accessibility |
| [0065](0065-orthogonal-state-selectors-and-ancestor-propagation.md) | Match orthogonal state selectors and propagate ancestor interaction | 6 Retained tree / invalidation / 7 Styling and themes / 10 IME and input |
| [0066](0066-shared-layout-ids-and-flip-motion.md) | Animate layout changes and shared layout IDs with FLIP | 6 Retained tree / invalidation / 8 Layout / 12 Animation |
| [0067](0067-floating-overlay-controls-and-focus-restoration.md) | Share floating menu behavior and restore focus to the invoker | 5 Components and API / 8 Layout / 10 IME and input / 13 Accessibility |
| [0068](0068-extension-widgets-and-interactive-2d-canvas.md) | Extension widgets and the hybrid interactive 2D canvas | 5 Components and API / 7 Styling and themes / 8 Layout / 11 Rendering |
| [0069](0069-distribution-after-native-ports.md) | Distribute macOS, Windows and Linux together after the native ports | 2 Platform abstraction / 16 Native integration |
| [0070](0070-public-wgpu-through-the-gpu-feature.md) | Expose wgpu publicly only through the opt-in `gpu` facade feature | 11 Rendering / 12 Compositing and external content / Engineering |
| [0071](0071-repaint-boundaries-and-underlay-surfaces.md) | Composite through repaint boundaries and one underlay surface per window | 3 Frame scheduling / 6 Retained tree / invalidation / 11 Rendering / 12 Compositing and external content |
| [0072](0072-native-view-handle-constructor.md) | Native view handle constructor in oxiview-base for native child views (amends 0048) | 2 Platform abstraction / 12 Compositing and external content |
| [0073](0073-tagged-registry-release-snapshots.md) | Tag off-main release commits as `release/<version>` before publishing crates.io snapshots | Engineering / 16 Native integration |
| [0074](0074-cross-thread-inspector-by-snapshot.md) | Cross-thread Inspector window by plain-data snapshot and Chrome Trace Event JSON export | 3 Frame scheduling / 4 State and reactivity / 15 Developer experience |
| [0075](0075-subsecond-hot-patching-adapter.md) | Subsecond binary hot patching in an isolated unsafe-eligible adapter (`oxiview-hotpatch`) | 15 Developer experience / Engineering |
| [0076](0076-event-recording-and-deterministic-replay.md) | Versioned `.oxirec.json` event recording and deterministic headless replay | 2 Platform abstraction / 15 Developer experience |
| [0077](0077-win32-presentation-ownership.md) | Win32 surface creation, exclusive presentation and retirement (amends 0048) | 2 Platform abstraction / 11 Rendering |
| [0078](0078-native-windows-installer.md) | Independent Rust Windows installer and early distribution work (amends 0069) | 16 Native integration |
| [0079](0079-luminous-precision-visual-pack.md) | Opt-in Luminous Precision visual pack (`oxiview-luminous`) and optical rendering primitives | 5 Components and API / 7 Styling and themes / 11 Rendering |
| [0080](0080-scroll-placement-and-large-image-residency.md) | Retain scroll placement and bound large image residency (amends 0038) | 6 Retained tree / 11 Rendering / 12 Compositing and external content |
| [0081](0081-opt-in-widget-gallery-webgpu.md) | Opt-in WebGPU target for Widget Gallery (amends 0001, 0003 and 0013) | 2 Platform abstraction / 3 Frame scheduling / 11 Rendering |
| [0082](0082-luminous-precision-webgpu.md) | Luminous Precision on WebGPU (extends 0081) | 3 Frame scheduling / 11 Rendering |
| [0083](0083-isolated-filtered-surfaces.md) | Reuse isolated surfaces at matching device-pixel phases (extends 0071 and 0080) | 6 Retained tree / 11 Rendering / 12 Compositing and external content |
| [0084](0084-website-rendering-modes.md) | Web and opt-in oxiview WebGPU modes for the website | 2 Platform abstraction / 11 Rendering / 13 Accessibility |
| [0085](0085-backdrop-quality-and-shared-sampling.md) | Explicit backdrop quality, shared sampling and bounded foreground restoration (extends 0064 and 0083) | 7 Styling and themes / 11 Rendering / 12 Compositing and external content |
