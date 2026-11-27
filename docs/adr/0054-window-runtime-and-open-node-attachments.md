---
status: accepted
---

# Window runtime, open node attachments, and retained-tree pipeline subdomains

## Context

`oxiview-core` had grown to about 30% of the framework by combining three different responsibilities. It owned the window turn and frame scheduling, which do not depend on a retained UI tree. It stored 22 hardcoded fields on every `Node`, including feature state used by only some nodes. It also had no open per-node state attachment for custom widgets, despite [ADR-0007](0007-single-arena-node-tree.md) requiring node types to stay openly extensible.

## Decision

1. Extract `Scheduler`, `FrameTiming`, `Application`, `Presenter`, `WindowRunOptions`, and `WindowTask` into `oxiview-window` (`context = "window-runtime"`). `oxiview-core` remains the retained UI engine. `oxiview-widgets` does not depend on window runners. A painted tree publishes frame demand back to the active window loop through an explicit `WindowFrameContext` and `WindowFrameSlot`.
2. Split node storage into a compact hot `Node` record, slot-indexed `SparseColumn<T>` columns for engine state, and open typed attachment storage (`NodeAttachments`). Callers use `UiTree::set_attachment`, `attachment`, `attachment_mut`, and `remove_attachment`, `View::attachment`, and the same operations on deferred `UiCommands`. Removal releases attachments in child-before-parent postorder with the node's other resources.
3. Organize `UiTree` around five pipeline subdomains: `arena` (`Arena`), `visual` (`VisualState`), `spatial` (`SpatialState`), `interaction` (`InteractionSystem`, including focus, armed activation, and keyboard state), and `commands` (`CommandBus`). Subdomain fields stay private to the UI engine so hot paths can borrow them independently without cloning.

## Considered Options

- **Move `View` into its own crate.** `keyed_for` plans focus loss atomically with the deferred mutation command queue. Giving that crate only a shallow `UiTree` facade would split one mount transaction across a dependency edge. Rejected.
- **Keep per-feature fields on `Node`.** Every node would reserve memory for editors, scroll viewports, theme consumers, and other optional state, and each new widget field would change `oxiview-core`. Rejected in favor of sparse columns and open attachments.
- **Leave scheduling inside `oxiview-core`.** The window turn would remain coupled to the retained tree, and widget crates would sit above a crate that also owns presenters and frame timing. Rejected.

## Consequences

- Window-loop types live in `oxiview-window`. Retained-tree code reaches the active loop only through `WindowFrameContext` and `WindowFrameSlot`.
- A `Node` keeps identity, topology, style, layout, and painting. Engine columns and typed attachments occupy slots only when a node uses them, and both are purged with the node.
- `UiTree` methods remain the public facade. Internal code borrows `arena`, `visual`, `spatial`, `interaction`, and `commands` directly so layout, paint, and input can still split borrows on the window thread.
