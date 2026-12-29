# WASM and WebGPU for Widget Gallery

Open a static build of [Widget Gallery](../../examples/widget-gallery/README.md), switch themes with the keyboard, edit the workspace name with a Chinese input method, apply the change and scroll the records. The browser and desktop builds share the Rust view, state, layout, editor and Scene. A single WebGPU canvas displays every visible control. The application needs no JavaScript UI framework or application server.

**Status — implemented with window-free evidence on 2026-12-29. Foreground acceptance remains open.** [ADR-0081](../adr/0081-opt-in-widget-gallery-webgpu.md) records the W0 decision. W0–W7 are independent of desktop milestone order and verification prerequisites. Live evidence and acceptance are tracked separately.

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| W0 · Scope decision | Obtain an owner decision on an opt-in browser target. If accepted, record the narrow amendment to ADR-0001, the browser exception to [native threading](../adr/0003-window-threading-model.md) and GPU ownership. Update the ADR index, project rules, architecture and glossary together. | Review the scope diff against the unchanged desktop order, native APIs and verification prerequisites. Stop here if the decision stays open. |
| W1 · Build and load | Compile a minimal Rust entry point for `wasm32-unknown-unknown`. Separate host tools and target dependencies. Load the module and request a WebGPU device asynchronously. | **Boot probe** returns adapter limits and the chosen canvas format. A deliberately failed device request produces one structured error and no scheduled work. Attach the resolved dependency tree. |
| W2 · Prove Scene rendering | Exercise the existing SDF and Vello GPU paths on a real canvas before porting the application runner. Share encoding, shaders and output conversion. | **Two-Scene probe** passes the pixel checks below for both paths, including a second frame with changed content. Collect validation errors through completion. A clear or triangle alone cannot pass. |
| W3 · Drive a window | Connect a browser endpoint, one local `WindowTask`, an injected monotonic clock and a WebGPU presenter. Mount a reactive counter and a short animation. | **Turn replay** verifies burst coalescing, a timer-only wake, a local future waking without pointer input, resize retry, hide/resume and idle. One click increments once. Reversing the animation mid-flight settles at the new endpoint. |
| W4 · Share the Gallery | Extract the portable Gallery mount and view, inject fonts before layout, then wire focus, pointer capture, wheel scrolling, keys, appearance and Reduce Motion. | **Gallery replay** checks the first row, Tab and arrow focus, light/dark, invalid Apply, toggle, scrollbar drag outside the canvas and stacked layout at narrow width. Compare the same assertions in headless mode. |
| W5 · Edit text | Connect one auxiliary text input to the existing editor protocol. Support selection, preedit, commit, cancellation, undo, redo and plain-text clipboard operations. | **Editor replay** passes the Unicode and stale-session cases below. **Live IME exercise** commits 中文 once. Complete the Gallery journey with Design Studio, Apply, busy, Finish and Reset. |
| W6 · Recover and retire | Preserve application state through device replacement. Cancel outstanding work on disposal and make a fresh mount independent of stale callbacks. | **Loss and teardown probe** covers loss during resize, failed replacement, disposal during startup, and 20 mount/dispose cycles with zero live host registrations after each disposal. |
| W7 · Ship the increment | Export a self-contained static directory and a machine-readable report. Run the release workload and desktop checks. | **Static deployment exercise** passes from a clean subdirectory with no development server features. The performance table, browser evidence, headless replay and local verification all pass before sign-off. |

The first reviewable result is W2, a canvas rendering two oxiview Scenes. W4 adds a usable Gallery, W5 completes editing, and W7 is the first distributable build. Each review can stop the work without blocking a desktop milestone.

If either W2 path fails, retain the smallest failing Scene, shader diagnostics, feature and limit requirements and the pinned dependency versions. Fix the shared path or propose a bounded renderer change for review before W3. A different rendering backend cannot satisfy W2.

## Execution model

```mermaid
flowchart TD
    loader["Static loader · WASM and bundled fonts"] --> root["oxiview-app · async mount and disposal"]
    root --> task["WindowTask::poll · Scheduler · local executor"]
    browser["DOM input, visibility, resize, timer, animation frame"] --> port["oxiview-platform-web · owned event queue"]
    port --> task
    task --> host["ManagedWindow · Gallery · UiTree"]
    host -->|"editor snapshots and cursor commands"| port
    host -->|"PaintedScene"| presenter["oxiview-app · Presenter"]
    presenter --> gpu["oxiview-render-wgpu · SDF or Vello GPU"]
    gpu --> canvas["WebGPU canvas"]
    task -->|"frame demand or deadline"| port
    port -->|"arm one callback when needed"| browser
```

### W1 · Target and ownership boundaries

Use the pinned stable Rust toolchain and edition 2024. Select one local desktop browser with hardware WebGPU in a secure context. Record the exact browser build, OS, adapter information available to the host and display settings. No browser matrix, compatibility tiers, WebGL, Canvas 2D raster output, CPU presenter or DOM widget renderer enter this increment. Keep the desktop CPU renderer available as a test reference outside the WASM artifact.

| Boundary | Responsibility |
| --- | --- |
| [Workspace dependencies](../../Cargo.toml) | Define versions centrally. Add target-specific `wasm-bindgen`, `wasm-bindgen-futures`, `js-sys` and narrowly selected `web-sys` bindings. Match the binding generator CLI to the lockfile. Compile procedural macros on the host and keep [Builder and .oxi semantics](../adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md) unchanged. |
| [Browser platform adapter](../../crates/oxiview-platform-web/src/lib.rs) | Register a platform adapter in [layers.toml](../../xtask/layers.toml) with only base and platform as workspace providers. Own DOM listeners, editor projection, browser time and callback cancellation. Expose owned events and identifiers. |
| [oxiview-render-wgpu](../../crates/oxiview-render-wgpu/src/lib.rs) | Bind a stable canvas ID to a safe `SurfaceTarget::Canvas` in the rendering adapter. Keep the device, queue, surface, caches and current texture local. Retain base and Scene as the only runtime workspace providers. |
| [oxiview-app](../../crates/oxiview-app/Cargo.toml) | Compose the two adapters by canvas ID. Own an async mount operation and a disposable session. Construct the application inside the window's reactive scope. Implement `Presenter` here to avoid a rendering-to-window dependency. |
| [oxiview](../../crates/oxiview/Cargo.toml) | Re-export the target-specific mount entry and session. Keep the native runners intact. Ordinary apps need only the framework renderer feature. Leave the public [gpu feature](../adr/0070-public-wgpu-through-the-gpu-feature.md) out of this increment. |

Audit the resolved **target** graph. The native app depends on `notify`, the headless adapter and CPU renderer. Isolate file watching, native runners and headless exports, including their call sites. Check the text stack's `system` feature separately from font injection. Keep browser types out of public signatures, pure-domain code and the platform port under [ADR-0060](../adr/0060-clean-architecture-invariants-and-pure-domain-gates.md). Do not add target conditionals to the Gallery view.

Start with a renderer probe in W1 and repeat the checks on the actual Gallery library as a WASM `cdylib` in W4. For each, inspect both features and runtime paths. A clean compile alone misses unsupported operations such as [OS thread creation on this Rust target](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html). Trace startup, first paint, input and teardown for blocking waits, native clocks, filesystem access and thread creation.

### W2 · Two paths to one canvas

The [workspace](../../Cargo.toml) pins wgpu 30.0.2 with native backends and WGSL, and Vello GPU 0.4.0. Select wgpu's `webgpu` feature and `Backends::BROWSER_WEBGPU` for the browser build. Request an adapter compatible with the canvas. Check shader features, storage buffer limits, texture sizes and renderable formats against the actual workloads before requesting the device.

Separate reusable encoding from the native [process singleton](../../crates/oxiview-render-wgpu/src/process.rs), [blocking device and error-scope work](../../crates/oxiview-render-wgpu/src/device.rs) and [acquisition worker](../../crates/oxiview-render-wgpu/src/acquisition.rs). Await initialization before the first resize. Within a drawable callback, acquire the [current canvas texture](https://www.w3.org/TR/webgpu/#canvas-context), encode, submit, present and release it before yielding. Pop validation scopes in reverse order and handle their results asynchronously with the device generation and submission ID. Keep CPU readback and GPU waits off the presentation path.

| Probe | Required route | Evidence |
| --- | --- | --- |
| Rounded rectangle with an inside border and translucent fill | [SDF compute shader](../../crates/oxiview-render-wgpu/src/raster.wgsl) into RGBA8, then the encoded output pass | Assert SDF path selection. Check the center, border, transparent exterior and changed second-frame position. |
| Clipped path, radial gradient, an outline glyph, a [bitmap glyph](../../crates/oxiview-text/tests/fonts/README.md) and a translucent overlap | [Vello GPU](../../crates/oxiview-render-wgpu/src/vector.rs) into linear RGBA16F, then [output conversion](../../crates/oxiview-render-wgpu/src/copy.wgsl) | Assert Vello selection and bitmap atlas reuse when only the path moves. Check clipping, channel order, edge alpha and color conversion. |

Present to the preferred supported BGRA8 or RGBA8 unorm format. For tests only, run the same final pass into a copyable texture and read it asynchronously. Normalize channel order and alpha convention before comparing with pinned offscreen reference pixels. Require exact exterior clipping and at most four code values per 8-bit channel at preselected interior and glyph samples, following the [M4 reference](../adr/0038-vello-gpu-and-glyph-atlas.md). Independently inspect the visible canvas for scale, orientation and compositing. Fail on any uncaptured GPU error or failed validation scope.

### W3 · Window turns without a blocking runner

Use one browser event loop for DOM callbacks, the local reactive executor, layout, painting and submission. The transferable [endpoint and waker](../../crates/oxiview-platform/src/interface.rs) store only IDs, owned event data and notification state. Resolve IDs in an adapter-local registry on the owning thread. Never force DOM or GPU objects to implement `Send` or `Sync`. Leave the native background pool and acquisition workers outside the browser path.

Use a browser-specific entry in the composition root instead of the synchronous `Platform::run` contract. The browser endpoint exposes no native surface handle. Its blocking wait methods return an explicit operation error. A test endpoint counts calls to both wait methods and requires zero across the full journey.

1. Await the device and required fonts, then create [WindowTask](../../crates/oxiview-window/src/task.rs) with the [managed host](../../crates/oxiview-app/src/host.rs). Route callbacks into an ordered queue. A nested callback can enqueue work but cannot re-enter the running task.
2. Take ownership of the task for each `poll()`. On `Progress`, restore the returned task and drain a bounded batch. Yield to the browser on budget exhaustion. On `Idle`, retain the task and arm at most one timer for the earliest deadline. A wake can supersede that timer. On `Finished` or error, unregister callbacks and release the session.
3. Let the [scheduler](../../crates/oxiview-window/src/scheduler.rs) request one [animation frame](https://html.spec.whatwg.org/multipage/imagebitmap-and-animations.html#animation-frames) at a time. Convert input capture, callbacks and deadlines to the same monotonic origin. Estimate the refresh interval from active callbacks. Label predictions explicitly. A burst of 100 invalidations before one opportunity must yield one submission.
4. Stage the latest canvas content size and device pixel ratio (DPR) together. Apply the rounded physical size once at the start of a drawable callback. The [resize turn](../../crates/oxiview-window/src/turn.rs) can paint immediately without frame preparation. Suppress duplicate painting at that opportunity. Acknowledge only the current token after submission or zero-size suspension. A skipped frame retains demand.
5. Suspend display callbacks when hidden or zero-sized. Preserve outstanding demand across cancellation. On return, resample size and time, arm a fresh opportunity and draw current state once. Test a pending request across hide/show, including the case where the scheduler was already armed. No catch-up loop.

### W4–W5 · One application and one editor model

Share [Gallery state and mount](../../examples/widget-gallery/src/lib.rs) and [view construction](../../examples/widget-gallery/src/view.rs) between the native executable and the Web entry. Keep CLI parsing, file export and the threaded replay driver on the host. Extract common state assertions from [the Gallery script](../../examples/widget-gallery/src/headless.rs). Compare focus, validation, pending name, selected theme, visible row range and final state. Keep the standard 120 records for functional tests.

* **Fonts.** Use [TextSystem](../../crates/oxiview-text/src/lib.rs) with system discovery disabled. Register [Noto Sans](../../crates/oxiview-text/tests/fonts/README.md) and the [editing subset](../../examples/markdown-editor-oxi/tests/fonts/README.md) with explicit fallback order and ship their licenses. Require zero missing glyphs for the test strings. The subset covers only the fixture characters. A missing required asset must identify the failed font before mount.
* **Coordinates.** Treat one logical unit as one CSS pixel in an untransformed canvas. Subtract the canvas content origin for pointer coordinates. Apply DPR only to the backing size. Replay DPR 1, 1.25 and 2, page scroll and the wide-to-stacked transition. Check hit targets, capture loss, wheel delta units and the candidate anchor after scrolling.
* **Focus.** Keep one keyboard owner across canvas and auxiliary input. Map physical and logical keys separately. Decide which defaults to consume during the DOM event. Preserve browser shortcuts outside the focused application. On blur or pointer cancellation release capture, modifiers and active composition safely.
* **Text.** Position one focusable auxiliary textarea at the caret. Mirror the [session snapshot](../adr/0043-native-text-input-session-snapshots.md) and project queued edits until acknowledged. Convert [selection offsets](https://html.spec.whatwg.org/multipage/form-control-infrastructure.html#textFieldSelection) in UTF-16 to UTF-8 byte ranges against the displayed text. In `A🐍中`, offsets `1..3` map to bytes `1..5`. Reject a split surrogate. Use this as a range test independent of Gallery validation.
* **Composition.** Reconcile [composition and input events](https://www.w3.org/TR/input-events-2/) into [ordered edits](../../crates/oxiview-platform/src/editor.rs). Preedit leaves the committed signal and history untouched. Confirming 中文 over a selection produces one commit and one undo step, including when a final input event follows composition end. Check Escape, Enter, blur, an external edit and a late callback after refocus. Keep one history in Rust.
* **Clipboard.** Start privileged operations during user activation. Match replies by request and focus lifetime. Denied or stale writes leave selected text intact. Cut only after a successful write to the still-current selection. Keep text out of diagnostics.

### W6 · Failure and lifetime rules

| Event | Required transition and observable result |
| --- | --- |
| Mount cancelled while waiting for assets or device | Invalidate the session first. Late completions release resources without mounting a tree or scheduling a frame. |
| Surface needs reconfiguration | Retire the old texture, configure the latest extent and retry with pending input preserved. No stale resize acknowledgement. |
| Device lost while active | Pause submission, keep the tree, selection and scroll offset, and invalidate the device generation. Recreate the device, pipelines, atlas and layer caches asynchronously. Repaint the latest state without another input event. |
| Replacement fails or is lost before first successful submission | End this recovery attempt with a typed diagnostic and stop scheduling. An explicit remount can start fresh. |
| Disposal | Retire the session, remove listeners and the input element, cancel callbacks, shut down scoped work and release the presenter before the endpoint. Old generation callbacks cannot affect a new mount on the same canvas. |

Inject each transition in deterministic tests. Also destroy a test device deliberately in the live probe and verify a new generation draws the same committed Gallery state. Record injected and observed failures separately.

## Backend coverage

| Capability | Browser target | Headless reference | macOS / Windows / Linux |
| --- | --- | --- | --- |
| Window and timing | One canvas, on-demand, local callbacks | Virtual clock and replay | Existing platform plans and policies unchanged |
| Drawing | WebGPU only, SDF and Vello GPU | CPU reference and Scene assertions | Existing renderer selection unchanged |
| Editing and interaction | Keyboard, mouse, wheel, single-line IME and plain text | Session, selection and state assertions | Existing input adapters unchanged |
| Packaging | Static assets and generated bindings | Local test fixtures | No changes to M13 distribution |

Exclude multi-window services, file panels, persistent storage, drag and drop, native child views, external textures, media, hot patching, a screen-reader bridge and worker rendering. Advertise only implemented capabilities. Desktop accessibility and port milestones remain independent. Further work needs a separate scope decision after W7.

## Verification

Start with the existing window-free checks from the repository root.

```sh
cargo xtask verify
cargo run --release -p widget-gallery -- --headless
```

The desktop suite includes deterministic conversion, lifecycle, scheduling and report-validation tests. Include the [resize retry](../../crates/oxiview-window/src/resize_retry_tests.rs) and [host wake](../../crates/oxiview-app/src/host_tests.rs) regressions. Keep WASM toolchain checks scoped to the opt-in target. Adding WASM to the global [cross-target list](../../xtask/src/targets.rs) would change desktop prerequisites.

The [separate browser workflow](../../examples/widget-gallery/README.md#webgpu-build) uses the following commands.

```sh
cargo tree --locked --target wasm32-unknown-unknown -p widget-gallery -e normal,features
cargo check --locked --target wasm32-unknown-unknown -p widget-gallery --lib
cargo xtask web build --release
cargo xtask web verify
```

The build emits an HTML shell, minimal module loader and generated bindings, WASM, fonts and licenses under `target/xtask/web/dist/`. Resolve assets relative to the deployed module. Serve the directory locally under a non-root path with the WASM MIME type. Check startup without external requests. The verification command runs window-free probes and validates their report. A missing tool or unavailable WebGPU device must leave the corresponding result unverified.

The confirmation hook covers the separate `cargo xtask web smoke --release` command. Announce the expected duration and wait for owner readiness before opening a visible measurement window. Run the two Scenes, the Gallery journey with a real Chinese IME, loss recovery and the performance workload. A hidden harness cannot establish candidate placement or human visual acceptance.

### W7 · Release criteria

Use a release build on one recorded machine, a foreground tab and a 1280 × 720 logical viewport at DPR 1. Derive interval **T** from the median of 120 consecutive active animation-frame intervals before sampling. Record browser build, adapter, viewport, scale, toolchain, revision and raw counts in `target/xtask/web/report.json`. Only the foreground exercise can establish acceptance against these thresholds.

| Exercise | Measurement and pass condition |
| --- | --- |
| Cold start | Five fresh loads with browser cache disabled on loopback. Report each navigation-to-first-Gallery-submission duration, raw and transferred bytes by asset, and font/device initialization times. All five loads must complete without missing assets or GPU errors. |
| Input | Apply 120 spaced pointer changes at varying phases. Measure oldest consumed capture to successful submission. Require 120 matched changes and p95 ≤ 2T. Report p50, p95 and maximum. |
| Virtual scrolling | Use a separate 100,000-row fixture with the Gallery row renderer. Warm up for 2 s, scroll continuously for 10 s and repeat three times. Each run must advance the visible range, have no blank viewport and achieve p95 paint-to-submit ≤ T. Report submission gaps over 1.5T and peak mounted rows. |
| Idle | After motion settles and the editor loses focus, observe 30 s. Require zero framework animation-frame callbacks, paints and submissions. Inject a wake afterward and require a successful frame. |
| Recovery | After device replacement, require a successful first submission, unchanged application state and zero references to retired generations in active caches. Report recovery duration. |

Submission time measures work handed to the browser. It cannot establish physical display time or zero dropped visible frames. Keep the [native performance history](../performance/history.md) separate. Preserve raw reports and inspect visual diffs before requesting any baseline or snapshot approval. Record actual results and owner sign-off below only after execution.

## Acceptance record


### Window-free verification on 2026-12-29

* **W0–W2.** The [decision](../adr/0081-opt-in-widget-gallery-webgpu.md) covers only this Gallery. The [runner](../../xtask/web/runner.mjs) audits the locked WASM graph and serves the release output from a clean subdirectory. The device rejection probe and [SDF and Vello readbacks](../../crates/oxiview-render-wgpu/src/web/probes.rs) ran on hardware WebGPU. The four frames reused the glyph atlas and the largest channel difference was one code value.
* **W3–W5.** The counter exercises the [local window task](../../crates/oxiview-app/src/web.rs). The [Gallery replay](../../examples/widget-gallery/web/checks.js) and native headless driver use the same [Rust checkpoints](../../examples/widget-gallery/src/assertions.rs). The browser tests cover three DPR values, scrolling with a focused editor, composition cancellation, undo and redo, stale input and simulated clipboard replies.
* **W6.** The test destroys the device during resize and observes generation two submit the retained state. It exercises zero-size suspension, cancelled startup, injected replacement failure, loss before the replacement's first frame and 20 clean disposal cycles.
* **W7.** The release export includes static files, relative asset URLs, fonts and license texts. The [evidence checker](../../xtask/src/web/evidence.rs) independently validates the five no-store navigations, matched pointer submissions, three 100,000-record runs, idle interval and wake. Submission timing ends before display presentation.

The owner requested window-free verification. The real Chinese IME, visual candidate positioning, foreground performance and owner sign-off remain open. The report leaves `liveIme` null for headless runs. No native measurement or baseline update is part of this record.

#### Recorded headless run

Chrome 159.0.8154.113 on Apple M2 Pro (Darwin 27.2.0 arm64, Metal 3) ran the
release build at 1280 × 720, DPR 1. The source was the working tree based on
`1c086de`. The machine report marks the tree as modified. These are diagnostic
measurements for this run.

| Metric | Result |
| --- | --- |
| Navigation to first Gallery submission, five loads | 221.3, 51.3, 53.8, 50.0 and 54.9 ms |
| Median requestAnimationFrame interval, 120 intervals | 16.7 ms |
| Capture to submission, 120 of 120 changes matched | p50 14.1 ms, p95 20.9 ms, maximum 22.3 ms |
| 100,000 rows, three ten-second runs | p95 3.8, 3.9 and 3.9 ms. Peak 22 mounted rows. No blank samples or gaps over 1.5T. |
| 30 seconds idle | Zero callbacks, paints and submissions. One submission after a wake. |
| Device recovery | 10.6 ms to first submission of generation two |
