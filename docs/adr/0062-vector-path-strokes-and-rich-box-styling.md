---
status: accepted
---

# Stroke open vector paths and resolve box borders per edge

## Context

A Bézier fill implicitly closes each open contour. Using a filled outline for a check mark or an arc makes its author responsible for expanding curves, joining segments and constructing both end caps. The existing rectangle stroke already serves a different frequent case. The GPU can fuse a background and its uniform border into one analytic draw with shared edge coverage. [Scene and linear color](0012-scene-abstraction-wgpu-vello.md) · [GPU backend selection](0038-vello-gpu-and-glyph-atlas.md)

The layout engine accepts four physical border edges. A single width in the framework forces authors to emulate a one-sided border with a child, which also leaves the parent’s content origin, clip and scroll viewport inconsistent with the painted border.

## Decision

`oxiview-scene` owns `Primitive::StrokePath(BezierPath, StrokeStyle, Brush)`. Width is measured in local logical points. The miter limit is a dimensionless ratio. Open subpaths receive the requested end caps. An explicit close joins the last segment to the first. The Scene validates width, miter limit and brush on edits. Each renderer translates the owned cap and join values to its private stroker and skips zero-width strokes. Solid and gradient brushes share the path geometry.

Both the style and layout ports carry `border_width: Edges<f64>` in logical points. The retained tree projects the four resolved widths into layout and uses them to inset the padding box for clipping and scrolling. At a rounded corner, the larger adjacent width reduces the inner radius, clamped at zero. A theme can supply a uniform spacing value or individual edges. The pre-release API replaces the scalar field in one change. [Pre-release evolution](0053-multi-harness-conventions-and-prerelease-evolution.md)

The retained painter lowers border geometry to existing Scene operations. Equal widths retain the centered rectangle stroke and the GPU’s bordered-fill pairing. An asymmetric square border uses disjoint rectangle strips so translucent corners receive one coat. A rounded asymmetric border uses a single even-odd path with an outer contour and a reversed inner contour. The retained draw can replace its color while keeping the geometry and node identity.

## Box painting and local transforms

`Style.box_shadow` holds an ordered vector of `BoxShadow` values. Each shadow has a straight-sRGB color, logical offsets, a nonnegative blur radius, signed spread and an `inset` flag. The painter groups outer and inset shadows separately and paints each group back to front, keeping its first declaration on top. Outer shadows precede the rounded background. Inset shadows follow all background fills and precede the border and content. Clipping to the rounded padding box keeps the painted ring inside the visible inner boundary, even with asymmetric borders. A sharp inset uses an even-odd ring. A blurred inset uses five binomially weighted layers. These effects reserve no layout space. [Node shadows](0061-linear-precision-visual-and-typography-refinements.md)

Shadow transitions pair entries by index. A missing entry fades at the geometry of its visible counterpart. When the two entries have different `inset` flags, the sample switches between their complete declarations as the interpolated flag crosses the halfway point.

`Style.background_gradient` holds an optional style-owned `LinearGradient`. The angle follows the CSS clockwise convention with zero pointing up. The painter projects the border box onto that axis and centers the gradient line in the box. The style port validates at least two ordered stops in the inclusive unit interval. Equal positions form a hard edge. Color tokens resolve against the effective palette before the painter creates the Scene brush. A visible solid background supplies the base for translucent gradient stops. The solid and gradient draws share the same corner geometry and retain their place in the stacking order through paint-only edits. [Port ownership](0060-clean-architecture-invariants-and-pure-domain-gates.md)

`TransformOrigin` resolves each axis from logical points or a fraction of the node's border-box extent. Its default is the top-left corner. The uniform `scale` defaults to one. The compositor applies scale followed by the affine transform around the same anchor. Using the same placement for drawing and inverse hit testing keeps input aligned during motion. Zero scale collapses the presentation and yields no invertible hit region.

## Text appearance and empty editors

A theme rule can override paragraph and editor weight with an integer from 1 through 1000. The node retains the original font weight so that leaving an overriding role restores the original metrics. Weight changes invalidate text layout and painted glyphs.

An editor placeholder is a single line of presentation text at the editor viewport origin. It uses the editor's typography and the window palette's `text_muted` color. It is visible while the committed source and IME preedit are both empty. The editor continues to derive selection, editing offsets, accessibility value and platform input state from the editing model. For native IME placement it projects the caret and marked-range bounds through the same node and ancestor transforms as the painted glyphs.

## Consequences

Backend stroke expansion keeps curve quality and device transforms together. A scene with general paths uses the vector backend on GPU. Retaining a separate rectangle stroke preserves the analytic path for common controls and their existing pixel coverage. A CSS-like border object in each renderer would duplicate box layout and corner rules across CPU, GPU, clipping and hit testing. Keeping those rules in the retained tree gives each adapter one geometry to render.
