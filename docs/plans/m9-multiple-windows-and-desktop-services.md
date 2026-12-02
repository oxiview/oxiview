# M9 — Multiple windows and desktop services

M9 gives a native desktop application independent project windows and access to the operating system from each window. A project window can open another project, receive a file drop and continue working after its sibling closes. The first implementation ran on the M7 checkout. The integrated workbench runs with M8 state transitions on macOS and headless. [Roadmap](../roadmap.md) · [Platform order](../adr/0018-macos-first-headless-backend-hedge.md) · [M8 acceptance record](m8-interruptible-animation.md#acceptance-record)

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| 1. Window lifetime | Give each exported Metal surface handle a reclaimable native owner. Preserve the rendering adapter's safe entry points and the foundation's single unsafe constructor declaration. | A clone or live renderer keeps the native resource valid after the window closes. Releasing the final owner allows reclamation. Exercise the last-owner and renderer teardown paths. |
| 2. Run multiple windows | Create and destroy windows on the main thread, including requests made after startup. Keep factories, event queues, reactive state, rendering and resize acknowledgement associated with their window. Support the default dedicated window thread and an opt-in shared window thread. | Open a sibling at runtime. Exercise both placements, shared thread-local state, independent wake or timer delivery, closing either window first and exit after the last close. A failed factory must release its endpoint. |
| 3. Desktop services | Expose owned menu actions, folder and multi-file panels, text and PNG clipboard data, incoming and outgoing drags, and window chrome. Dispatch AppKit work on the main thread. Give the deterministic driver equivalent request, reply and cancellation semantics. | Exercise window-specific menu and drop routing, concurrent panel requests across windows, cancellation, a shared clipboard and invalid or stale requests. Preserve M6's single-file and plain-text callers. |
| 4. Title bars and materials | Support an extended title bar and the macOS sidebar material while keeping system window controls and a usable drag region. Present transparent Scene content over the material. | Switch to and from custom chrome, check the native control and material view configuration, and resize and close windows with the normal presenter. |
| 5. Deliver a working application | Ship a desktop workbench that exercises the framework through the same application on macOS and in headless replay. Keep file selection and project data local to each window. | Run both headless placements, exercise the native adapter on the Mac and measure window-free desktop workloads. Run the full local verification suite. Record actual results below. |

## Execution model

```mermaid
flowchart LR
    main["Main thread · window registry and native services"]
    main -->|"events for A"| a["Dedicated window thread A"]
    main -->|"events for B and C"| shared["Shared window thread B + C"]
    a -->|"open window or desktop request"| main
    shared -->|"open window or desktop request"| main
    a --> gpu["Process-wide GPU device"]
    shared --> gpu
```

The composition root owns thread placement and presenter selection. Core drives one scheduler, renderer turn and reactive lifetime per window. A dedicated window can continue when a sibling's application callback stalls. Applications that choose a shared thread can use thread-local data and must return from callbacks promptly so siblings can run. Headless uses its injected clock for scheduling. [Window threading](../adr/0003-window-threading-model.md) · [On-demand scheduling](../adr/0004-frame-scheduling.md)

Menus, file selections and drop events belong to the receiving window. Clipboard contents are system-wide. A request ID identifies a reply within one window, so two windows may use the same ID. Native selection retains path spelling and order. Applications own file reads and writes. Dismissing a picker is an ordinary result. Closing a window retires its pending work, and destruction is terminal. [Desktop service routing](../adr/0049-route-desktop-services-through-the-window-endpoint.md) · [Editor service contract](../adr/0043-native-text-input-session-snapshots.md)

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Window creation, close and thread placement | AppKit windows and Metal presentation | Independent endpoints, virtual time and CPU presentation | Scheduled for M14 / M15 |
| Menus | Key window's actions in the application menu bar | Targeted menu activation | Scheduled for M14 / M15 |
| Folder and multiple-file selection | Sheets attached to the requesting window | Driver-supplied selection, cancellation and error | Scheduled for M14 / M15 |
| Clipboard | System pasteboard representations | One clipboard per event loop | Scheduled for M14 / M15 |
| Drag and drop | AppKit source and destination | Explicit source, target and completion | Scheduled for M14 / M15 |
| Title bars and materials | Standard and extended title bars, logical drag regions clipped around system controls, opaque or sidebar material | Observable window settings and drag rectangles | Scheduled for M14 / M15 |

Applications can query backend support. Headless models service state and event delivery. AppKit owns native pixels, file picker behavior and interaction with other applications. Notifications, signing and distribution are tracked with lifecycle in M13. Tachu's worker entry points, workspace restoration and product acceptance remain application responsibilities. [Native integration](../adr/0017-native-system-integration.md)

For a local tachu-rust pilot on macOS 14 or later, port one React workspace view to native widgets and connect it to the existing Rust `AppServer`. That slice can exercise folder selection, multiple attachments, file drops and PNG paste. To replace the shipping Tauri host, the product also needs its worker entry points, window-state restoration, approval notifications and orderly server shutdown to pass against a packaged build. M13 is the point to evaluate that replacement. Tachu's current bundle supports macOS 13, while oxiview currently requires macOS 14. [Platform requirements](../conventions/dependencies-history.md#native-appkit-window-backend-m1-s5) · [Distribution milestone](../roadmap.md)

## Verification

Ordinary verification is window-free and includes the desktop workbench replay. Run the following from the workspace root. The AppKit probe and both native smoke modes open windows and require owner readiness under the [engineering conventions](../../AGENTS.md). Only a human-approved recording may establish performance baselines. [Performance conventions](../conventions/testing-performance.md)

```sh
cargo run --release -p desktop-workbench -- --headless
cargo xtask bench --m9
cargo xtask verify
```

```sh
cargo run --release -p oxiview-platform-macos --features diagnostics --example m9_desktop_probe -- --run
cargo run --release -p desktop-workbench -- --native-smoke
cargo run --release -p desktop-workbench -- --shared --native-smoke
```

## Acceptance record

The owner signed off on the M9 workbench and its first pixel baseline on November 25, 2026, alongside M8 Motion Lab.

| Exercise | Observed result |
| --- | --- |
| Release replay | With M8 automatic state transitions active, three windows submitted three resize frames and 28 ordinary frames in each thread mode. The CPU presenter produced 31 images. Over 360 idle display opportunities the backend issued zero frame events and presented zero frames. The journey included cross-window clipboard data, input routing, overlapping panel IDs, drag success and cancellation, chrome changes and a surviving project. Before M8, the same journey took 22 submissions per mode. The settled snapshot remained byte-identical. [Replay](../../examples/desktop-workbench/src/replay/scenario.rs) |
| Native workbench | Both integrated release runs observed Harbor Notes display, brought Cedar Atlas forward through AppKit and confirmed Cedar's own ordinary frame with a positive Metal timestamp. Cedar opened a third window. Closing Harbor left the third window able to repaint. Dedicated mode used three window threads and shared mode used one. An earlier startup trace showed that AppKit could report only the front project as exposed. Initial siblings now cascade and are ordered together once the app becomes active. A window retains pending frame demand across occlusion and serves it when exposed. Each initial resize also had a zero-time callback. [Smoke driver](../../examples/desktop-workbench/src/native_smoke.rs) · [Initial window ordering](../../crates/oxiview-platform-macos/src/macos/startup_ordering.rs) |
| AppKit services | The release probe activated the same menu item ID in two key windows, read a private file/text drop, exercised title-bar regions and system controls, checked the sidebar material and drawable dimensions, round-tripped a private pasteboard, and canceled folder and multiple-file sheets on their respective parents. After the sheets closed, Quit delivered a close request to each window. Both deferred closing and continued serving commands. The probe rejected a stale outbound gesture. The successful outbound drag journey was exercised with the headless driver. A physical Finder drag is available in the [manual journey](../../examples/desktop-workbench/README.md). [AppKit probe](../../crates/oxiview-platform-macos/src/macos/m9_desktop_probe.rs) |
| Surface lifetime and failure paths | Tests cover stale handles, exclusive renderer leases, release after pending drawable work, Metal surface recreation, cleanup on initialization failure, and exit racing dynamic opens. [Surface tests](../../crates/oxiview-render-wgpu/src/surface/transaction_tests.rs) · [Window tests](../../crates/oxiview-app/tests/multi_window.rs) |
| Window-free measurements | The owner approved the first M9 recording on the M2 Pro. Menu activation measured 74.57 ns at recording and 74.75 ns in the first independent comparison. Two panel requests completed in 341.5 ns and 354.2 ns respectively. The integrated M8 and M9 build measured 77.18 ns and 340.8 ns. Both comparisons passed the 10% threshold. These workloads measure headless dispatch and replies. [Machine baseline](../../perf/baselines/macos-8a09e0b60732277a.json) |
| Pixel snapshot | The owner accepted the 900 × 650 CPU rendering of the workbench with its extended title bar, transparent sidebar, file names, text and image preview. [Accepted snapshot](../../examples/desktop-workbench/tests/snapshots/m9-workbench-extended-sidebar.png) · [Snapshot test](../../examples/desktop-workbench/src/snapshot.rs) |

After both images were accepted, the workbench and Motion Lab snapshot tests passed against the approved baselines. The M8 acceptance record gives the results of the joint workspace tests and local verification. [Joint verification](m8-interruptible-animation.md#acceptance-record) · [Snapshot conventions](../conventions/testing-snapshots.md)
