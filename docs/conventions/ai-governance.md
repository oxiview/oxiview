# AI governance

How coding agents (Antigravity, Claude Code, Codex) are configured and constrained in this repository. [AGENTS.md](../../AGENTS.md) holds the rules every session loads; this document explains the system behind them. Harness parity is recorded in [ADR-0053](../adr/0053-multi-harness-conventions-and-prerelease-evolution.md).

## Sources of truth

| Concern | Single source | Harness view |
| --- | --- | --- |
| Session rules | `AGENTS.md` | `CLAUDE.md` and `GEMINI.md` are relative symlinks |
| Repository skills | `.agents/skills/<name>/SKILL.md` | `.claude/skills` is a relative symlink; Codex and Antigravity read `.agents/skills/` |
| Judgment rules | Section 1 of the [Rust](style-guide.md) and [.oxi](oxi-style-guide.md) style guides (`RO-*` identifiers) | The review checklist cites identifiers only |
| Confirmation gates | [confirm_gates.py](../../.agents/hooks/confirm_gates.py) | `.agents/hooks.json`, `.claude/settings.json`, `.codex/hooks.json` |
| Global skill adapters | [docs/agents/](../agents/standards.md) | Read by global `code-review`, `to-spec`, `to-tickets`, `triage`, `wayfinder` |

`cargo xtask verify` (internal `docs` check) fails when a symlink is copied or dangling, a skill's frontmatter leaves the supported subset, the checklist misses or invents an `RO-*` identifier, or a harness file stops wiring the confirmation hook.

## Precedence

When instructions overlap, the higher layer wins:

1. Harness hooks (global `~/.agents/hooks/` and the repository confirmation hook).
2. Repository gates: `cargo xtask verify` and its checks.
3. `AGENTS.md`.
4. Repository skills.
5. Global model-invoked skills.
6. Global manual skills.
7. Harness defaults.

Overlap must also be stated where routing happens: a repository skill that replaces a global one says so in its `description`, because agents choose skills from descriptions before they read `AGENTS.md` closely.

## Skills

- Repository skills are model-invoked, at most six, and start their description with "Use when". They hold procedures; rules stay in conventions and are linked, not restated.
- Add a repository skill only for a recurring procedure that a global skill cannot carry, and only after checking that a hook or `xtask` check cannot enforce it instead.
- Global skills that conflict with repository conventions are listed in the [skill index](../../AGENTS.md#skill-index) with the replacement.

## Confirmation gates

`AGENTS.md` requires owner confirmation before snapshot acceptance, performance baseline recording, full benchmark runs, and commands that open native windows. The repository PreToolUse hook enforces this:

| Harness | Behavior on a gated command |
| --- | --- |
| Antigravity | `force_ask`: always prompts, ignoring cached grants. Every other command receives an explicit `allow`, because Antigravity treats an empty response as a denial. |
| Claude Code | `permissionDecision: ask`: interactive prompt. |
| Codex | Blocks with exit code 2. After the owner confirms in chat, rerun with `OXIVIEW_CONFIRMED=1 <command>`. Codex runs project hooks only for trusted projects; review new hooks with `/hooks`. |

Window-free commands pass through: numbered `bench --m2` through `--m9` scopes without `--record`, ordinary `verify`, and example runs with `--headless`, `--render`, or `--help`. The example list comes from `examples/` at run time. Run `python3 .agents/hooks/confirm_gates.py --self-test` after changing the gate rules.

## Multi-agent protocol

- **One writer per working tree.** Parallel writers use separate `git worktree` checkouts. Each worktree has its own `target/`, so `target/xtask/report.json` and check logs never collide; `xtask` always writes them relative to the worktree root.
- **Build cache trade-off.** A shared `CARGO_TARGET_DIR` saves compilation but serializes concurrent builds on Cargo's lock. Use it only for agents that build one at a time.
- **Scoped checks for subagents.** Subagents run the narrowest checks that cover their change (`cargo xtask style -p <crate>`, `cargo test -p <crate>`, `cargo xtask fmt --check`) and report commands and exit codes. Each `xtask` invocation overwrites `target/xtask/report.json`; copy any report needed as evidence before the next run.
- **The coordinator verifies and commits.** Only the coordinator runs the full `cargo xtask verify`, aggregates results, and commits ([Git workflow](git-workflow.md)). Native measurements stay with the coordinator because they need owner readiness.
- **Coordinate shared numbering.** Reserve ADR numbers and new crate names with the coordinator before parallel work starts.
- **Untracked work items.** Tickets and maps live under `.scratch/` ([issue tracker](../agents/issue-tracker.md)); durable outcomes move into plans, ADRs, or the glossary.

## Change control

Land each lesson from a retrospective at the hardest layer that can hold it:

1. A hook for dangerous or human-gated commands.
2. An `xtask` check or test for structural rules.
3. A skill for procedures.
4. `AGENTS.md`, the glossary, or an ADR for cross-cutting invariants.

Before adding a rule, check whether the model already does it by default, whether a command can reveal it on demand, and whether an older rule it supersedes should be deleted. Changes to how agents are configured that are hard to reverse, surprising without context, and carry real trade-offs need an ADR.

## Health checks

- Repository: `cargo xtask verify`.
- Global skills on the owner's machine: `python3 ~/.agents/skills/skill-doctor/scripts/doctor.py --check`, which also checks that skills marked manual for Claude are explicit-only for Codex and that every skill has recorded provenance.
