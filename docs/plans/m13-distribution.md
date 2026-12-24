# M13 distribution

A developer can package Window Lab on Windows x64, distribute a single offline installer and service the application without a Rust toolchain on the destination. [ADR-0078](../adr/0078-native-windows-installer.md) brings the Windows work forward. The rest of M13 remains open.

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| P0 | Independent CPU setup build | Check the target dependency tree and PE imports for GPU and runtime dependencies. |
| P1 | Declarative resources, ZIP and CLI | Run bundler tests for directory boundaries, collisions and portable round trips. |
| P2 | Authenticated release manifest and executable envelope | Reject changed signatures, archives, helper bytes and out-of-bounds certificate directories. |
| P3 | Per-user staging, launcher and registration | Install Window Lab and inspect both shortcut targets and the uninstall registration. |
| P4 | Upgrade, rollback and recovery | Interrupt transactions at each recorded boundary and reopen the installation. |
| P5 | Repair and uninstall | Replace missing files from the original verified package and preserve unowned files. |
| P6 | Localized interactive template and silent execution | Replay both locales and verify cancellation before the switch barrier. |
| P7 | Release signing | Verify the independent input digest, payload signature and final Windows signature. |
| P8 | HTTPS update and machine scope | Check origin policy, identity, rollback ordering and elevation boundaries. Exercise both scopes separately. |
| P9 | MSI and MSIX | Inspect native tables, block hashes and package manifests. Deploy and remove each signed format on a clean client. |

## Execution model

```mermaid
flowchart LR
    Config --> Bundler
    Bundler --> ZIP
    Bundler --> MSI
    Bundler --> MSIX
    Bundler --> Setup
    Setup --> UI[Window thread]
    UI --> Worker
    Setup --> Silent
    Silent --> Verify
    Worker --> Verify
    Maintenance --> Verify
    Verify --> Guard[Installation lock]
    Guard --> Journal
    Journal --> Switch
    Switch --> Integration
    Integration --> Commit
    Worker -->|WindowWaker| UI
```

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Packaging | Prebuilt Windows inputs | In-memory fixtures | Windows x64 export on both hosts |
| Setup UI | Template preview | Bilingual replay | Native Windows CPU rendering. No Linux installation. |
| OS deployment | Out of scope | Simulated integration and failures | Windows shell, registry, WinHTTP and UAC. Linux deferred. |

## Verification

Run `cargo xtask verify`, `cargo run -p oxiview-bundler -- installer test` and the dependency checks in the [packaging guide](../../crates/oxiview-bundler/README.md). Verify the CLI against prebuilt release inputs and keep signing material outside the project.

Native previews and Window Lab smoke runs require prior owner readiness. Use a disposable test product in each scope. Verify registration, launch, upgrade, rejected downgrade, rollback, damage detection, source repair and uninstall. Check an unrelated file survives. Repeat under a standard Windows 10/11 user, offline, with a held file and after a forced interruption. A Server RDP run gives additional compatibility evidence. Compare template, compressed payload and final sizes, launch latency, peak memory and install duration before proposing a baseline.

## Acceptance record
