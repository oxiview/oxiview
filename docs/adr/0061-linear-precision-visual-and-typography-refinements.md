---
status: accepted
---

# Refine Linear Precision state colors, typography and node shadows

## Context

The light selection tint was difficult to distinguish from hover. Disabled controls could attenuate both their group and their label. Adding a font fallback could also silently change tracking and digit widths because the retained tree inferred shaping from an exact family string. At small physical sizes, partially covered dark glyph stems appeared pale on light surfaces after linear-light compositing. Keycaps and segmented thumbs needed shallow relief that could follow the control through state transitions. [House style](0051-adopt-linear-precision.md) · [Text stack](0010-pure-rust-text-stack.md)

## Decision

- Calibrate the light selection tint, add a pressed primary fill and supply a floating-thumb theme token in both appearances. Use a single disabled group opacity. Give vertical selection a left bar and horizontal segmented selection a closed thumb. The design specification owns the swatches, geometry and timings. [Linear Precision](../conventions/ui-design.md)
- Store logical tracking and the OpenType tabular-figure request in `TextStyle`. Type roles populate both values at creation, and text scaling scales tracking with font size. Fallback families can change independently. `CaptionXs` supports dense labels and `TabularSm` uses tabular figures in the interface sans stack.
- Implement stem darkening by compensating coverage on small, automatically rasterized monochrome outlines before coloring the glyph image. Weight the correction by straight ink luminance, foreground opacity and physical pixels per em. A monotone coverage curve preserves empty and fully covered pixels, glyph bearings and shaped advances. Light ink, color glyphs and large outlines keep their existing rendering. Compensating at raster time keeps both renderers on the same linear-light composition contract. [Scene and linear color](0012-scene-abstraction-wgpu-vello.md)
- Represent a node shadow as straight-sRGB color, signed offsets and spread, and nonnegative blur, all lengths in logical points. Paint it inside the node's compositing group before its background. Use one rounded fill for a hard lip and five nested, weighted fills for soft edges. Normalize alpha for source-over composition so the center reaches the declared opacity. A theme can inherit, set or explicitly clear the shadow, including in a state variant. [Local style precedence](0040-local-style-over-theme-states.md)

## Consequences

Adjusting coverage in the glyph cache avoids a global gamma change that would affect images and light-on-dark text. The selected font must supply `tnum` for the feature request to affect digit advances. Coverage changes can alter existing pixel fixtures and require visual review.

The fixed fill count bounds shadow work and reuses rounded-rectangle rendering on CPU and GPU. Both receive the same geometry and layer alphas. Edge antialiasing and final channel rounding depend on the rendering path. The fills approximate a blur, so a broad, high-opacity shadow can reveal individual bands. Exact keycap lips and low-opacity thumb shadows are its primary use. Shadows affect paint and presentation only, leaving layout and hit testing tied to the original border box. [Retained motion](0050-sample-motion-in-the-retained-tree.md)
