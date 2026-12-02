# Domain docs

oxiview is a single-context repository for domain documentation.

## Before exploring, read these

- [GLOSSARY.md](../../GLOSSARY.md) for canonical terms and the `_Avoid_` vocabulary.
- [docs/adr/](../adr/README.md) entries that touch the area in scope.
- [docs/architecture.md](../architecture.md) for bounded contexts and crate roles.

## Changing the model

Use the repository `adr-glossary` skill, not the global `domain-modeling` skill, to add terms or write and supersede ADRs. It carries the numbering, index, status, and verification rules this repository enforces.

## Use the glossary's vocabulary

Name domain concepts in specs, tickets, tests, and review findings with glossary terms. When output contradicts an accepted ADR, say so explicitly and name the ADR instead of silently overriding it.
