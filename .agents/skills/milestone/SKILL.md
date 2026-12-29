---
name: milestone
description: Use when planning, executing, or accepting an oxiview milestone, writing its plan or acceptance record, or updating the roadmap and performance history after a milestone.
---

# Milestones

The [roadmap](../../../docs/roadmap.md) lists milestones; each one gets exactly one plan in [docs/plans/](../../../docs/plans/), written when it starts. Every milestone delivers a runnable demo, tests, and metrics in `cargo xtask verify`, and carries no unfinished work into the next one. Use the [M9 plan](../../../docs/plans/m9-multiple-windows-and-desktop-services.md) as the shape reference.

## Plan

1. Read the roadmap row, the related ADRs it cites, and the previous plan's acceptance record and open follow-ups.
2. Create `docs/plans/m<N>-<english-short-name>.md` with these sections in order:
   - Opening paragraph naming the user-visible outcome and the demo application.
   - `## Delivery plan`: a `| Step | Implementation | Acceptance |` table; every step's acceptance is observable and names its test, replay, snapshot, or benchmark.
   - `## Execution model`: the thread, ownership, or data-flow diagram the steps depend on (Mermaid).
   - `## Backend coverage` when platform behavior is involved: `| Capability | macOS | Headless | Windows / Linux |`.
   - `## Verification`: window-free commands first, then native commands, stating that native commands need owner readiness.
   - `## Acceptance record`: leave empty until acceptance.
3. Record decisions that meet the ADR criteria through `adr-glossary` before implementing them; add new terms to the glossary.
4. Link the plan from the roadmap row. Done when the owner approves the plan; implement only steps the owner authorizes.

## Execute

- Work one delivery step at a time. Tickets for a step may live in `.scratch/` ([issue tracker](../../../docs/agents/issue-tracker.md)); promote anything durable into the plan, an ADR, or the glossary.
- Register new crates with `scaffold`, select checks with `verify`, and review with `review-checklist`. Parallel agents follow the [multi-agent protocol](../../../docs/conventions/ai-governance.md#multi-agent-protocol).
- Add window-free benchmarks as a numbered `cargo xtask bench --m<N>` scope; the first recording needs owner confirmation.

## Accept

1. Run the plan's window-free verification and `cargo xtask verify`. Announce each native run with its expected duration and wait for owner readiness; the confirmation hook prompts for these commands.
2. Show pending snapshots (`cargo xtask snapshot --review`) and benchmark comparisons; accept or record only after explicit owner confirmation.
3. Fill `## Acceptance record`: who signed off and when, then a `| Exercise | Observed result |` table with measured numbers and links to the tests, snapshots, and benchmark results that prove each row. Report pending or unmeasured items as open, never as passing.
4. Mark the roadmap row ✅ with a one-sentence summary and its ADRs, and update the milestone summary in `AGENTS.md`.
5. For a measurement campaign, follow the [performance history workflow](../../../docs/conventions/testing-performance.md) (`cargo xtask perf-report --start`, `--add`, `--check`), which refreshes both READMEs.
6. Record the [documentation and website impact](../../../docs/conventions/documentation.md#verification-and-handoff), including affected routes and any remaining differences.
7. Run a retrospective on friction during the milestone and land each lesson at the hardest layer: hook, `xtask` check, skill, then `AGENTS.md` ([AI governance](../../../docs/conventions/ai-governance.md#change-control)).

Done when `cargo xtask verify` passes, the acceptance record has no unsupported claims, and the roadmap, plan, and `AGENTS.md` agree.
