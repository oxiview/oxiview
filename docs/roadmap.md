# Milestone roadmap

Progress from small to large. Every milestone delivers a runnable demo, tests, and metrics integrated into verification, without carrying unfinished work across milestones. Detailed plans are developed one milestone at a time in `docs/plans/`.

## Guiding principles

1. **Every milestone is runnable**: demo application + tests + metrics.
2. **Finalize abstractions only after a second implementation**: Scene (CPU / wgpu), platform (macOS / headless, ADR-0018), layout (Taffy / test double). Every interface with only one implementation is marked unstable.
3. **Crate layering and dependency direction are fixed from M-1**, enforced by `cargo xtask` (ADR-0021).
4. **Local verification only**: interpret every reference to integration into CI as integration into `cargo xtask verify` (ADR-0019).
5. **Build robustness first**: injectable clocks, scheduling, and randomness; no panics in rendering paths; end-to-end tracing; fuzz text and input code; recover from GPU device loss.
6. **Reserve concrete extension points**: deferred capabilities such as accessibility semantics, continuous frame policies, and shared-thread mode have space in the types from the start, protected by tests.

## Milestones

A ✅ marks a milestone whose detailed plan records completion. For milestones
in progress, the table names what is already usable and what remains open.
Rows appear in delivery order. Milestone numbers are stable identifiers, so M13
follows M15 ([ADR-0069](adr/0069-distribution-after-native-ports.md)). Unnumbered
rows close work that belongs to an existing plan.

| # | Name | Key scope | Related ADRs |
|---|---|---|---|
| M-1 | [Engineering baseline](plans/m-1-engineering-baseline.md) ✅ | **Choices**: technology, design, build system, directory constraints (ADRs 0019–0023); **conventions**: AGENTS.md (unsafe/panic/errors, API stability and versions, dependencies, commits and branches); **skills**: ADR and glossary maintenance, scaffolding (crates/widgets/capabilities), review checklist, verification; **test harness**: snapshots, benchmarks, performance; **agent harness**: automated `cargo xtask` verification; workspace skeleton + dependency rules and checks | 0001, 0019–0023 |
| M0 | [Foundation](plans/m0-foundation.md) ✅ | Retained Scene; CPU renderer (vello_cpu) with pixel snapshots; offscreen wgpu renderer with a process-wide device; injectable clocks, scheduling, and randomness; tracing; one macOS window presenting by blit | 0012, 0016 |
| M1 | [First window](plans/m1-first-window.md) ✅ | Platform interface; macOS + headless platform backends; main/window thread separation; wgpu surface; on-demand frame scheduling and vsync; SDF fast path; measured native performance baselines and visual acceptance | 0002, 0003, 0004, 0018, 0026 |
| M2 | [Node tree and layout](plans/m2-node-tree-and-layout.md) ✅ | Incremental Taffy layout, retained node painting, stacking and pointer capture. Layout Lab passed native manual acceptance. Three CPU snapshots and eight performance baselines were accepted. | 0007, 0008, 0009, 0027, 0028, 0029, 0030, 0031, 0032, 0033, 0034 |
| M3 | [Reactivity and components](plans/m3-reactivity-and-components.md) ✅ | Signals, scopes, Show/For, Builders, optional Rust `view!`, function components, local executor and background pool. Snake passed native review and replay. Four reactive and component workloads passed performance baseline comparison. | 0005, 0006, 0035 |
| M3+1 | [Precompiled .oxi sources and Snake](plans/m3-plus-1-oxi.md) ✅ | Optional view fragments, named views, typed styles and reusable Rust logic. The `snake-oxi` example reproduces Snake through the same Builders and replay. | 0006, 0008, 0037 |
| M4 | [Real text and Snake](plans/m4-text-and-snake.md) ✅ | Rich text, Flex/Grid text baselines, hybrid glyph rendering, COLRv1 and the Vello GPU glyph atlas. Snake passed native text review. The owner accepted eight snapshots and four performance baselines. | 0010, 0012, 0038 |
| M5 | [Focus, keyboard, and themes](plans/m5-focus-keyboard-and-themes.md) ✅ | Focus traversal and recovery, layered Keymaps, state variants, theme hot reload and system preferences. Snake M5 passed native settings review and persistent rebinding replay. Three snapshots and three benchmark baselines were accepted. | 0008, 0011, 0017, 0039–0041 |
| M6 | [Text editing and the Markdown editor](plans/m6-text-editing-and-markdown.md) ✅ | Unicode editing, inline IME, selection, undo and fuzzing. The two-pane Markdown editor passed native macOS review and release replay with diagrams, math, clipboard and file panels. Three editor snapshots and three performance baselines were accepted. | 0010, 0011, 0042, 0043 |
| M7 | [Basic widgets and scrolling](plans/m7-widgets-and-scrolling.md) ✅ | Oxiview Logs passed native review, release replay and the three collection benchmarks. Stable 120 FPS and Apple hitch time ≤ 1.2 ms/s remain open as the [native scrolling follow-up](plans/m7-widgets-and-scrolling.md#native-scrolling-follow-up), scheduled before M14. | 0001, 0009, 0044–0047 |
| M8 | [Interruptible animation](plans/m8-interruptible-animation.md) ✅ | Springs, easing, gesture handoff, timelines and retained transform and opacity updates. Motion Lab passed native motion and idle checks, deterministic replay and three benchmarks. The owner accepted the mid-flight snapshot. | 0004, 0008, 0015, 0050 |
| M9 | [Multiple windows and desktop services](plans/m9-multiple-windows-and-desktop-services.md) ✅ | Per-window menus and file panels, a shared clipboard, drag and drop, title bars and materials. The workbench passed native and headless runs on dedicated and shared window threads and both service benchmarks. The owner accepted the extended-sidebar snapshot. | 0003, 0017, 0048, 0049 |
| M10 | [Compositing and external content](plans/m10-compositing-and-external-content.md) ✅ | Shared `oxiview::gpu` device access, continuous window and layer policies, isolated repaint boundaries with a GPU layer cache, external textures and triple buffering, an independent Metal underlay surface, synchronized `NSView` child views and `oxiview-media-macos`. Compositing Lab and the bilingual `oxiview-ui-design` 3D & External showcase passed native and headless verification; five snapshots and three performance baselines were accepted. | 0004, 0013, 0070, 0071, 0072 |
| M11 | [Developer tools](plans/m11-developer-tools.md) | Inspector; signal dependency graph; per-frame profiling and Chrome trace export; code hot patching; event recording/replay | 0016, 0074–0076 |
| M12 | Accessibility | AccessKit and macOS adapter | 0014 |
| — | [Design system completion](plans/native-design-system-and-component-libraries.md) | Finish the Linear Precision guide and the remaining `oxiview-widgets` and `oxiview-widgets-extra` waves in the [component inventory](plans/design-system-component-inventory.md). Acceptance includes macOS screen-reader checks through the M12 adapter. | 0051, 0057, 0067, 0068 |
| — | [M7 native scrolling follow-up](plans/m7-widgets-and-scrolling.md#native-scrolling-follow-up) | Close stable 120 FPS and average Apple hitch time ≤ 1.2 ms/s on the native 100,000-row list | 0046 |
| M14 | [Windows port](plans/m14-windows-desktop.md) | Windows x64 Win32, DX12, CPU fallback, modal resize, DPI and IMM32. Native acceptance, TSF and accessibility remain open. | 0002, 0018, 0077 |
| M15 | Linux port | Wayland first, X11 compatibility; complete accessibility; full platform matrix | 0002, 0018 |
| [M13](plans/m13-distribution.md) | Distribution | Windows x64 installer and packaging in progress. Cross-platform signing, automatic updates and application lifecycle remain open. | 0017, 0069, 0078 |

The [Layout Lab](../examples/window/README.md) exercises the M2 tree and
[Snake](../examples/snake/README.md) integrates M3 views with M4 text.
[Snake in .oxi](../examples/snake-oxi/README.md) pairs Rust application logic
with M3+1 views and styles. The [language server and Neovim plugin](../editors/oxi.nvim/README.md)
support editing and navigating these files.
The [continuous animation demo](../examples/animation-fps/README.md) measures
the native presenter by requesting each successive frame through the on-demand
scheduler. [Motion Lab](../examples/motion-lab/README.md) exercises the M8
animation API, and [Compositing Lab](../examples/compositing-lab/README.md)
exercises M10 continuous layer policies, external 3D textures, independent
underlay surfaces, and native video child views.
[Native frame pacing](adr/0036-fifo-drawable-readiness.md)

## Independent increments

[WASM and WebGPU for Widget Gallery](plans/wasm-webgpu.md) is an
independent, WebGPU-only browser target. It has no delivery slot or dependency
in the desktop sequence. [ADR-0081](adr/0081-opt-in-widget-gallery-webgpu.md) covers the Gallery and its probes. [ADR-0082](adr/0082-luminous-precision-webgpu.md) adds a separate Luminous Precision preview.

[Website rendering modes, W8–W13](plans/website-webgpu.md) is an
independent increment. The website now offers a reversible WebGPU view,
staged WASM delivery, external images and HTML semantics. The
[acceptance record](plans/website-webgpu.md#acceptance-record) separates
headless evidence from remaining foreground checks.
[ADR-0084](adr/0084-website-rendering-modes.md) compares the fallback options.
