---
status: accepted
---

# Paint radial and sweep gradients and blend retained subtrees

## Context

A spotlight needs two circles to describe its falloff when the focal point moves away from the center. A color wheel needs an angular interval and a seam. Both paints must follow the geometry through placement, clipping and display scaling. An overlay also needs access to the pixels behind its entire subtree so that overlapping children blend with the backdrop only once. [Scene and linear color](0012-scene-abstraction-wgpu-vello.md) · [Retained composition](0050-sample-motion-in-the-retained-tree.md)

## Decision

`BackgroundGradient` in the style port and `Brush` in the Scene each describe linear, two-circle radial and sweep geometry. Style centers are offsets in logical points from the top left of the border box. The retained painter resolves these into the primitive's local coordinate space. Radii are finite, nonnegative logical distances. Identical circles sample position zero, using the last stop there when several coincide. Sweep angles are finite radians clockwise from positive x in y-down coordinates, with the end strictly greater than the start. A full turn covers the circle. A partial sweep holds its last color through the rest of the turn. Both adapters rotate the seam to the requested start direction.

Version 1 theme files select the geometry with `background_gradient.kind`. Omitting `kind` retains the existing linear `angle` in degrees clockwise from up. Radial declarations supply `start_center`, `start_radius`, `end_center` and `end_radius`. Sweep declarations supply `center`, `start_angle` and `end_angle`. Centers are `[x, y]` pairs. All three accept at least two ordered stops in the unit interval, including repeated positions. Stops resolve their palette colors before painting. [Box backgrounds](0062-vector-path-strokes-and-rich-box-styling.md)

The `blend_mode` property belongs to the node and establishes a stacking context when its value differs from `normal`. Core projects the resolved style into the existing Scene composite alongside its transform and opacity. Renderers consume `EncodedScene::operations()`, where one `BeginLayer { opacity, blend_mode }` and its matching `EndLayer` enclose the subtree. This retains the same Scene node across changes to the blend mode. Glyph audits and other structural readers see the same opacity boundaries through `nodes`, including zero-opacity blend groups. The encoding stores only non-normal modes alongside their opening positions. Normal blending at unit opacity needs no layer.

The adapters evaluate Multiply, Screen, Overlay, Darken and Lighten in linear light with source-over composition. PlusLighter uses Peniko's `Compose::PlusLighter` with normal mixing. It adds the premultiplied source and backdrop, saturating each color channel and the alpha at one. The group's opacity scales the premultiplied source before composition. A saturated color addition alone would give the wrong alpha over a translucent backdrop.

## Consequences

Scenes with radial or sweep paint or a blend boundary use the GPU vector renderer. Keeping the whole frame in painter order gives a blend group access to earlier draws, including a full-window background. Eligible solid and linear-gradient scenes retain the analytic GPU path. This avoids a second two-circle solver and an independent set of blend equations in the analytic shader. Offscreen CPU and GPU tests sample known colors, angular directions and alpha values through both adapters. [GPU backend selection](0038-vello-gpu-and-glyph-atlas.md)
