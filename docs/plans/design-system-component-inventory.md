# Design system component inventory

This is the target inventory for the [native design guide and component libraries](native-design-system-and-component-libraries.md). The starting point is the public UI surface through M9 and the accepted Widget Gallery at `13524a7`. The ten standard families belong to `oxiview-widgets` and the eight extension families to `oxiview-widgets-extra`. The workspace currently registers the standard package. The delivery plan assigns implementation and guide coverage for the full inventory to waves S1–S3 and E1–E5. [Workspace manifest](../../Cargo.toml) · [Design conventions](../conventions/ui-design.md) · [Roadmap](../roadmap.md)

**Library** identifies an exported widget or collection API. **Core**, **primitive**, and **backend** identify existing building blocks and system services. **Example-only** identifies behavior assembled in a sample application. **Planned** identifies a reusable part or variant still to deliver. The interaction beside each target describes what its guide page should let a reader try.

The standard library exports `Button`, `Toggle` with `ToggleKind`, `Segmented`, `TextField`, `Scrollbar` with `ScrollbarAxis` and `ScrollbarMetrics`, and the `VirtualList` and `VirtualTable` collection APIs with their supporting types. The visual controls expose `CONTROL_THEME` and `install_theme`. Widget Gallery exercises the button, checkbox, two-way segmented choice, field, scrollbar and virtual list in light and dark. Log Viewer also demonstrates the switch and virtual table. [Widget manifest](../../crates/oxiview-widgets/Cargo.toml) · [Control exports](../../crates/oxiview-widgets/src/controls.rs) · [Collection exports](../../crates/oxiview-widgets/src/collection.rs) · [Widget Gallery](../../examples/widget-gallery/README.md) · [Log viewer](../../examples/log-viewer-oxi/README.md)

Core exposes retained Views, conditional and keyed mounting, pointer capture, focus, Actions, Keymaps and text input. Builder calls, `view!` and compiled `.oxi` fragments compose the same retained tree. Typed layout and style supply geometry and state, and the CPU and wgpu backends consume Scene drawing primitives. [Core exports](../../crates/oxiview-core/src/lib.rs) · [Builder and macro parity](../../crates/oxiview-macros/tests/builders.rs) · [Architecture](../architecture.md)

## Standard families

### 1. Layout and surfaces — `oxiview-widgets`, S1 standard basics

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Container, row, column, Flex, Grid | **Core and primitives.** Compose `node()` and `View` children with typed layout. `Display::Flex`, `Display::Grid`, and `FlexDirection::Row` / `Column` are public style settings. **Example-only.** Widget Gallery stacks form and records when the window narrows. Layout Lab toggles Flex wrapping and reflows Grid tracks on resize. [View](../../crates/oxiview-core/src/ui/view.rs) · [Style types](../../crates/oxiview-style/src/types.rs) · [Layout Lab](../../examples/window/src/layout_demo.rs) · [Gallery layout](../../examples/widget-gallery/src/view.rs) |
| Stack, spacer, divider | **Core and primitives.** Positioned children and stacking order layer content, flex growth absorbs spare space, and painted rules divide groups. **Example-only.** The Markdown toolbar builds its divider locally. An overlapping decoration can pass pointer input through to the control below using hit-test settings. [Stacking rules](../adr/0027-z-index-stacking-contexts.md) · [Style types](../../crates/oxiview-style/src/types.rs) · [Markdown toolbar](../../examples/markdown-editor-oxi/src/view.rs) |
| Draggable splitter, split view | **Example-only.** Markdown source and preview sit side by side in a Flex layout. **Planned.** A splitter captures a drag to resize adjacent panes within their limits and offers keyboard resizing. Layout Lab supplies an example of pointer capture and cancellation. [Markdown layout](../../examples/markdown-editor-oxi/src/screen.oxi) · [Layout Lab](../../examples/window/src/layout_demo.rs) |
| Canvas | **Core and primitives.** `View::content` accepts Scene primitives for drawing. **Example-only.** Layout Lab drags a tile through a clipped stage and handles an interrupted drag. **Planned.** A reusable canvas surface could expose local pointer coordinates for drawing and hit testing. [View content](../../crates/oxiview-core/src/ui/view.rs) · [Scene primitives](../../crates/oxiview-scene/src/lib.rs) · [Layout Lab](../../examples/window/src/layout_demo.rs) |

### 2. Text and imagery — `oxiview-widgets`, S1 standard basics

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Label, rich spans | **Core.** `text`, `rich_text`, `RichText`, and `TextSpan` handle measured display text and styled ranges. A bound label can change with application state, and styled spans can wrap with the paragraph. [Text views](../../crates/oxiview-core/src/ui/text.rs) · [Rich spans](../../crates/oxiview-text/src/rich.rs) |
| Selectable and copyable text | **Core.** `Editable` provides selection in editing surfaces. **Planned.** A read-only text control would let the reader drag across text and copy that range without changing content. [Retained editor](../../crates/oxiview-core/src/ui/editable.rs) · [Markdown editing example](../../examples/markdown-editor-oxi/README.md) |
| Link | **Example-only.** Markdown preview records destinations and styles their text as links. **Planned.** A focusable link would activate the same destination by click or Enter. [Link parsing](../../examples/markdown-editor-oxi/src/preview/markdown.rs) · [Link styling](../../examples/markdown-editor-oxi/src/preview/layout/inline.rs) |
| Icon, image | **Primitives.** Scene paths and glyphs can draw icons, and `Primitive::Image` paints an `RgbaImage`. **Example-only.** The workbench replaces its preview on PNG paste. **Planned.** Icon and image components would provide consistent sizing and labels, including a decorative icon that leaves activation to its parent. [Scene primitives](../../crates/oxiview-scene/src/lib.rs) · [Workbench preview](../../examples/desktop-workbench/src/view.rs) |

### 3. Buttons and binary choices — `oxiview-widgets`, S1 standard basics

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Text button, icon button | **Library.** `Button::view` and `Button::primary_view` render text and activate by primary click, Space, or Enter. `set_loading` keeps the label's space and blocks repeat activation. **Planned.** An icon-only button would keep the same activation and expose an action name. [Button API](../../crates/oxiview-widgets/src/controls/button.rs) |
| Toggle button | **Planned.** Press again to release a latched toolbar action. Retained Action, focus, and selected state are building blocks. [Actions](../../crates/oxiview-core/src/ui/action.rs) · [State styling](../conventions/ui-design.md) |
| Checkbox, tri-state checkbox, switch | **Library.** `ToggleKind::Checkbox` and `ToggleKind::Switch` use a Boolean value and propose the opposite value on activation. **Planned.** A tri-state checkbox would show a mixed group and let the user apply a single value to all members. [Toggle API](../../crates/oxiview-widgets/src/controls/toggle.rs) |
| Radio group, arbitrary segmented control | **Library.** `Segmented` takes exactly two labels and emits a choice on click or Left/Right. It uses radio group and radio node semantics, and the selected segment is the single Tab stop. **Planned.** A general radio group and arbitrary-length segmented control would let arrows traverse the enabled options while keeping one selected value. [Segmented API](../../crates/oxiview-widgets/src/controls/segmented.rs) |

### 4. Fields and value input — `oxiview-widgets`, S1 standard basics

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Text field, field label, help, error | **Library.** `TextField` is single-line. `view_with_validation` and `set_error` show or clear an inline error while preserving the editor identity and input session. The name supplies retained semantics. **Example-only.** Gallery adds a visible caption. **Planned.** A shared field label and help composition would focus the input from its label and present help or error beside the same control. [TextField API](../../crates/oxiview-widgets/src/controls/text_field.rs) · [Gallery form](../../examples/widget-gallery/src/view.rs) |
| Password field, clearable search field | **Planned.** Password entry masks text and can expose a reveal Action. Clearable search uses an explicit action that clears and returns focus to the field. **Example-only.** Log search uses a normal `TextField` and filters on committed input, including committed IME input. [Log search](../../examples/log-viewer-oxi/src/app.rs) · [Search replay](../../examples/log-viewer-oxi/src/replay/collection.rs) |
| Multiline field | **Core.** `editable_text` with `Editable` and `EditMode::MultiLine` accepts line breaks and supports caret movement between visual lines. **Example-only.** Markdown uses this editing surface for source. **Planned.** A styled multiline field would supply the standard field affordances. [Retained editor](../../crates/oxiview-core/src/ui/editable.rs) · [Edit modes](../../crates/oxiview-text/src/edit.rs) · [Markdown source pane](../../examples/markdown-editor-oxi/src/view.rs) |
| Numeric field and stepper, slider | **Planned.** A numeric field commits a typed value or increments it with its stepper. A slider can drag the thumb or adjust by arrows, clamped to the range. **Example-only.** Motion Lab's spring puck demonstrates a bounded drag and keyboard changes to its target. [Motion Lab input](../../examples/motion-lab/src/app.rs) |

### 5. Choice lists — `oxiview-widgets`, S2 choice/floating/dialog

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Single-select and multi-select listbox | **Planned.** Arrow keys move the active option, single selection commits one value, and multi-selection lets Space toggle an option while retaining other selections. The library `VirtualList` supplies keyed mounting and geometry for overflow. [List API](../../crates/oxiview-widgets/src/collection/list.rs) |
| Select, editable combobox | **Planned.** Select opens a choice popup and commits a highlighted option with Enter. An editable combobox narrows suggestions as input commits, and Escape closes suggestions while preserving the field value. Core editing and Actions supply the underlying input. [Retained editor](../../crates/oxiview-core/src/ui/editable.rs) · [Keymaps](../../crates/oxiview-core/src/ui/keymap.rs) |

### 6. Scrolling and collections — `oxiview-widgets`, S3 collections

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Scroll area and scrollbars | **Core.** `Overflow::Scroll` and `UiTree` provide viewport geometry, offsets, reveal, and nested scroll routing. **Library.** `Scrollbar` supports horizontal and vertical axes, thumb capture, track paging, and keyboard Actions. **Example-only.** Gallery composes a scroll area with a rail and reveals offscreen controls during Tab traversal. **Planned.** A reusable scroll area would connect the viewport and any rails. [Core scrolling](../../crates/oxiview-core/src/ui/scroll.rs) · [Scrollbar API](../../crates/oxiview-widgets/src/controls/scrollbar.rs) · [Gallery interactions](../../examples/widget-gallery/README.md) |
| Variable-height virtual list | **Library.** `VirtualList` retains visible keyed rows with overscan. Callers can capture a `ListAnchor` and recover the offset after measured heights change to preserve the reader's place. **Example-only.** The log viewer expands a record in place. [List API](../../crates/oxiview-widgets/src/collection/list.rs) · [Log collection gestures](../../examples/log-viewer-oxi/src/app/input/collection.rs) |
| Basic table, headers, column resize, row and cell selection, arrows, copy | **Library.** `VirtualTable` virtualizes two axes with fixed body row height and variable column widths. It reconciles headings into a caller-supplied pinned header host and exports column resizing, keyed rectangular selection, signed navigation, reveal, and TSV copy that includes unmounted cells. **Example-only.** The log viewer binds arrow and Shift-arrow navigation, header click to sort, edge drag to resize, pointer range selection, and Command+C to the clipboard. It also gives the numbered row header original-line copy behavior. **Planned.** Expose a reusable row-selection mode alongside cell and range selection, and demonstrate copying each kind. [Table API](../../crates/oxiview-widgets/src/collection/table.rs) · [Log gestures](../../examples/log-viewer-oxi/src/app/input/collection.rs) · [Log input bindings](../../examples/log-viewer-oxi/src/app/input.rs) · [Log clipboard](../../examples/log-viewer-oxi/src/app/input/desktop.rs) |
| Tree | **Planned.** Expand or collapse a branch with Right or Left, and navigate visible nodes with Up or Down. Keyed list mounting can support the visible rows. Log record disclosure is **example-only** and demonstrates expanding a single flat row. [List API](../../crates/oxiview-widgets/src/collection/list.rs) · [Log collection gestures](../../examples/log-viewer-oxi/src/app/input/collection.rs) |

### 7. Navigation and control groups — `oxiview-widgets`, S2 choice/floating/dialog

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Tabs, collapse | **Planned.** Arrows move between tabs and the active tab supplies the visible panel. A disclosure trigger expands or collapses its body while remaining a valid focus target. **Example-only.** A log row can expand and collapse from pointer and keyboard input. [Retained mounting helpers](../../crates/oxiview-core/src/ui/view.rs) · [Log disclosure](../../examples/log-viewer-oxi/src/app/input/collection.rs) |
| Group box, toolbar, button group | **Example-only.** Snake settings group direction buttons, and Markdown assembles a toolbar whose Actions are also callable by shortcuts. **Planned.** A labeled group box would let Tab proceed to its first field. A reusable toolbar and button group would keep related commands together in a predictable keyboard order. [Snake settings view](../../examples/snake-m5-oxi/src/settings/view.rs) · [Markdown toolbar](../../examples/markdown-editor-oxi/src/view.rs) · [Markdown commands](../../examples/markdown-editor-oxi/src/commands.rs) |

### 8. Menus and floating surfaces — `oxiview-widgets`, S2 choice/floating/dialog

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Menu button, dropdown menu | **Planned.** Click or press a key on the trigger to open its menu, navigate enabled items, and invoke an Action. The **backend** menu API installs a native menu bar for the key window. [Platform menu model](../../crates/oxiview-platform/src/desktop.rs) · [AppKit menu adapter](../../crates/oxiview-platform-macos/src/macos/menu.rs) |
| Context menu, submenu | **Planned.** Open a context menu from a secondary click or keyboard request, enter a submenu with Right, and return with Left or Escape. The current backend menu model exposes a top-level menu with Action entries and separators. [Platform menu model](../../crates/oxiview-platform/src/desktop.rs) |
| Tooltip, popover | **Planned.** A tooltip appears after hover or keyboard focus and stays noninteractive. A popover can host focusable controls, dismiss on Escape or outside click, and return focus to its anchor when appropriate. [Focus and Action conventions](../conventions/ui-design.md) · [Core focus](../../crates/oxiview-core/src/ui/focus.rs) |

### 9. Dialogs and sheets — `oxiview-widgets`, S2 choice/floating/dialog

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Dialog, AlertDialog (alert or confirmation) | **Planned.** A modal dialog moves focus inside, contains Tab traversal, and restores focus on dismissal. An alert presents a message and acknowledgment or decision. **Example-only.** Markdown uses an inline Save, Discard, or Keep Writing guard for dirty files. The library `TextField` has inline error semantics for its own validation message. [Markdown guard](../../examples/markdown-editor-oxi/src/view.rs) · [Guard behavior](../../examples/markdown-editor-oxi/src/app/file_actions.rs) · [Field validation](../../crates/oxiview-widgets/src/controls/text_field.rs) |
| Sheet | **Backend.** Native file panels attach to the requesting macOS window and return a selection or cancellation. **Planned.** A reusable content sheet would let callers supply their own controls and resolve a window-scoped confirmation or cancellation. [AppKit panels](../../crates/oxiview-platform-macos/src/macos/desktop_services.rs) |

### 10. Progress — `oxiview-widgets`, S1 standard basics

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Determinate progress, indeterminate progress | **Planned.** A determinate indicator updates as completed work becomes known. Indeterminate progress signals an active wait and can settle into a static busy indication under Reduce Motion. **Library building block.** `Button::set_loading` includes an indicator and blocks repeated activation until completion. [Button loading](../../crates/oxiview-widgets/src/controls/button.rs) · [Motion conventions](../conventions/ui-design.md) |

## Extra families

### 1. Visuals and feedback — `oxiview-widgets-extra`, E1 visuals/workbench

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Card, badge | **Example-only.** Workbench groups related actions in locally composed cards. Snake updates a phase badge when the game switches between ready and active play. **Planned.** Reusable components would support those groupings and compact status changes. [Workbench cards](../../examples/desktop-workbench/src/view.rs) · [Snake phase badge](../../examples/snake/src/chrome.rs) |
| Tag, avatar | **Planned.** A removable tag lets the user remove a selected value. An avatar displays initials if the image is unavailable and can label a person in a switcher. |
| Keycap, empty state, skeleton | **Planned.** A keycap updates when a binding changes. An empty state can offer a way to reset filters. A skeleton gives way to loaded content while keeping its place in the layout. **Example-only.** The log viewer displays an empty message when no records match. [Log empty state](../../examples/log-viewer-oxi/src/view.rs) · [Keycap conventions](../conventions/ui-design.md) |
| Banner, toast, undo snackbar | **Example-only.** Markdown's dirty-document warning offers Save, Discard, and Keep Writing in a banner. **Planned.** A toast reports completion without taking focus. An undo snackbar offers an Action that reverses the last operation during its availability. [Markdown warning](../../examples/markdown-editor-oxi/src/view.rs) |
| Icon pack, theme pack | **Planned.** An icon pack supplies consistent artwork for Actions across button sizes. A theme pack lets users switch appearance and refresh mounted controls. Style tokens, theme files and control theme fragments are existing **core and library building blocks**. Snake M5 **example-only** theme editing demonstrates live reload. [Linear tokens](../../crates/oxiview-style/src/linear.rs) · [Theme file API](../../crates/oxiview-app/src/theme_file.rs) · [Widget theme](../../crates/oxiview-widgets/src/controls/theme.rs) · [Snake settings](../../examples/snake-m5-oxi/README.md) |

### 2. Workbench and navigation — `oxiview-widgets-extra`, E1 visuals/workbench

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Sidebar workbench | **Example-only.** Desktop Workbench opens a sibling project window from a sidebar Action and can switch the native sidebar material. **Planned.** A reusable workbench would provide sidebar and content regions with navigation that preserves project context. [Workbench view](../../examples/desktop-workbench/src/view.rs) · [Workbench actions](../../examples/desktop-workbench/src/app.rs) |
| Project switcher, workspace switcher, account switcher | **Planned.** Choose a project or workspace to change the active content, or change accounts and update the choices visible to that identity. Workbench demonstrates per-window project state and folder selection as **example-only** behaviors. [Workbench example](../../examples/desktop-workbench/README.md) |
| Breadcrumb, pagination, step wizard | **Planned.** Activate an ancestor crumb to return to that level. Move to the next page while retaining the active filter. Advance a wizard from a valid step and go back with entered values intact. |
| Dock panels, detachable tabs | **Planned.** Dock a panel to an edge and rearrange its position. Detach a tab into a sibling window and reattach it from the host. `AppWindow` and `AppContext` supply **backend-facing app building blocks** for separate windows. [Multi-window API](../../crates/oxiview-app/src/multi_window.rs) |
| Command palette, shortcut settings | **Core.** Enumerable Actions and Keymaps supply action descriptions and bindings. **Example-only.** Snake settings capture and persist a replacement direction key. **Planned.** Search for an Action and run it from a palette, or record a shortcut chord and resolve a conflict in settings. [Actions](../../crates/oxiview-core/src/ui/action.rs) · [Keymaps](../../crates/oxiview-core/src/ui/keymap.rs) · [Snake shortcut settings](../../examples/snake-m5-oxi/README.md) · [Palette conventions](../conventions/ui-design.md) |

### 3. Advanced inputs and forms — `oxiview-widgets-extra`, E2 forms/data

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Date picker, time picker, date-range picker | **Planned.** Navigate to a date by keyboard, edit the hours or minutes of a time, or choose a start and end date and see the intervening range. |
| Color picker, font picker | **Planned.** Change a color channel and preview its swatch, or search font families and preview a specimen before applying the choice. |
| Tag multiselect, masked input, remote suggestions | **Planned.** Add several tags and remove one from the field. A masked input preserves the caret around formatting separators. Remote suggestions update for the latest committed query while the user navigates results. |
| Dynamic forms, cross-field validation, async validation | **Planned.** A choice reveals a follow-up field, cross-field checks flag an inconsistent pair, and async validation updates an error only for the value still in the field. Library `TextField::set_error` supplies existing per-field error presentation. [Field validation](../../crates/oxiview-widgets/src/controls/text_field.rs) |

### 4. Data tools — `oxiview-widgets-extra`, E2 forms/data

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Editable grid, frozen columns | **Planned.** Enter edits a cell and commit returns focus to the grid. A frozen key column remains visible while the body scrolls sideways. The standard `VirtualTable` supplies geometry and selection. [Table API](../../crates/oxiview-widgets/src/collection/table.rs) |
| Grouping and aggregation, tree grid | **Planned.** Collapse a group while retaining its subtotal. Expand a parent row and navigate child cells using the grid's keyboard movement. |
| Pivot, spreadsheet | **Planned.** Move a field between pivot axes to recompute summaries. Paste a rectangular range into a spreadsheet and edit a formula from the active cell. |
| Query builder and filter builder, file browser | **Planned.** Add or remove a filter clause and apply the updated query. A file browser can traverse directories and act on selected entries. **Example-only.** Log search and severity filters update records, and Workbench shows attached paths. **Backend.** Open panels let users select paths. [Log filters](../../examples/log-viewer-oxi/src/view.rs) · [Workbench files](../../examples/desktop-workbench/src/view.rs) · [Panel API](../../crates/oxiview-platform/src/desktop.rs) |

### 5. Editing and developer tools — `oxiview-widgets-extra`, E3 editing/tools

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Markdown edit and preview | **Example-only.** The Markdown editor publishes committed source revisions to a live preview that renders tables, task lists, images, diagrams and math. IME preedit stays in the source editor until confirmed. **Planned.** A reusable editor/preview composition would make that journey available to other applications. [Markdown example](../../examples/markdown-editor-oxi/README.md) · [Preview worker](../../examples/markdown-editor-oxi/src/preview_pane.rs) |
| WYSIWYG rich text | **Planned.** Apply bold to the selected range and undo it as one edit. Core rich spans are for display and the editing model handles plain source. Markdown's formatting commands insert source delimiters as **example-only** behavior. [Rich spans](../../crates/oxiview-text/src/rich.rs) · [Markdown formatting](../../examples/markdown-editor-oxi/src/app/actions.rs) |
| Code editor, syntax highlighting | **Planned.** Edit indented source and update token styles around the changed text. Core provides editable text and styled display spans. The `.oxi` Neovim integration supplies highlighting in the host editor, and `oxiview-lsp` serves source navigation and diagnostics as developer tooling. [Retained editor](../../crates/oxiview-core/src/ui/editable.rs) · [Editor integration](../../editors/oxi.nvim/README.md) · [Language server](../../crates/oxiview-lsp/src/lib.rs) |
| Unified diff, split diff | **Planned.** Jump between hunks in a unified view or scroll old and new lines in sync in a split diff. [Diff conventions](../conventions/ui-design.md) |
| Terminal, command output viewer | **Planned.** The terminal accepts input and keeps selectable scrollback. The output viewer follows appended output and pauses when the reader scrolls back. |
| Log viewer, JSON viewer | **Example-only.** Oxiview Logs filters, expands, follows and copies records using the standard collection APIs. **Planned.** A reusable log viewer would expose follow and pause controls. A JSON viewer would expand objects and arrays and copy a selected value or path. [Log viewer](../../examples/log-viewer-oxi/README.md) · [Collection exports](../../crates/oxiview-widgets/src/collection.rs) |

### 6. Visualization and planning surfaces — `oxiview-widgets-extra`, E4 viz/media

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Charts, dashboard | **Planned.** Inspect a chart point or toggle a series. A dashboard filter can update several panels together. Scene paths, text and images are **primitives** available for composing those views. [Scene primitives](../../crates/oxiview-scene/src/lib.rs) |
| Timeline, scheduler, Gantt | **Planned.** Scrub a timeline to inspect an event, move an appointment to a new slot, or resize a Gantt task bar to change its duration. M8 provides **core and style** animation playback foundations. [Style timeline](../../crates/oxiview-style/src/motion/timeline.rs) · [Core motion](../../crates/oxiview-core/src/ui/motion.rs) |
| Kanban, flowchart, node editor | **Planned.** Move a Kanban card to another column, pan a flowchart to inspect a branch, or connect two ports in a node editor. **Example-only.** Markdown preview draws static Mermaid flowcharts. Layout Lab exercises captured dragging of a retained node. [Diagram preview](../../examples/markdown-editor-oxi/src/preview/diagram.rs) · [Layout Lab](../../examples/window/src/layout_demo.rs) |

### 7. Attachments and media — `oxiview-widgets-extra`, E4 viz/media

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Attachment tray, transfer queue | **Example-only.** Workbench adds files from a picker or drop and can drag a file path back out. **Planned.** A tray would offer removal and per-file actions. A transfer queue would let users inspect progress, cancel a transfer, or retry a failed one. [Workbench attachments](../../examples/desktop-workbench/src/app.rs) |
| Thumbnails, crop and annotate | **Example-only.** Workbench paints a compact PNG preview. **Planned.** Selecting a thumbnail would open its preview. Crop and annotate would let users drag a crop bound or mark up the image and undo the change. [Workbench image view](../../examples/desktop-workbench/src/view.rs) |
| PDF viewer, audio player, video player | **Planned.** A PDF viewer can navigate pages and zoom the page. Audio and video players can pause and seek on a time scrubber. |

### 8. Task and conversation workflow — `oxiview-widgets-extra`, E5 workflow

| Item | Current evidence and characteristic behavior |
| --- | --- |
| Chat message, task composer | **Planned.** Copy or expand a chat message. Compose and submit a task with attachments while giving active IME composition priority over submission. |
| Approval card, step list, evidence panel | **Planned.** Approve or decline a pending action, expand a step to inspect its outcome, or open an evidence item at its source. |
| Task queue, model selector | **Planned.** Select a queued task and cancel or retry it as its state permits. Change the model for the next submission and show the active choice. |

## Native desktop services and limits

These are platform and application capabilities available to the families above. `oxiview-platform` owns the messages and capability flags, `oxiview-platform-macos` supplies the AppKit adapter, `oxiview-platform-headless` supplies deterministic service state and driver events, and `oxiview-app` owns runner and window placement. An application checks its endpoint's `Capabilities` and handles replies on that window. Request identity is scoped to a window, and destroying it retires outstanding work. [Platform interface](../../crates/oxiview-platform/src/interface.rs) · [Desktop messages](../../crates/oxiview-platform/src/desktop.rs) · [Service routing](../adr/0049-route-desktop-services-through-the-window-endpoint.md)

| Capability | Existing interaction and limit |
| --- | --- |
| Window creation, close, dedicated and shared thread modes | `AppWindow::new` uses a dedicated window thread. `AppWindow::shared` opts into one thread for the run's shared windows, where a slow application callback can stall siblings. In either mode, create a sibling at runtime, close one window, and keep using the rest until the last closes. AppKit windows and native services run on the process main thread. Headless runs both placements with deterministic time and CPU presentation. The native runner is available on macOS, and the roadmap tracks Windows and Linux ports. [Runner API](../../crates/oxiview-app/src/multi_window.rs) · [Workbench replay and native coverage](m9-multiple-windows-and-desktop-services.md#acceptance-record) · [Roadmap](../roadmap.md) |
| Native menu bar | `SetMenu` installs the key window's menu in the single AppKit application menu bar. Enabled item activation returns to the owning window. The headless driver activates a target window's item by ID. [AppKit menus](../../crates/oxiview-platform-macos/src/macos/menu.rs) · [Headless menus](../../crates/oxiview-platform-headless/src/desktop.rs) |
| Open, Save, folder, and multi-file panels | The editor service offers one file or save destination. The desktop service offers a folder or multiple existing files. AppKit attaches panels to the requesting window. Cancel is an ordinary reply, different windows can have their own pending panels, and a window has one active panel across the two interfaces. Applications manage the selected paths. Headless supplies selections, cancellation and failures through the driver. [Editor messages](../../crates/oxiview-platform/src/editor.rs) · [AppKit services](../../crates/oxiview-platform-macos/src/macos/desktop_services.rs) · [Panel overlap test](../../crates/oxiview-platform-headless/src/tests.rs) |
| Clipboard | Existing editor requests use plain text. The desktop API reads and writes UTF-8 text and encoded PNG bytes. Copy in one window and paste in another using the system pasteboard on macOS or the shared clipboard for that headless event loop. [Editor messages](../../crates/oxiview-platform/src/editor.rs) · [Desktop messages](../../crates/oxiview-platform/src/desktop.rs) · [Clipboard routing](../adr/0049-route-desktop-services-through-the-window-endpoint.md) |
| Incoming and outgoing drag and drop | The backend accepts opted-in file paths and plain text and reports a drop to the receiving window. Starting an outbound AppKit drag requires a live primary mouse gesture. The source receives an acknowledgement and a later completion with whether a target accepted the drop. Headless explicitly drives the source, target and completion. The native M9 probe covers inbound drop and stale outbound rejection, while the successful outbound journey is recorded in headless replay. [AppKit destination](../../crates/oxiview-platform-macos/src/macos/file_drop.rs) · [AppKit source](../../crates/oxiview-platform-macos/src/macos/drag_source.rs) · [M9 acceptance](m9-multiple-windows-and-desktop-services.md#acceptance-record) |
| System and extended title bars, opaque and sidebar materials | Toggle `TitleBarStyle::System` or `Extended` and `WindowMaterial::Opaque` or `Sidebar`. In extended chrome, native controls retain their hit regions, and custom drag rectangles are clipped to eligible title-bar space. Transparent content can reveal the AppKit sidebar material. Headless exposes the settings and drag regions for inspection. [Chrome adapter](../../crates/oxiview-platform-macos/src/macos/chrome.rs) · [Headless chrome](../../crates/oxiview-platform-headless/src/desktop.rs) |
| Cursor, IME, system preferences | The backend requests the default, text, hand, or not-allowed cursor. AppKit handles native text input with session snapshots and candidate placement. Headless injects text events and inspects caret and selection geometry. AppKit supplies appearance, accent where available, increased contrast and Reduce Motion. Its preference snapshot leaves text scale unspecified. [Cursor API](../../crates/oxiview-platform/src/desktop.rs) · [AppKit text input](../../crates/oxiview-platform-macos/src/macos/text_input.rs) · [Headless driver](../../crates/oxiview-platform-headless/src/lib.rs) · [AppKit preferences](../../crates/oxiview-platform-macos/src/macos/preferences.rs) |
| Accessibility (AX) | Core `NodeSemantics` carries role, label, value and Action identifiers. Keyboard focus, Actions and retained semantics can be exercised headlessly. AppKit provides its own native windows, menu bar and panels. The OS accessibility bridge for the self-drawn tree is deferred to the accessibility roadmap milestone. VoiceOver traversal of retained controls remains a future native acceptance case in either window-thread mode. [Retained semantics](../../crates/oxiview-core/src/ui/mod.rs) · [Accessibility ADR](../adr/0014-accessibility-deferred.md) · [Roadmap](../roadmap.md) |

Across the waves, Linear Precision supplies the shared interaction criteria. Keep visible focus distinct from model selection, give IME preedit priority over enclosing Enter and Escape bindings, and account for light and dark appearance, contrast and Reduce Motion. Preserve a valid focus destination when dismissing overlays or when a control becomes unavailable. [Linear Precision](../conventions/ui-design.md)
