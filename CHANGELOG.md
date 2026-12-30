# Changelog

All notable changes to this project are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and release headings match the lightweight `release/<version>` tags described in [Git workflow](docs/conventions/git-workflow.md#registry-releases-and-tags) and [ADR-0073](docs/adr/0073-tagged-registry-release-snapshots.md).

## [Unreleased]

## [0.0.1-beta.3] - 2026-12-30

### Fixed

- GPU rendering preserves the color of linear, radial and sweep gradients when only opacity changes. Dark fades over images no longer need a separate alpha mask to avoid colored bands.

## [0.0.1-beta.2] - 2026-12-30

### Added

- Rust styles can select adaptive Gaussian or Dual Kawase backdrop sampling. `BackdropGroup` filters a union of panes once. Separate draws retain painter-order sampling. See [backdrop quality](docs/adr/0085-backdrop-quality-and-shared-sampling.md).
- [Animation FPS](examples/animation-fps/README.md#overlapping-backdrop-blur) measures static and moving glass stacks, offscreen completion and optional per-pass GPU timestamps.

### Changed

- Clear Glass Studio uses adaptive filtering for both rails. The default style keeps the bounded Gaussian kernel.
- The GPU renderer batches eligible solid backdrops, reuses filter bindings and skips redundant distance and color calculations. Isolated panels can restore small foreground changes or repair bounded background changes.
- The [glass performance report](docs/performance/glass.md) compares Adaptive with Skia Ganesh on Metal. The website and both READMEs now show the latest offscreen results.

## [0.0.1-beta.1] - 2026-12-29

### Added

- The first beta adds the optional `luminous` feature and publishes `oxiview-luminous` and `oxiview-platform-web`. Desktop rendering remains the default. See the [Luminous Precision guide](docs/conventions/luminous-precision.md) and [WebGPU examples](examples/widget-gallery/README.md#webgpu-build).
- The website now supports mouse text selection and plain-text copying in WebGPU. Both modes share a glass search panel and a pointer highlight that respects Reduce Motion. Headings use the Inter optical-size axis through the new opt-in text shaping setting.
- A Web / WebGPU switch brings Rust rendering to the whole bilingual website. The site checks the adapter and validates its first submission before switching. It loads demo modules on demand, uses external image and font resources, and returns to Web if startup or device recovery fails.
- The [oxiview website](website/README.md) brings the design guides, component source, application previews and two on-demand WebGPU demos into a searchable English and Simplified Chinese catalog.
- Widget Gallery and Luminous Precision can run on a WebGPU canvas. The [WebGPU preview guide](examples/luminous-precision/README.md#webgpu-preview) covers building and serving the static files.
- Luminous Precision opens in English and offers Simplified Chinese through the top bar and command palette. The [showcase](examples/luminous-precision/README.md#views-and-input) includes three interactive gallery screens, their original artwork and a dedicated hover tilt sample.
- `View::surface_boundary()` lets a self-contained panel reuse its filtered contents while scrolling.

### Changed

- `TextShaping` now accepts `optical_sizing`. Set it to `false` or use `..Default::default()` to preserve the existing metrics when constructing the struct.
- Luminous comet trails now follow rounded borders with inset gradients. Controls default to Subtle. The [Border Trail Lab](examples/luminous-precision/README.md#border-trail-lab) starts with Standard, offers a brighter Showcase preset and lets you adjust the orbit or replay a pulse.

### Removed

- Removed the Luminous Precision Before/After page, its `C` shortcut and its two image exports. Keys `1`–`3` still select Motion Gallery screens and `4` opens Clear Glass Studio. The 13-image preview set now includes `06-main-stage-zh.png`.

### Fixed

- The WebGPU renderer can be built from its published package. Its diagnostic font is supplied by the Gallery probe. The facade keeps native device access, desktop developer tools and hot-patching exports on native targets.
- WebGPU previews continue repainting after a canvas resize interrupts a pending animation frame.
- Clear Glass Studio reuses its scenery and glass effects across scroll positions, including fractional offsets. Sidebar selections no longer trigger full layout passes.
- Closing a hovered inspector or switching views during a drag no longer sends visual updates to retired controls.

## [0.0.1-alpha.5] - 2026-12-24

### Added

- The standalone `cargo oxiview` CLI builds Windows x64 setup executables, portable ZIPs, MSI databases and MSIX packages. It can inspect signed release manifests and invoke the publisher's Windows SDK signing tool. See the [packaging guide](crates/oxiview-bundler/README.md).
- The native CPU setup template supports English and simplified Chinese, light and dark appearances, keyboard navigation and silent installation. The [Window Lab configuration](examples/window-lab/oxiview.toml) demonstrates the package format.
- The Windows installation engine supports per-user and machine scope, verified staging, recovery, upgrades, rollback, source-based repair, uninstall and explicit HTTPS updates for signed per-user installations.

### Changed

- Windows applications can disable the default `renderer-wgpu` feature to build with CPU presentation only. The `gpu` feature continues to enable wgpu.

## [0.0.1-alpha.4] - 2026-12-23

### Added

- A Windows x64 Win32 backend with DX12-first wgpu presentation, CPU fallback, per-monitor DPI, multi-window scheduling, IMM32, clipboard, asynchronous file panels and file drops. See [Window Lab](examples/window-lab/README.md) and the [coverage matrix](docs/plans/m14-windows-desktop.md#backend-coverage).

### Changed

- The native surface constructor now takes the object kind and a platform owner. Window threads honor display deadlines independently of host timers and check due timers during sustained input.

### Fixed

- Signal bindings updated in a hosted event now settle before the window schedules its next frame, including when a background worker wakes an idle window.
- Windows file panels receive a cancellation request on their owning thread when their window closes.

### Known limitations

- Windows Server 2025 x64 testing over RDP confirmed native CPU presentation and software DX12. WARP exceeded the 12-second smoke timeout on two first runs and missed the initial resize deadlines. Set `OXIVIEW_FORCE_CPU=1` for ordinary hosted windows on slow software adapters. Hardware DX12, Vulkan, Windows 10/11 client editions and interactive IME candidate positioning still need validation.

## [0.0.1-alpha.3] - 2026-12-18

### Added

- An opt-in Inspector window with element picking, box-model highlights, a live signal dependency graph, trigger history, per-frame profiling and Chrome trace export. See the [DevTools Lab](examples/devtools-lab/README.md) for the keyboard shortcuts and a runnable example.
- Versioned event recordings with deterministic headless replay, plus optional Rust hot patching that preserves host-owned signals.
- A [live hot-patch check](examples/devtools-lab/README.md#live-hot-patch-check) that verifies a Rust edit and its reversal in one process with Dioxus CLI 0.7.10.

### Fixed

- A live `dx` patch now reaches the updated Rust view builder in `AppWindow::hot_hosted` and `AppWindow::hot_view`. DevTools Lab updates completed-row styling immediately and checks rendered output across remounts.
- Inspector properties now scroll beneath a fixed header. Graph cards, connections and zoom controls stay within the graph pane when it sits below a toolbar.
- Reactive updates reuse notification storage and replace signal values in place. This reduces the cost of bound style updates and batched memo propagation.

### Known limitations

- The macOS hot-patch probe confirmed submission of the edited frame. Metal did not report a positive presentation timestamp for that frame. The [headless and offscreen checks](docs/plans/m11-developer-tools.md#local-verification-on-december-18-2026) verified the changed pixels and their restoration.

## [0.0.1-alpha.2] - 2026-12-11

### Added

- Built-in clipboard shortcuts (`editor.copy`, `editor.cut`, `editor.paste`) across all `Editable` editors (`TextField`, `TextArea`, `editable_text`) using `ShortcutPlatform::primary_modifier()` (`Cmd+C/X/V` on macOS, `Ctrl+C/X/V` plus `Ctrl+Insert` / `Shift+Delete` / `Shift+Insert` on Windows and Linux), with stale-reply validation (`session`, `revision`, `selection`, focus) and uniform IME preedit protection.
- Read-only editor mode (`read_only` / `set_read_only` / `is_read_only`) on `Editable`, `View`, `UiTree`, `TextField`, and `TextArea`, plus `NodeSemantics::read_only`: focusable, selectable, and copyable while blocking edits and degrading `Cut` to `Copy`.
- Password / secure editor mode (`secure` / `set_secure` / `is_secure`) on `Editable`, `View`, `UiTree`, and `TextField` (including `TextField::TOGGLE_REVEAL_ACTION` and `toggle_reveal`), backed by grapheme-aligned `MaskedText` (`•`), copy/cut blocking, and redaction of `NodeSemantics::value` and `TextInputSnapshot::text`.
- Standard macOS **Edit** submenu (`Undo`, `Redo`, `Cut`, `Copy`, `Paste`, `Select All`) on the fallback menu bar with `autoenablesItems` enabled solely on the Edit submenu, First Responder (`target = nil`) routing, `ContentView` `NSMenuItemValidation` (`validateMenuItem:`), and semantic `WindowEvent::EditAction` dispatch.
- `UiDispatchResult::clipboard_handled` and `ManagedWindow` clipboard consumption boundary so framework-owned clipboard replies are consumed internally while host-originated `RequestId` replies pass through to `WindowHost::event`.
- `EditAction`, `EditMenuState`, `PlatformCommand::EditMenuState`, and `read_only` / `secure` / `can_undo` / `can_redo` fields on `TextInputSnapshot`.

### Changed

- Moved `max_chars` (Unicode scalar limit) enforcement into `oxiview-text::Editor` (`set_max_chars`) and `UiTree::set_editor_max_chars` so oversized pastes and commits in `TextArea` truncate within a single atomic undo step.
- Updated `examples/markdown-editor-oxi` keymap extension to replace conflicting default clipboard chords cleanly without triggering `KeymapError::Conflict`.

## [0.0.1-alpha.1] - 2026-12-07

### Added

- Initial pre-release crates.io snapshot of the `oxiview` native desktop UI workspace covering milestones M-1 through M10 (retained UI tree, reactivity, layout, Unicode text and IME editing, focus/Actions/themes, Linear Precision standard and extra widgets, interruptible animation, multiple windows and desktop services, GPU compositing, and external content).
