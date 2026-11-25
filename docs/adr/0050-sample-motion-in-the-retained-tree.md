---
status: accepted
---

# Sample motion in the retained tree and share presentation geometry with input

The same window can render through the CPU presenter during a replay and through Metal on the desktop. A moving control must respond to input at its displayed position in both cases. The renderer may still hold the previous Scene when the window samples the next frame. [Animation contract](0015-interruptible-animation.md) · [Frame scheduling](0004-frame-scheduling.md)

The styling port evaluates a spring or a timed curve at a supplied timestamp. Retargeting a live motion samples its current position and velocity. Gesture release starts from the last measured drag velocity. A fresh timed motion follows its named easing curve. An interrupted timed motion corrects the starting slope to match its incoming velocity and still reaches the destination at the scheduled time. These choices make results reproducible at a given predicted presentation time across display refresh rates. [Motion implementation](../../crates/oxiview-style/src/motion.rs)

Core owns the resolved style target and the transient samples that lead to it. A local transform acts about the node's logical border-box origin. An opacity applies to a node and its descendants as a group. An explicit application override takes precedence over an animated sample. Clearing it reveals the current sampled or settled style. Hit testing follows the displayed transforms and clips in tree order. A singular transform excludes its subtree from geometric hit testing. [Retained composition](../../crates/oxiview-core/src/ui/composition.rs)

Core updates retained transform and opacity nodes without running layout or reissuing content paint for each sample. Persistent Scene storage allows an earlier snapshot to remain in flight while sharing unaffected nodes. A change to stacking-context membership may also require adjusting draw order and clip ancestry. Both the CPU and GPU presenters consume that same Scene. Giving the animation exclusively to a native layer would require separate headless and hit-test implementations. Rebuilding a subtree at each sample would also repeat its custom draw and text work. The M10 layer and external-content APIs remain a separate decision. [Retained Scene](../../crates/oxiview-scene/src/lib.rs) · [External content](0013-external-content-compositing.md)
