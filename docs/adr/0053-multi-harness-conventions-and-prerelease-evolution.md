---
status: accepted
---

# Agent conventions: Codex, Claude Code, and Gemini harness parity and pre-release evolution

Supersedes [ADR-0023](0023-agent-conventions-dual-harness.md).

## Context

Repository development now uses Gemini-based agents alongside Codex and Claude Code. Standalone Gemini tooling discovers project instructions through `GEMINI.md` and skills through `.agents/skills/`. Maintaining separate instruction copies risks drift across harnesses.

In addition, while the framework and its internal crates remain in pre-release development (`0.0.0`, `0.x.y`, or prerelease tags before `1.0.0`), retaining deprecated shims, compatibility wrappers, or migration notes slows architectural refactoring without protecting any published downstream commitment.

## Decision

- Keep `AGENTS.md` as the sole canonical source of repository engineering rules:
  - Codex reads `AGENTS.md` directly.
  - Claude Code reads `CLAUDE.md -> AGENTS.md` (relative symlink).
  - Gemini reads `GEMINI.md -> AGENTS.md` (relative symlink).
- Keep `.agents/skills/<name>/SKILL.md` as the sole canonical skill directory, discovered directly by Codex and Gemini and through `.claude/skills -> ../.agents/skills` by Claude Code. `cargo xtask verify` checks all three relative symlinks (`CLAUDE.md`, `GEMINI.md`, and `.claude/skills`).
- For every package carrying a non-official or pre-release version (`0.x.y`, including `0.0.0`, or any `-alpha`, `-beta`, `-rc`, or other prerelease identifier prior to `1.0.0`), allow direct breaking API and crate-boundary changes. Agents and maintainers delete superseded APIs and update all workspace call sites in the same change without compatibility shims, deprecation attributes, or migration guides. Compatibility retention and `cargo-semver-checks` apply starting at `1.0.0`. [API stability](../conventions/api-stability.md)

## Considered Options

- **Separate `GEMINI.md` copy**: works without symlinks, but splits the source of truth across files.
- **Symlink `GEMINI.md -> AGENTS.md` and verify in `xtask`**: preserves zero-duplication parity across Codex, Claude Code, and Gemini; harnesses that scan both `GEMINI.md` and `AGENTS.md` deduplicate by canonical path.
- **Require deprecation shims before `1.0.0`**: adds dead code and shallow pass-through wrappers during active architecture refinement; rejected.

## Consequences

- Editing `AGENTS.md` updates Codex, Claude Code, and Gemini simultaneously, and `cargo xtask verify` fails if `CLAUDE.md` or `GEMINI.md` is missing, copied, absolute, or dangling.
- Pre-1.0 refactors replace interfaces cleanly at every workspace call site instead of accumulating transitional adapters.
