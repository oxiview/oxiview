---
status: accepted
---

# Match orthogonal state selectors and propagate ancestor interaction

## Context

A selected tab can also have keyboard focus. A field can be invalid before it receives focus. Encoding these combinations as widget types makes a control switch theme roles as its value changes and duplicates information already held in its semantics. Containers also need to respond to focus in an editor and reveal actions anywhere in a hovered row. [Typed node semantics](0057-typed-semantics-reactive-controls-and-scroll-area.md)

## Decision

Keep the widget type stable. Each dot-separated state in a version 1 theme rule adds a required condition. For example, `[rules.field.invalid.focused]` contributes its declarations when both states are active. `focus-within` and `group-hovered` are aliases for `focus_within` and `group_hovered`. The compiler normalizes state order and reports repeated states or duplicate declarations for the same normalized selector.

Within each widget rule, merge matching declarations property by property in increasing order of specificity. Apply selectors requiring `disabled` after all other selectors. Within either group, a larger number of required states wins. For equal counts, the highest-priority state present in only one selector breaks the tie. The state order from lowest to highest is `group_hovered`, `focus_within`, `checked`, `selected`, `invalid`, `hovered`, `focused`, `pressed`, `disabled`. This also orders local single-state patches. Explicit local properties retain their precedence over theme properties. [Local style precedence](0040-local-style-over-theme-states.md)

Derive `checked`, `selected`, and `invalid` from the node's semantic metadata. Both checked and mixed match `checked`, while `selected` matches explicit selection. Direct setters and queued semantic replacements publish changes through the same interaction state used by themes and reactive subscribers.

Logical focus belongs to one node. That node and each of its retained ancestors match `focus_within`, including after a subtree move that preserves focus. A focus transfer walks the old and new ancestor paths and publishes the change in path membership. Shared ancestors keep their state. The existing `focused` selector still represents keyboard-visible focus in an active window. A focus ring explicitly declared by a matching `focus_within` selector can decorate the container.

A node marked as an interaction group supplies its effective hover state to its strict descendants. The nearest marked ancestor owns the state. A nested group can consume its parent's hover while its own hover controls its children. Propagation follows the retained hover path, including its pointer-capture behavior. [Pointer capture and hover](0028-pointer-capture-ownership-and-lifecycle.md)

## Consequences

Focus membership and its change set take space proportional to the depth of the tree and require no subtree search on focus transfer. Group hover can affect siblings of the hit target, so entering or leaving a group can require visiting its descendants up to the next marked groups. These two relationships cover common controls while keeping theme compilation independent of tree traversal.
