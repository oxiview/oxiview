# Issue tracker: local Markdown

oxiview has no remote issue tracker. Global engineering skills (`to-spec`, `to-tickets`, `triage`, `wayfinder`, `code-review`, `implement-spec`) read and write work items through the conventions below.

## Durable plans versus working tickets

- **Milestone plans are the durable specs.** Each milestone has exactly one plan in [docs/plans/](../plans/), listed in the [roadmap](../roadmap.md). Author and accept plans with the `milestone` skill; never create a parallel spec for a milestone that already has a plan.
- **Working tickets are local and untracked.** Feature specs, ticket breakdowns, and wayfinder maps live under `.scratch/<feature-slug>/`, which `.gitignore` excludes. Promote anything that must survive the session into the milestone plan, an ADR, or the glossary before closing the work.

## Conventions

- One feature per directory: `.scratch/<feature-slug>/`; the spec is `.scratch/<feature-slug>/spec.md`.
- Tickets are one file each at `.scratch/<feature-slug>/issues/<NN>-<slug>.md`, numbered from `01`.
- Record triage state as a `Status:` line near the top (role strings in [triage-labels.md](triage-labels.md)) and blocking edges as a `Blocked by: NN, NN` line.
- Append conversation history under a `## Comments` heading at the bottom of the file.
- Name the authorized milestone step in every spec and ticket; work outside the current milestone step is out of scope.

## When a skill says "publish to the issue tracker"

Create a file under `.scratch/<feature-slug>/`. When the work belongs to a milestone, also link the ticket from the milestone plan's delivery step only after the owner accepts it.

## When a skill says "fetch the relevant ticket"

Read the referenced `.scratch/` file. When the user names a milestone or step (for example "M10 step 2"), read that step in the milestone plan instead.

## Wayfinding operations

- **Map**: `.scratch/<effort>/map.md` with Notes, Decisions-so-far, and Fog sections.
- **Child ticket**: `.scratch/<effort>/issues/NN-<slug>.md` with a `Type:` line (`research`, `prototype`, `grilling`, or `task`) and a `Status:` line (`claimed` or `resolved`).
- **Frontier**: open, unblocked, unclaimed files; lowest number first. **Claim** by setting `Status: claimed` before any work. **Resolve** by appending `## Answer`, setting `Status: resolved`, and adding a pointer to the map's Decisions-so-far.
