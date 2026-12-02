---
status: accepted
---

# Animate layout changes and shared layout IDs with FLIP

## Context

Inserting a sibling can move a retained node even when its own style stays the same. A tab indicator can move for a different reason. Selecting another tab unmounts one indicator and mounts a new node under another parent. Both interactions need the box the user last saw as the starting point for motion. A node-local origin cannot describe a move between parents.

## Decision

The window's retained tree owns the transition. A node opts in to automatic layout motion with a `MotionSpec`. A shared `layout_id` also lets a newly visible node receive a box from another node in the same window. A key on its own uses the default state-transition timing for the handoff. The destination can supply an explicit timed or spring spec.

Core records the previous box in logical window points (First) and lets Taffy compute the destination layout (Last). It translates the destination's top-left corner to the previous origin and scales by the ratios of their widths and heights (Invert). A box with a collapsed layout extent uses translation alone. Core samples the visual box at each predicted presentation timestamp and composes the corresponding affine with the existing node transform (Play). The final sample removes the inverse transform exactly. The first layout of a node with no predecessor establishes its starting box. [Retained motion and input geometry](0050-sample-motion-in-the-retained-tree.md)

Removing a shared node or hiding it with `Display::None` makes its last visual box available for a handoff through the next presentation frame. A newly visible node consumes that snapshot once. An already visible indicator keeps its own trajectory when a second visible instance carries the same key. If the source was moving, the snapshot freezes its scalar curves at the handoff time. Retargeting those curves preserves the sampled position and incoming velocity of each axis, including when a second tab change reverses direction. [Interruptible animation](0015-interruptible-animation.md)

Active FLIP curves request frames through `FrameDemand::style_animation` until they settle. Reduce Motion and disabled state transitions commit the destination immediately. Enabling either restriction during a transition clears its outstanding inverse transform on that turn.

## Consequences

Taffy establishes final sibling positions and line breaks on the layout change. Each subsequent FLIP sample updates the compositor without invalidating layout. This bounds the work of a long spring or repeated interruption and lets rendering and hit testing share the displayed transform. Children and glyphs scale with the subtree during a size transition. Interpolating layout sizes every frame could rewrap text or rearrange children continuously, at the cost of repeated measurement and layout across affected siblings. [Layout protocol](0009-layout-protocol-taffy-default.md)

A shared ID transfers geometry and motion across a short mounting gap. The destination paints its own content with its own clip ancestry. The outgoing node can release its resources immediately, and the snapshot expires before a later, unrelated use of the same key.
