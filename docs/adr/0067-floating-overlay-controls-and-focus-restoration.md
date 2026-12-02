---
status: accepted
---

# Share floating menu behavior and restore focus to the invoker

## Context

Opening a Select temporarily gives the keyboard to a list of options. Arrowing to an option must leave the application's value intact until confirmation. An action menu needs the same navigation and dismissal behavior, but a secondary click can invoke it over an unfocusable region while an editor elsewhere still owns focus. A Tooltip can describe any of these targets and must leave the keyboard and pointer available to the target. [Window overlay plane](0056-window-overlay-plane-and-modal-focus-stack.md)

## Decision

The four controls use the existing non-modal `OverlayLayer::Overlay` band. Select, DropdownMenu and Tooltip use `OverlayPlacement::Anchored` with a preferred `AnchorPlacement`. ContextMenu passes the secondary press position in logical window points to `OverlayPlacement::AtPoint`. Core measures the panel, flips it when the preferred side overflows, and clamps it to the padded viewport. Each control owns its floating surface. DropdownMenu mounts its panel beside the supplied trigger in a shared host so a text or image trigger keeps its leaf measurement. Removing the supplied trigger independently also retires the panel.

A shared menu implementation mounts a panel when it opens and removes it on dismissal. Enabled rows take real keyboard focus. Arrow navigation and typeahead move this focus, while the Select's bound `Signal<T>` determines its selected row, checkmark and trigger caption. Confirming writes the value or invokes the chosen command. Escape and outside press dismiss the menu without committing a pending choice. Tab dismisses it after focus moves to the next eligible control. Disabled items and separators occupy space and supply no navigation stops.

For an anchored menu, the trigger is an explicit focus return target. For a context menu, core captures the focus held when the menu opens. A secondary click therefore preserves the user's editing destination on close. Core validates the return target during teardown and recovers an eligible focus target if the invoker has gone away. [Focus recovery](0041-focus-recovery-in-tab-order.md)

Tooltip keeps a small hidden panel with the target for reuse on hover or keyboard focus. The text and optional shortcut keycap are passive throughout the panel. A passive placement anchor shares the target's bounds. This lets core dismiss the hint on a target press even when the target consumes the pointer event. Leaving the target or pressing Escape also hides it. The target keeps its own event handlers and focus policy, including when its keyboard target is a descendant.

Mounting a control installs the shared Linear Precision fallback with the overlay rules. Application theme declarations retain precedence. All four panels share the translucent surface, backdrop blur, one-point border and shadow stack. Each view sets its internal layout and hit participation. The renderer supplies the accessible opaque treatment when the window requests reduced transparency. [Linear Precision](../conventions/ui-design.md) · [Backdrop filtering](0064-layer-and-backdrop-gaussian-blur.md)

## Consequences

Menu opening allocates fresh row nodes. Closing releases their input state, actions and focus context together. Keeping every closed menu mounted would save construction on the next open and retain those resources throughout the trigger's lifetime. Tooltip accepts that standing cost for one small panel because crossing a target boundary can show the same hint repeatedly.

Moving focus among real rows gives keyboard routing, visible focus, and accessibility semantics a single current target. Keeping focus on the trigger would require a separate active-row cursor and explicit routing for every row action. Separating the selected value from focus also makes cancellation a simple dismissal, even after several navigation steps.
