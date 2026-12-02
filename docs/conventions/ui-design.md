# Linear Precision

Linear Precision is the required house style for the official desktop controls, official extension components and first-party application chrome. The same control must remain legible and operable in Light and Dark on macOS, Windows and Linux. Applications can use their own themes or build their own controls. The OS owns the appearance of system menus, file panels and title-bar controls. Game art, user documents and rendering calibration scenes keep their own content colors. [Design decision](../adr/0051-adopt-linear-precision.md)

## Color and surfaces

Use the role names below in Rust and native theme rules. A rule can refer to a role with `@role` in a theme declaring `palette = "linear"`. Resolve custom paint from the window's current palette. Refresh mounted controls, visible recycled cells, text, and open overlays when effective appearance changes. A user-selected Light or Dark appearance takes precedence over the system setting. [Native design tokens](../../crates/oxiview-style/src/linear.rs)

| Native role | Light | Dark | Use |
| --- | --- | --- | --- |
| `canvas` | `#F1F2F6` | `#08090B` | Window shell and navigation |
| `base` | `#F7F8FA` | `#0B0C0E` | Toolbar, footer and secondary panes |
| `elevated` | `#FFFFFF` | `#101114` | Inset workspace, input and card surfaces |
| `container` | `#E8EAF0` | `#191C22` | Hover, keycaps and segmented tracks |
| `container_high` | `#DFE1E8` | `#22252E` | Pressed surfaces |
| `border_subtle` | `#D9DCE5` | `#272A34` | Hairline borders and dividers |
| `border_strong` | `#8B90A0` | `#5F6575` | Hover borders and unchecked boxes |
| `text_primary` | `#121316` | `#F2F3F5` | Headings and body text |
| `text_secondary` | `#575B69` | `#9BA1AE` | Labels and metadata |
| `text_muted` | `#8B90A0` | `#5F6575` | Placeholders and supplementary information |
| `accent` | `#5E6AD2` | `#5E6AD2` | Primary action and selection indicator |
| `accent_hover` | `#4B56C0` | `#717CE0` | Primary-action hover emphasis |
| `accent_pressed` | `#3F49B0` | `#4C57BD` | Pressed fill for a primary action |
| `on_accent` | `#FFFFFF` | `#FFFFFF` | Label on a filled primary action |
| `accent_container` | `#E1E5FA` | `#262B47` | Selected list, sidebar or menu row |
| `focus_ring` | `#5E6AD2` | `#5E6AD2` | Keyboard focus |
| `error` | `#DC2626` | `#F87171` | Error outline and destructive action |
| `error_bg` | `#FEE2E2` | `#3B1519` | Error message surface |
| `warning_border` | `#D97706` | `#F59E0B` | Pending approval indicator |
| `warning_bg` | `#FEF7E6` | `#231B0E` | Approval or warning surface |
| `warning_text` | `#78350F` | `#FDE68A` | Warning label and explanation |
| `diff_add_bg` | `#ECFDF3` | `#0D231A` | Added line background |
| `diff_add_accent` | `#16A34A` | `#22C55E` | Addition bar or inline mark |
| `diff_add_text` | `#14532D` | `#86EFAC` | Added code and line number |
| `diff_del_bg` | `#FEF2F2` | `#261216` | Deleted line background |
| `diff_del_accent` | `#DC2626` | `#EF4444` | Deletion bar or strike |
| `diff_del_text` | `#7F1D1D` | `#FCA5A5` | Deleted code and line number |

Primary body text needs at least 12:1 contrast on its reading surface. Secondary text and primary button labels need at least 4.5:1. On the light selected-row fill, primary and secondary text measure 14.85:1 and 5.41:1 respectively. On dark primary-button hover, keep the accent fill beneath the white label and apply the lighter hover color to the border. White on the approved accent measures 4.70:1 and white on the dark hover swatch measures 3.71:1. The derived `accent_readable_hover` role selects the correct label backdrop in either appearance. On `accent_pressed`, the white label measures 7.52:1 in Light and 6.17:1 in Dark.

The derived theme token `@control_thumb` supplies the floating active thumb on a recessed track, including a horizontal Segmented control. Its Light value is `#FFFFFF` and its Dark value is `#22252E`.

Use a written status, icon or geometric mark alongside each status hue. Give diff lines a leading `+` or `−` and a 2-point bar. Pair warnings and errors with actionable text. Color alone cannot identify an action, a change or a selected item.

The default keyboard ring uses `focus_ring`. A theme that explicitly follows the user's platform accent can select `system_accent`. It falls back to the house focus color when a backend supplies no accent. An explicit increased-contrast palette takes precedence.

## Type and dimensions

All measurements below are logical desktop points. Resolve Inter first for interface text, then the native system sans, with PingFang SC, Noto Sans SC, Microsoft YaHei and Hiragino Sans GB as available Chinese fallbacks. Resolve JetBrains Mono first for code, followed by SF Mono, Cascadia Code, CJK fallback and the platform monospace family. Preserve grapheme clusters and the shared baseline in mixed-script runs. Use tabular figures for comparable numbers, timestamps, counters, shortcuts and line numbers. Inline code uses the small code role with 2 points of vertical and 4 points of horizontal padding.

| Role | Size / line height | Weight | Tracking | Use |
| --- | --- | --- | --- | --- |
| DisplayLg | 34 / 42 | 600 | −0.5 | Standalone overview |
| HeadlineLg | 20 / 28 | 600 | −0.3 | Page heading |
| HeadlineMd | 16 / 24 | 600 | −0.2 | Dialog or section heading |
| TitleSm | 13 / 18 | 600 | −0.1 | Pane and context-bar titles |
| BodyMd | 13 / 20 | 400 | 0 | Prose and input |
| BodySm | 12 / 18 | 400 | 0 | Supporting text and table cells |
| LabelLg | 13 / 18 | 500 | 0 | Buttons and menu commands |
| LabelSm | 12 / 16 | 500 | 0.1 | Form labels, badges and headers |
| CaptionXs | 11 / 16 | 500 | 0.15 | Status bars, sidebar group headings and compact badges |
| TabularSm | 12 / 16 | 500 | 0 | Interface counters, timestamps and line numbers in the sans stack with OpenType `tnum` |
| CodeMd | 12 / 20 | 400 | 0 | Diffs and command output |
| CodeSm | 12 / 16 | 500 | 0 | Compact code and the base style for keycaps |

Tracking is measured in logical points and scales with the user's text size. Adding a fallback family preserves both tracking and the tabular-figure request. The rasterizer applies stem darkening to small, dark monochrome outlines through partial-pixel coverage compensation. Its strength fades with physical size and ink luminance, preserving the shaped advance.

Use a theme declaration such as `text_weight = 600` for a selected label or an emphasized editor. The value is an integer in `1..=1000`. When a role or state leaves the weight unspecified, its underlying declaration applies, falling back to the text node's original weight.

Lay out on a 4-point grid. Common gaps are 4, 8, 12, 16, 24 and 32. A compact table, diff or sidebar uses rows of 28–32 with 4–6 vertical padding. Comfortable controls use heights of 32–36 and panels use 16–24 padding. Use a 20-point page margin or 24 inside a reading pane. Reserve space for text, indicators and keyboard focus at every supported display scale.

Use radii of 4 for small marks and keycaps, 6 for buttons, inputs and rows, 8 for cards, menus and command palettes, and 10 for dialogs. A larger standalone container may use 12. Pills and circular indicators use their geometric radius. The nested radius is `max(4, outer radius − padding)`. Draw normal borders at 1 point. Use rounded caps and joins on 1.5-point icon strokes, with 14-point button and status icons, 16-point field and navigation icons, and 20-point dialog icons.

## Layers and motion

| Layer | Order | Treatment |
| --- | --- | --- |
| Base | 0 | Separate workspace surfaces with tone and a hairline |
| Sticky | 10 | Give a fixed header a 1-point bottom divider |
| Overlay | 100 | Give menus a border and a shadow with 0 horizontal offset, 4 vertical, 16 blur and 8% black |
| Modal | 200 | Add a scrim, a border and a shadow with 0 horizontal offset, 16 vertical, 40 blur and 22% black |
| Toast | 300 | Show the notification above the application surfaces |

Use an 80 ms ease-out for hover, press and standalone focus color changes. During repeated arrow-key navigation in a collection or menu, move the visible focus immediately (0 ms). Move a Switch or Segmented thumb over 180 ms with EaseOut. On initial mount and with Reduce Motion enabled, place the thumb at the selected position immediately. A transient surface enters over 150 ms with `cubic-bezier(0.2, 0, 0, 1)`, opacity and scale from 0.98 to 1. Exit over 110 ms with `cubic-bezier(0.3, 0, 1, 1)`. Animate opacity, color and presentation transforms. Keep layout stable throughout the transition. With system Reduce Motion enabled, settle immediately or use an opacity-only fade of at most 60 ms. Suppress translations, scales and continuous ornamental motion.

For a floating thumb, use a 1-point border and a low-opacity shadow. A theme accepts a single inline shadow table or an ordered array. Offsets, blur and spread default to zero logical points and `inset` defaults to false. Outer shadows sit behind the background. Inset shadows sit above the background, clipped to the rounded padding box and below the border and content. The first declaration in each group paints on top. A positive inset `offset_y` exposes the top edge. Positive inset spread produces a ring on all sides. A state rule clears the entire stack with `box_shadow = "none"`.

```toml
[rules.thumb]
box_shadow = [
    { color = "#1213160D", offset_y = 1, blur = 2 },
    { color = "#FFFFFF12", offset_y = 1, inset = true },
]

[rules.row.focused]
box_shadow = { color = "@focus_ring", spread = 1.5, inset = true }
```

Use `background_gradient` for a directional change in surface tone. The gradient covers the rounded border box, above any solid background. Angles are clockwise from up, so 90 degrees runs left to right and 180 degrees runs top to bottom. Provide at least two stops with nondecreasing `at` values from 0 to 1. Stops and shadows accept hex straight-sRGB colors with optional alpha or a theme color token. Set `background_gradient = "none"` to clear the gradient while preserving the solid fill.

```toml
[rules.toolbar]
background_gradient = { angle = 180, stops = [{ at = 0, color = "@elevated" }, { at = 1, color = "@base" }] }

[rules.button.pressed]
scale = 0.98
```

Set `Style.transform_origin` or its local patch to `TransformOrigin::CENTER` for a centered press. The default origin is `TOP_LEFT`. A custom origin accepts finite logical points or fractions of the border-box width and height. The theme's finite nonnegative scale defaults to one. Scale and the subsequent local affine transform share the origin and leave layout dimensions stable.

## Interaction

Expose native accessibility roles, labels, values and supported actions on the retained control. Pointer and keyboard activation use the same Action. Keep ordinary Tab order, visible keyboard focus, concise verb-first action labels and platform-appropriate shortcut names. Opening a modal moves focus inside it, and closing it restores a valid invoker or the next eligible focus target.

Show the pointing hand across the full hit area of an enabled click target, including its label and padding. Use the I-beam throughout an editable field and the arrow over ordinary content. A pointer entering a control transitions directly to one hover background. Moving between its label, icon and padding preserves that state.

| State | Required treatment |
| --- | --- |
| Default | Semantic surface, foreground and 1-point subtle border |
| Hover | Raise the neutral surface to `container` and strengthen the border |
| Pressed | Use `container_high` on a neutral control and `accent_pressed` on a filled primary button. Apply a 0.98 presentation scale to either, subject to Reduce Motion |
| Selected | Mark vertical list and sidebar rows with `accent_container` and a 2-point left accent bar. On a horizontal Segmented track, use the outlined floating thumb described below |
| Keyboard focused | Draw a 2-point ring with a +2 offset on standalone controls or a −2 inset on rows |
| Disabled | Apply 0.50 opacity once to the entire control group. Preserve the enabled text and border roles inside that group. Switching its text to `text_muted` would attenuate it twice. Expose unavailable semantics and the unavailable cursor where supported, and exclude the control from focus and activation |
| Loading | Preserve the button width and visible label, expose busy state and block repeated activation. Center a 14-point spinner and the label together with a 6-point gap. Keep the arc stationary with Reduce Motion |
| Error | Use a 1-point error border, an error-colored ring when focused and an adjacent readable explanation |

Selection belongs to the model and focus belongs to the keyboard target. A selected item retains its fill and indicator while another item receives focus. When both states target the same item, paint both. A list or table must keep this distinction through navigation, sorting, filtering and row recycling.

During active IME composition, Enter confirms preedit and Escape cancels it. The enclosing form, menu and dialog must leave those keys to the editor. Use an accent underline of 2 points for active preedit and keep the candidate window attached to the insertion position. Preserve the editor's committed value until the platform commits the composition.

Configure a single-line or multiline field with `editable_text(...).editor_placeholder("Search")`, or update a mounted field with `UiTree::set_editor_placeholder`. A hint occupies one line at the viewport origin and uses the editor's font and the window's current `text_muted` color. Both committed input and nonempty IME preedit hide it. Clearing the field or cancelling preedit reveals it again. Supply the field's accessible label independently of the hint.

The standard `TextField` exposes the same behavior through `with_placeholder` and `set_placeholder`. Mount a passive shortcut with `with_trailing(|| keycap("⌘F"))` or a prefix with `with_leading`. Clicking either decoration or the surrounding padding focuses the editor. Use `TextField::node()` for editing, selection and IME operations.

## Component recipes

- **Segmented.** Use a 32-point track with an 8-point radius, a 1-point subtle border, 2-point padding and two equal grid columns. Center the 28-point options vertically. Mount one passive, absolutely positioned thumb behind both options. Its 6-point radius, subtle border and `@control_thumb` fill move together from one column to the other. Give it a 1-point downward shadow with 2-point blur at 8% ink in Light or 45% black in Dark. In Dark add a 1-point top inset highlight at 7% white. Each option has 12–14 points of horizontal padding. The 13-point label uses secondary text at weight 500 or primary text at weight 600 when selected.
- **Button.** Center a LabelLg on a 32-point elevated or accent face with 12 points of horizontal padding. Pressing scales the entire face around its center to 0.98 over 80–100 ms. Use a 1-point downward shadow with 2-point blur at 5% ink in Light or 35% black in Dark. In Dark add a 1-point top inset highlight at 5% white. Pressed and disabled buttons clear the shadow stack. Loading adds a leading circular indicator with a closed 28%-opacity track and a round-capped 90-degree arc, both 1.65 points wide. One turn takes 720 ms.
- **Switch and checkbox.** Make the full label row clickable. Use a 30 × 18 switch track with a 9-point radius and 1-point border. The off track uses `container_high` and `border_subtle`. The on track uses `accent` for both. Move a 12-point white thumb horizontally by 12 points. Its shadow is 20% black with 1-point downward offset and 2-point blur. The checkbox is 16 × 16 with a 4.5-point radius and a 14-point inner box. On its accent fill, stroke the two-segment check at 1.65 points with round caps and joins.
- **TextField.** Place a secondary LabelSm above a 36-point elevated shell with a 6-point radius, a 1-point border and 12 points of horizontal padding. Center the flexible editor and its inline decorations with a 6-point gap. A compact toolbar can set the shell height to 28 points. Give the editor the keyboard focus and draw its focus outline around the whole shell. In error, place a 15-point hollow exclamation icon at the far right. Use a 1.4-point ring and a 1.5-point round-capped exclamation stroke. Set a weight-500 error message 5 points below the shell and expose the message as an Alert. An auto-height field reserves room for the caption. A fixed-height toolbar needs clearance below the field to display it. A multiline note starts at 76 points.
- **FilterChip.** Use a 26-point face with a 6-point radius, 9-point horizontal padding, a 5-point gap and an 11.5-point weight-500 label. Off uses an elevated surface, a subtle border, secondary text and a 6-point category dot at 0.45 opacity. Selected uses a container surface, a strong border, primary text and the same dot at full opacity. Compact toolbars may use a 24-point height.
- **Keycap.** Use CodeSm at 11 points, weight 500, with a 14-point line. Add 1 point of vertical padding, 5 points of horizontal padding and a 1-point subtle border for an 18-point height. Use a 4-point radius, container fill and primary text. The hard bottom lip is a subtle border-colored shadow offset down 1 point with zero blur.
- **List and table.** Use compact density and a sticky LabelSm header where applicable. Use the selected fill and leading bar for the model selection and a separate inset focus ring on the keyboard target. Keep figures aligned during scrolling and sorting.
- **Command palette.** Use a 560-point modal constrained to the available window. Use an elevated surface, 8-point corners, a 44-point search row, a 16-point search icon and an Escape keycap. The list has a 4-point gutter, 2-point gaps and 34-point rows with 4-point corners and 8-point horizontal padding. Use semibold accent text for matches, a selection tint and an inset focus stroke on the active command.
- **Workbench and review content.** Place navigation on canvas, tools on base and the reading document on elevated. Use signed diff rows and explicit warning or approval labels. Keep document content legible when application appearance changes.

## Acceptance

Check both appearances on a mounted native tree and inspect real rendered controls at the display scales the example supports. Exercise the states that a control exposes, including combined focus and selection, keyboard activation and disabled input. For editable or animated controls, cover composition and Reduce Motion. A visual change goes through the normal human review of actual and difference images before updating its pixel baseline. [Snapshot workflow](testing-snapshots.md)

Run `cargo run -p widget-gallery` for the interactive reference or `cargo run -p widget-gallery -- --headless` for its keyboard and state replay. The workspace tests compare all 27 documented color pairs with the native palette and check shipped theme rules for semantic color references. [Widget Gallery](../../examples/widget-gallery/README.md)

The native design guide delivery plan covers the full standard and official extension libraries, with a component-by-component inventory of current support and target interactions. [Delivery plan](../plans/native-design-system-and-component-libraries.md) · [Component inventory](../plans/design-system-component-inventory.md)
