---
status: accepted
---

# Independent Rust installer for Windows desktop applications

This amends the sequencing in [ADR-0069](0069-distribution-after-native-ports.md). The owner requested the Windows installer before the remaining native ports. The other distribution deliverables stay in M13. [ADR-0017](0017-native-system-integration.md) keeps this tooling outside the UI runtime.

## Decision

Build the CLI, interactive setup and maintenance executable independently from application code. The Windows setup application uses the CPU renderer even on machines with DX12, avoiding WARP startup penalties measured on Windows Server. A shared format and policy crate validates a signed manifest and bounded payload. The Windows installer adapter alone calls the shell, registry and filesystem APIs needed to install software. Its native operations are isolated from the windowing adapter.

Start with per-user installations. Use a fixed user programs root, stable launcher, immutable version directories, recorded ownership and a recoverable switch. A worker sends progress to a retained window. Silent installs run the same transaction without initializing the UI. Keep package signing keys out of the binaries. The public key is pinned at build time, while Windows publisher trust requires signing the final executable separately.

## Consequences

An EXE can carry a branded offline experience without redistributing a third-party installation engine. We own interruption recovery and must test every mutation boundary. MSI and MSIX will retain their own installation identities and servicing rules. Running their transactions through this EXE's receipt model would give two owners permission to remove the same files.

## Deployment boundaries

The owner also requested machine installation, online delivery and both Windows package formats. Machine scope requires a signed manifest and a separate protected destination. The interactive process can request elevation for a narrow operation. The elevated process derives its destinations and entry point independently. Silent commands never prompt for credentials. Updates are explicitly requested HTTPS downloads of signed per-user packages. The installed verifier opens each download as data, checks its own pinned key, and rechecks the active receipt after network I/O. It never launches the downloaded setup image.

MSI uses native tables and Windows Installer servicing. MSIX is a full-trust desktop package serviced by the package manager. They have separate identities and deployment locations. The portable archive has no installation owner. There is no conversion of receipts between engines. This preserves standard enterprise deployment behavior at the cost of maintaining separate version mappings and testing each backend.
