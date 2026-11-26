---
status: accepted
---

# Adopt Linear Precision for official native UI

The Markdown editor, Snake settings and the log viewer introduced local color palettes while exercising different framework capabilities. An application combining their controls inherited different colors, density and focus indicators. Shared theme parsing alone could not give their custom text and painted collection rows a consistent appearance.

Linear Precision defines one light and dark house style for the official base controls, optional extensions and first-party application chrome. The styling crate owns the semantic palette, type roles and metrics. The retained tree resolves the window's effective appearance. Widget defaults and custom-drawn application chrome consume these roles. Selection and keyboard focus have independent geometry so both survive translation to grayscale. [UI design principles](../conventions/ui-design.md)

Independent per-component palettes made it cheap to tune a single example, but made appearance changes and cross-component keyboard navigation harder to verify. Drawing separate platform skins would also give the three desktops different state cues. Native system-owned panels and window controls retain their platform behavior. Application authors can select individual components, replace the theme or build their own UI. Explicit local style precedence continues to apply. [Typed styles](0008-typed-style-with-css-vocabulary.md) · [Local overrides](0040-local-style-over-theme-states.md)

Changing an official role now affects every consumer. Review both appearances, keyboard behavior and affected native pixel fixtures together before accepting the change. [Snapshot conventions](../conventions/testing-snapshots.md)
