---
status: accepted
---

# Distribution after the native Windows and Linux ports

Date: 2026-12-04

Partially supersedes [ADR-0018](0018-macos-first-headless-backend-hedge.md): macOS distribution no longer has to be complete before porting, and M13 is no longer limited to macOS. The rest of ADR-0018 still applies, including accessibility before the ports. [Roadmap](../roadmap.md)

[ADR-0078](0078-native-windows-installer.md) amends the order for Windows distribution tooling.

## Context

ADR-0018 scheduled M13 before M14 and M15. Packaging, signing, automatic updates and application lifecycle ([ADR-0017](0017-native-system-integration.md)) would therefore be designed for macOS alone, and each port would extend them later. The owner reordered the remaining roadmap as M10, M11, M12, design system completion, the M7 native scrolling follow-up, M14, M15, then M13.

The owner will not begin cross-platform work until the macOS version is polished and verified on the local machine. Signing and updates add no value to that local validation. No Windows or Linux machine is currently available for verification, so distribution work for those platforms cannot be validated before the ports exist.

## Decision

M13 runs after M15. It delivers packaging, signing, automatic updates and application lifecycle for macOS, Windows and Linux in one milestone. M14 and M15 deliver windowing, rendering, input, IME, desktop services and accessibility, and leave distribution to M13. Milestone numbers stay as they are because ADRs, plans and `TODO(Mxx)` markers already reference them.

## Considered Options

- **Keep M13 before the ports (ADR-0018).** Signed macOS builds and updates would arrive earlier. However, the distribution interface would follow a single platform's bundle, notarization and update model, and both ports would have to rework it.
- **Distribute each platform in its own port milestone.** Each port would be self-contained, but the packaging and update design would be split across three milestones.
- **One distribution milestone after both ports.** This option was chosen. The design accounts for all three packaging, signing and update models at once. The cost is that no platform has a signed, automatically updating release until after M15. The ports and the design system are validated with development builds.

## Consequences

- A 1.0 release depends on M13. Earlier previews ship as development builds on every platform.
- Application lifecycle hooks arrive with M13 for all three platforms together.
