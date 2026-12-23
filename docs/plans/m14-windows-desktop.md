# M14 · Windows desktop

[Window Lab](../../examples/window-lab/README.md) runs a hosted `.oxi` screen using the default facade on Windows 10 and 11 x64. Its clock, worker notifications, editors and second window also run in a deterministic headless replay. This first increment targets `x86_64-pc-windows-msvc`. Full TSF integration and accessibility remain open for M14.

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| 1 | Register the Win32 adapter, isolate native dependencies and extend surface ownership under [ADR-0077](../adr/0077-win32-presentation-ownership.md). | The Windows workspace check passes. The [surface boundary tests](../../crates/oxiview-base/tests/surface_boundary.rs) exercise lease exclusivity, owner dispatch and invalidation. |
| 2 | Create Win32 windows and multiplex endpoint notifications, display requests and timed waits. Add top-down CPU bitmap presentation. | Run [endpoint tests](../../crates/oxiview-platform-windows/src/endpoint_tests.rs) and Window Lab with forced CPU. Resize, minimize and restore both windows. Close one during an outstanding operation. |
| 3 | Prefer hardware DX12, then hardware Vulkan, then software DX12 when enumerated. Recover lost surfaces and fall back to CPU on ordinary startup failure. | Run GPU tests, the native smoke and a device-loss exercise. Record adapter, refresh interval and actual submissions. Check for stale frames during live resize, including on RDP. |
| 4 | Route physical and logical keys, pointer capture, wheels and IMM32 through editor snapshots and ordered input turns. Resolve Windows font families. | Run [input tests](../../crates/oxiview-platform-windows/src/input/tests.rs), Windows text tests and Microsoft Pinyin checks in single-line, multiline and secure controls. |
| 5 | Deliver clipboard, panels, file drops, preferences and native title appearance. | Run the headless replay and exercise native services on both OS versions. Verify that cancellation, failure and window retirement preserve request identity. |

## Execution model

```mermaid
flowchart LR
  M[Win32 main thread] -->|Ordered events| E[Window endpoint]
  E --> W[Dedicated or shared window thread]
  W -->|Flush and resize acknowledgement| M
  W -->|Scene| G[wgpu FIFO swapchain]
  W -->|CPU bitmap| M
  M -->|Open or Save| S[Private dialog STA]
  S -->|Owned reply| E
  B[Background worker] -->|Coalesced wake| E
```

Window creation defers the first resize until the initialization or dispatch callback returns. Display predictions use DWM timing when it matches the active monitor and the monitor's refresh rate otherwise. A suspended window retains frame demand. Timed painting resumes at nonzero size. A pending wake remains deliverable without main-thread dispatch.

The HWND owner pumps synchronous system messages and services surface creation and GDI submissions during its bounded resize wait. The window thread acknowledges only after successful submission or suspension. An expired token cannot acknowledge a later size. An accepted close invalidates new leases and retires outstanding services before terminal delivery. Only the HWND owner destroys the window, after lease release and endpoint detach.

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Presentation | Metal | In-memory CPU | Windows GPU or GDI CPU. Linux native work remains in M15. |
| Timing | Display link | Virtual clock | Windows monitor clock with a 60 Hz estimate if unavailable |
| Text | AppKit | Injected editor events | Windows IMM32 and DirectWrite font discovery |
| Desktop | Full M9 services | Deterministic requests and replies | Windows plain text, single-file Open and Save, folders, multiple files, inbound file drops and cursors |
| Preferences | Native snapshots | Injected snapshots | Windows appearance, accent, contrast, motion and text scale when available |

Windows does not advertise PNG clipboard, text drops, drag source, menus, extended title bars, sidebar materials, independent underlays or native child views. The OS may decline immersive dark title bars on Windows 10. Explicit GPU requirements must succeed. GDI fallback applies before flip presentation starts. After a successful flip, failed GPU recovery reports an error.

## Verification

Start with window-free checks from the repository root.

```sh
cargo test -p oxiview-platform-windows
cargo run -p window-lab -- --headless
cargo check --locked --workspace --tests --target x86_64-pc-windows-msvc
cargo xtask verify
```

Native checks require owner readiness. On Windows 10 and 11 x64 build Window Lab in release mode. Record the OS build, driver, selected renderer, display refresh, scale and test outcomes. Check the same application on macOS. Run the [Window Lab exercise](../../examples/window-lab/README.md) with default selection and repeat on Windows from PowerShell with `$env:OXIVIEW_FORCE_CPU = "1"`. Clear that variable after the CPU run.

- Test 100%, 125%, 150% and 200% scale including mixed-monitor moves. Check caret and candidate geometry after scrolling, modal drag and DPI change.
- Confirm a composition once, undo once, cancel, switch fields mid-composition and check secure copy/cut protection. Include Chinese, emoji, Ctrl shortcuts and AltGr.
- Check multiple windows, wake bursts, one-second deadlines, blocked presentation past the resize timeout, late acknowledgements and zero idle frames in an untimed view.
- Test denied clipboard access, non-ASCII paths, two simultaneous file panels with identical IDs in separate windows and closing with a pending panel.
- Verify that theme changes and replacement of a watched file update a live window. Check WARP and Vulkan on systems exposing those adapters. Record missing cases explicitly.

### Windows Server validation on December 23, 2026

On an owner-authorized Windows Server 2025 x64 machine (build 26100, two virtual CPUs, 8 GiB RAM), Window Lab built with Rust 1.100.1 MSVC and passed its headless replay. The Windows adapter, text, application, example and integration suites passed 72 targeted tests. The local macOS `cargo xtask verify` gate also passed.

In a 96 DPI RDP session, the native CPU and DX12 WARP paths both displayed Chinese and supplementary-plane input delivered through WM_CHAR, handled six size changes, minimized, restored and closed. The shared window submitted its worker update within 20 ms on a native CPU repeat after fixing the host binding flush. Open, Save, folder and multiple-file dialogs canceled successfully. Closing the requesting window also retired a fifth open panel.

The two-window smoke exceeded the 12-second watchdog on two first runs with WARP. A repeat completed in 6.53 seconds on WARP and 2.24 seconds on the native CPU path. The WARP diagnostic run expired both 250 ms initial resize tokens and rejected late acknowledgements. These single runs measure submission, not scanout. Windows 10/11 client testing, physical GPUs, mixed DPI and interactive IME candidate positioning remain open. Registry snapshots follow the [release workflow](../conventions/git-workflow.md#registry-releases-and-tags).

## Acceptance record
