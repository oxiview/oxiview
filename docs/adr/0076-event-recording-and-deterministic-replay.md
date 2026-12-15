---
status: accepted
---

# Versioned event recording and deterministic headless replay

Date: 2026-12-15

Implements the event recording and deterministic replay capability in [ADR-0016](0016-devtools-in-framework.md) using the headless platform backend ([ADR-0018](0018-macos-first-headless-backend-hedge.md)).

## Context

Reproducing UI bugs across native and headless runs requires capturing user input and window lifecycle events with their monotonic timestamps and replaying them deterministically without ambient system clocks. `WindowEvent` is `#[non_exhaustive]` and contains platform types that must not leak directly into a long-lived serialized format.

## Decision

- Define a versioned JSON recording schema (`format_version: 1`, file suffix `.oxirec.json`) in `oxiview-devtools::recording`.
- Store per-window metadata (`WindowId`, initial physical size, scale factor, initial `SystemPreferences`) and an ordered list of timestamped events in microseconds on the backend monotonic clock, using a framework-owned `RecordedEvent` mirror of `WindowEvent`.
- Cover pointer motion, pointer buttons, pointer leave/interruption, wheel, continuous scroll, key transitions, text input and IME composition, activation, visibility, system preferences, resize, edit actions, clipboard and file-panel replies, and user close requests.
- Map any unmapped `WindowEvent` variant to `RecordedEvent::Unsupported { kind }` and count occurrences. Replay refuses recordings containing unsupported events unless `allow_partial` is explicitly enabled.
- Capture events at `ManagedWindow::observe` when recording is enabled via run options or Inspector commands.
- Replay recordings headlessly via `oxiview_app::replay_headless` (behind `oxiview-app/devtools`), driving `HeadlessControl` with `advance_to` and event injection, and returning a `ReplayReport` with `events_applied`, `unsupported`, `frames`, and per-window final Scene digests.
- **Determinism contract:** Replaying the same recording twice against the same application factory produces identical per-window final Scene digests, matching the live headless session that produced the recording. A replay seek starts a new run.

## Considered Options

- **Derive `serde::Serialize`/`Deserialize` directly on `oxiview_platform::WindowEvent`.** Rejected because `WindowEvent` is `#[non_exhaustive]` and couples the wire format to internal platform enum layouts.
- **Binary recording format.** Rejected in favor of versioned JSON so recordings are diffable, inspectable, and easy to attach to bug reports.
- **Versioned JSON with an owned `RecordedEvent` mirror.** Chosen. Decouples serialization from `WindowEvent` evolution and surfaces unsupported variants explicitly.

## Consequences

- Adding new `WindowEvent` variants in later milestones will not break compilation of the recorder; unmapped variants degrade cleanly to `Unsupported` until mapped.
- Recordings capture only events observed through `ManagedWindow`; application-specific background randomness or external I/O must still use injected `Rng` and `Scheduler` services ([ADR-0016](0016-devtools-in-framework.md)) for bit-identical replay.
