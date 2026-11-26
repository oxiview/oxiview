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
| `text_muted` | `#8B90A0` | `#5F6575` | Placeholders, disabled text and inactive line numbers |
| `accent` | `#5E6AD2` | `#5E6AD2` | Primary action and selection indicator |
| `accent_hover` | `#4B56C0` | `#717CE0` | Primary-action hover emphasis |
| `on_accent` | `#FFFFFF` | `#FFFFFF` | Label on a filled primary action |
| `accent_container` | `#E5E7F0` | `#262B47` | Selected row, segment or menu item |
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

Primary body text needs at least 12:1 contrast on its reading surface. Secondary text and primary button labels need at least 4.5:1. Reserve muted text for supplementary or unavailable information. On dark primary-button hover, keep the accent fill beneath the white label and apply the lighter hover color to the border. White on the approved accent measures 4.70:1 and white on the dark hover swatch measures 3.71:1. The derived `accent_readable_hover` role selects the correct label backdrop in either appearance.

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
| CodeMd | 12 / 20 | 400 | 0 | Diffs and command output |
| CodeSm | 12 / 16 | 500 | 0 | Keycaps, timestamps and line numbers |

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

Use an 80 ms ease-out for hover, press and focus color changes. A transient surface enters over 150 ms with `cubic-bezier(0.2, 0, 0, 1)`, opacity and scale from 0.98 to 1. Exit over 110 ms with `cubic-bezier(0.3, 0, 1, 1)`. Animate opacity, color and presentation transforms. Keep layout stable throughout the transition. With system Reduce Motion enabled, settle immediately or use an opacity-only fade of at most 60 ms. Suppress translations, scales and continuous ornamental motion.

## Interaction

Expose native accessibility roles, labels, values and supported actions on the retained control. Pointer and keyboard activation use the same Action. Keep ordinary Tab order, visible keyboard focus, concise verb-first action labels and platform-appropriate shortcut names. Opening a modal moves focus inside it, and closing it restores a valid invoker or the next eligible focus target.

Show the pointing hand across the full hit area of an enabled click target, including its label and padding. Use the I-beam throughout an editable field and the arrow over ordinary content. A pointer entering a control transitions directly to one hover background. Moving between its label, icon and padding preserves that state.

| State | Required treatment |
| --- | --- |
| Default | Semantic surface, foreground and 1-point subtle border |
| Hover | Raise the neutral surface to `container` and strengthen the border |
| Pressed | Use `container_high` on a neutral control or a 0.99 presentation scale |
| Selected | Pair `accent_container` with a 2-point leading accent bar or a checked mark |
| Keyboard focused | Draw a 2-point ring with a +2 offset on standalone controls or a −2 inset on rows |
| Disabled | Use 0.48 opacity, muted text, an unavailable pointer cursor on supporting platforms, and unavailable semantics. Exclude the control from focus and activation |
| Loading | Preserve width, expose busy state and block repeated activation. Use a 14-point, 1.5-stroke indicator with a static Reduce Motion treatment |
| Error | Use a 1-point error border, an error-colored ring when focused and an adjacent readable explanation |

Selection belongs to the model and focus belongs to the keyboard target. A selected item retains its fill and indicator while another item receives focus. When both states target the same item, paint both. A list or table must keep this distinction through navigation, sorting, filtering and row recycling.

During active IME composition, Enter confirms preedit and Escape cancels it. The enclosing form, menu and dialog must leave those keys to the editor. Use an accent underline of 2 points for active preedit and keep the candidate window attached to the insertion position. Preserve the editor's committed value until the platform commits the composition.

## Component recipes

- **Input.** Place a secondary LabelSm above a 36-point elevated field with a 6-point radius, a hairline border, 8 points of vertical and 12 of horizontal padding. A multiline note starts at 76 points. Use BodyMd for input and BodySm for validation. Reserve room for the focus outline and make the error message available with the field.
- **Button, toggle and segment.** Center a LabelLg and optional 14-point indicator. Align the visible checkbox label with the vertical center of the box and make the entire option row clickable. Give a primary button a filled accent surface. Show the checked mark or segment indicator geometrically. Apply disabled and busy state to action routing as well as paint.
- **List and table.** Use compact density and a sticky LabelSm header where applicable. Use the selected fill and leading bar for the model selection and a separate inset focus ring on the keyboard target. Keep figures aligned during scrolling and sorting.
- **Command palette.** Use a 560-point modal constrained to the available window. Use an elevated surface, 8-point corners, a 44-point search row, a 16-point search icon and an Escape keycap. The list has a 4-point gutter, 2-point gaps and 34-point rows with 4-point corners and 8-point horizontal padding. Use semibold accent text for matches, a selection tint and an inset focus stroke on the active command. Keycaps use CodeSm, a subtle border and 2 by 6 padding.
- **Workbench and review content.** Place navigation on canvas, tools on base and the reading document on elevated. Use signed diff rows and explicit warning or approval labels. Keep document content legible when application appearance changes.

## Acceptance

Check both appearances on a mounted native tree and inspect real rendered controls at the display scales the example supports. Exercise the states that a control exposes, including combined focus and selection, keyboard activation and disabled input. For editable or animated controls, cover composition and Reduce Motion. A visual change goes through the normal human review of actual and difference images before updating its pixel baseline. [Snapshot workflow](testing-snapshots.md)

Run `cargo run -p widget-gallery` for the interactive reference or `cargo run -p widget-gallery -- --headless` for its keyboard and state replay. The workspace tests compare all 26 documented color pairs with the native palette and check shipped theme rules for semantic color references. [Widget Gallery](../../examples/widget-gallery/README.md)

The native design guide delivery plan covers the full standard and official extension libraries, with a component-by-component inventory of current support and target interactions. [Delivery plan](../plans/native-design-system-and-component-libraries.md) · [Component inventory](../plans/design-system-component-inventory.md)
