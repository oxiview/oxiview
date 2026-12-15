//! Navigation, search metadata and dual Rust / .oxi usage examples shared by every portal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Portal {
    Design,
    Components,
    Extensions,
    Compositing,
    DevTools,
    Patterns,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Design(usize),
    Overview,
    Detail(Kind),
    Extension(usize),
    Compositing(Showcase),
    DevTools(DevTool),
    Pattern(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DevTool {
    Inspector,
    SignalGraph,
    Performance,
    Recording,
    HotPatching,
}
impl DevTool {
    pub(crate) const ALL: [Self; 5] = [
        Self::Inspector,
        Self::SignalGraph,
        Self::Performance,
        Self::Recording,
        Self::HotPatching,
    ];
    pub(crate) const fn title(self, l: crate::i18n::Locale) -> &'static str {
        match self {
            Self::Inspector => l.tr("Inspector", "元素检查器"),
            Self::SignalGraph => l.tr("Signal Graph", "信号依赖图"),
            Self::Performance => l.tr("Performance & Trace Export", "性能与追踪导出"),
            Self::Recording => l.tr("Record & Replay", "事件录制与回放"),
            Self::HotPatching => l.tr("Hot Patching", "热更新"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Showcase {
    Viewport,
    Policies,
    Game,
    Video,
}
impl Showcase {
    pub(crate) const ALL: [Self; 4] = [Self::Viewport, Self::Policies, Self::Game, Self::Video];
    pub(crate) const fn title(self, l: crate::i18n::Locale) -> &'static str {
        match self {
            Self::Viewport => l.tr("Windowed 3D Viewport", "窗口化 3D 视口"),
            Self::Policies => l.tr("Continuous Frame Policies", "连续帧调度策略"),
            Self::Game => l.tr("Full-Window Game Mode & HUD", "全窗口游戏层与 HUD"),
            Self::Video => l.tr("Native Video Panel", "原生视频视图面板"),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Button,
    Icon,
    Typography,
    Flex,
    Split,
    Scroll,
    Segments,
    Tabs,
    Palette,
    Field,
    Toggle,
    Select,
    Slider,
    Chip,
    Image,
    Virtual,
    Menu,
    Tooltip,
    Dialog,
    Progress,
    Radio,
    TextArea,
    NumberInput,
    Tree,
}
pub(crate) struct Entry {
    pub kind: Kind,
    pub name: &'static str,
    pub group: usize,
    pub feature: &'static str,
    pub summary: &'static str,
    pub geometry: &'static str,
    pub role: &'static str,
    pub keys: &'static str,
    pub code: &'static str,
    pub oxi_code: &'static str,
}
pub(crate) const DESIGN: [&str; 7] = [
    "Introduction",
    "Get Started",
    "Design Principles",
    "Color & Contrast",
    "Typography",
    "Elevation, Blur & Motion",
    "Icons",
];
pub(crate) const EXTENSIONS: [&str; 8] = [
    "2D Suite Overview",
    "Interactive 2D Canvas",
    "100k Time-Series & Linked Charts",
    "Bar, Scatter, Donut & Sparklines",
    "Layered DAG & Flowchart",
    "Interactive Node Editor",
    "Unified & Split Diff",
    "Flamegraph & Trace Waterfall",
];
pub(crate) const PATTERNS: [&str; 3] = [
    "Form Validation & Recovery",
    "Filterable Data Explorer",
    "Modal & Context Workflows",
];
pub(crate) const GROUPS: [&str; 6] = [
    "General",
    "Layout",
    "Navigation",
    "Data Entry",
    "Data Display",
    "Feedback & Overlays",
];
pub(crate) const ENTRIES: [Entry; 24] = [
    Entry {
        kind: Kind::Button,
        name: "Button",
        group: 0,
        feature: "button",
        summary: "Commit an action with distinct ready, busy and disabled states.",
        geometry: "32 pt high / 6 pt radius",
        role: "Button",
        keys: "Space or Enter activates",
        code: "let publish = Button::default().primary_view(\"Publish\", label_style, on_publish);\nlet reset = Button::default().view(\"Reset\", label_style, on_reset);\nnode().style_patch(StylePatch::layout(LayoutPatch::row(Points(8.0))))\n    .child(publish)\n    .child(reset)",
        oxi_code: "// actions.oxi: Rust helpers build stateful Button handles; .oxi declares row topology.\npub(crate) view action_bar(publish_btn: View, reset_btn: View) {\n    <Node theme_type={FOOTER} style_patch={actions_row_patch()}>\n        {publish_btn}\n        {reset_btn}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Icon,
        name: "Icon",
        group: 0,
        feature: "icon",
        summary: "Use optical weight and semantic ink to identify an action at a glance.",
        geometry: "14, 16, 20 or 24 pt / 1.5 pt stroke",
        role: "Image",
        keys: "Label meaningful artwork",
        code: "let glyph = Icon::new(IconName::Sparkles)\n    .size(16.0)\n    .tone(IconTone::Accent)\n    .label(\"Automated suggestion\")\n    .view();",
        oxi_code: "// status_badge.oxi: pair decorative or labeled Icon views with themed text.\npub(crate) view suggestion_chip(sparkles_icon: View, title: View) {\n    <Node theme_type={CHIP} style_patch={chip_row_patch()}>\n        {sparkles_icon}\n        {title}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Typography,
        name: "Typography & RichText",
        group: 0,
        feature: "core",
        summary: "Compose native paragraphs with selectable text and inline controls.",
        geometry: "12 type roles / shared baseline",
        role: "Text",
        keys: "Drag to select, then copy",
        code: "let hint = rich_text_inlines(\n    RichText::plain(\"Press  to run diagnostics.\"),\n    body_style,\n    vec![InlineView::new(6, keycap(\"Enter\"))],\n)\n.selectable(true);",
        oxi_code: "// article.oxi: static headings use <Text/>; rich inline runs stay in Rust helpers.\npub(crate) view article_header(shortcut_hint: View) {\n    <Node theme_type={ELEVATED} style_patch={header_stack_patch()}>\n        <Text text={\"Diagnostics\"} style={headline_style()}/>\n        {shortcut_hint}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Flex,
        name: "Flex & Grid",
        group: 1,
        feature: "core",
        summary: "Arrange sibling views along an axis or align them to shared tracks.",
        geometry: "4 pt spacing grid",
        role: "Group",
        keys: "Children keep their focus order",
        code: "node()\n    .theme_type(\"surface\")\n    .style_patch(StylePatch::layout(\n        LayoutPatch::row(Points(12.0))\n            .align_items(Alignment::Center)\n            .padding(Edges::symmetric(Points(16.0), Points(12.0))),\n    ))\n    .children([leading, detail, trailing])",
        oxi_code: "// toolbar.oxi: structural box geometry in style, palette in theme_type.\npub(crate) view toolbar_row(leading: View, detail: View, trailing: View) {\n    <Node theme_type={TOOLBAR} style_patch={StylePatch::layout(toolbar().layout)}>\n        {leading}\n        {detail}\n        {trailing}\n    </Node>\n}\n\nstyle toolbar() {\n    layout: LayoutStyle {\n        height: px(48.0),\n        align_items: Alignment::Center,\n        padding: Edges::symmetric(px(16.0), px(0.0)),\n        column_gap: px(12.0),\n        ..row()\n    },\n}",
    },
    Entry {
        kind: Kind::Split,
        name: "SplitPane",
        group: 1,
        feature: "split-pane",
        summary: "Give two related panes a shared, adjustable boundary.",
        geometry: "1 pt divider / 9 pt hit target",
        role: "Separator",
        keys: "Arrows resize, double-click resets",
        code: "SplitPane::horizontal(split_ratio, sidebar_view, editor_view)\n    .min_first(180.0)\n    .min_second(360.0)\n    .default_ratio(0.24)\n    .label(\"Workspace panes\")\n    .view()",
        oxi_code: "// workbench.oxi: mount SplitPane inside the persistent window shell.\npub(crate) view workbench_shell(header: View, split_workspace: View, status: View) {\n    <Node theme_type={CANVAS} style_patch={full_window_column()}>\n        {header}\n        {split_workspace}\n        {status}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Scroll,
        name: "ScrollArea & Scrollbar",
        group: 1,
        feature: "scrollbar",
        summary: "Keep a bounded reading surface and its scroll thumb in sync.",
        geometry: "Native viewport / proportional thumb",
        role: "ScrollArea",
        keys: "Wheel, arrows, Home and End",
        code: "let notes = ScrollArea::default()\n    .vertical(\"Release notes\", document_column)?;",
        oxi_code: "// reader.oxi: wrap scrollable document body inside an elevated reading frame.\npub(crate) view reader_pane(toolbar: View, scroll_document: View) {\n    <Node theme_type={ELEVATED} style_patch={reader_frame_patch()}>\n        {toolbar}\n        {scroll_document}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Segments,
        name: "Segmented",
        group: 2,
        feature: "segmented",
        summary: "Move between mutually exclusive views with a single floating thumb.",
        geometry: "32 pt control / recessed track",
        role: "Radio group",
        keys: "Left and Right change selection",
        code: "Segmented::from_options(mode, vec![\n    SegmentOption::new(0, \"Preview\").icon(IconName::Eye),\n    SegmentOption::new(1, \"Source\").icon(IconName::File),\n    SegmentOption::new(2, \"Inspect\").icon(IconName::Sliders),\n])\n.selection_view(\"View mode\", label_style)?",
        oxi_code: "// inspector_bar.oxi: place the Segmented switcher in a sticky context header.\npub(crate) view inspector_header(title: View, mode_segments: View) {\n    <Node theme_type={BASE} style_patch={context_bar_patch()}>\n        {title}\n        {mode_segments}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Tabs,
        name: "Tabs",
        group: 2,
        feature: "tabs",
        summary: "Keep peer destinations stable as the active pane changes.",
        geometry: "2 pt active underline",
        role: "Tab list",
        keys: "Arrows move between tabs",
        code: "Tabs::new(active_tab, vec![\n    TabItem::new(0, \"Overview\").icon(IconName::Sparkles),\n    TabItem::new(1, \"Activity\").badge(\"4\"),\n])\n.variant(TabStyleVariant::Underline)\n.view(\"Project sections\", label_style)?",
        oxi_code: "// project_tabs.oxi: pair the Tabs header bar with its reactive content slot.\npub(crate) view project_panel(tab_bar: View, active_body: View) {\n    <Node theme_type={ELEVATED} style_patch={panel_column_patch()}>\n        {tab_bar}\n        {active_body}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Palette,
        name: "CommandPalette",
        group: 2,
        feature: "productivity",
        summary: "Find a destination or run a window command without leaving the keyboard.",
        geometry: "560 pt modal / 44 pt search row",
        role: "SearchBox",
        keys: "Command+K or Ctrl+K, Enter, Esc",
        code: "CommandPalette::new(palette_open, vec![\n    CommandItem::new(\"publish\", \"Publish revision\", on_publish)\n        .group(\"Workspace\")\n        .icon(IconName::Sparkles)\n        .shortcut(\"Cmd+P\"),\n])\n.view()",
        oxi_code: "// app_root.oxi: mount CommandPalette once alongside the primary workspace shell.\npub(crate) view app_root(workspace: View, command_palette: View) {\n    <Node theme_type={CANVAS} style_patch={root_fill_patch()}>\n        {workspace}\n        {command_palette}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Field,
        name: "TextField",
        group: 3,
        feature: "text-field",
        summary: "Edit a single line with clipboard shortcuts, read-only or secure modes, IME and validation.",
        geometry: "36 pt field / 6 pt radius",
        role: "TextBox",
        keys: "Tab focuses, Cmd/Ctrl+C/X/V, Undo/Redo",
        code: "let slug = TextField::new(\"linear-studio\")\n    .read_only(false)\n    .bound_view(\"Workspace\", body_style.clone(), slug_signal);\nlet token = TextField::new(\"sk-live-8f42c9\")\n    .secure(true)\n    .view(\"API token\", body_style);",
        oxi_code: "// credentials.oxi: pair editable, read-only, or secure TextField handles with labels.\npub(crate) view token_row(token_input: View, reveal_btn: View) {\n    <Node style_patch={field_row_patch()}>\n        {token_input}\n        {reveal_btn}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Toggle,
        name: "Toggle & Checkbox",
        group: 3,
        feature: "toggle",
        summary: "Represent a persistent preference or a binary choice.",
        geometry: "16 pt check mark / 6 pt row radius",
        role: "Switch or checkbox",
        keys: "Space toggles the focused control",
        code: "let auto_save = Toggle::default()\n    .bound_view(\"Auto-save drafts\", body_style, ToggleKind::Switch, saved);\nlet line_nums = Toggle::default()\n    .bound_view(\"Show line numbers\", body_style, ToggleKind::Checkbox, numbered);",
        oxi_code: "// preferences.oxi: stack Switch and Checkbox rows on a 4-point grid.\npub(crate) view editor_preferences(auto_save: View, line_numbers: View) {\n    <Node theme_type={CARD} style_patch={prefs_card_patch()}>\n        <Text text={\"Editor preferences\"} style={section_title_style()}/>\n        {auto_save}\n        {line_numbers}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Select,
        name: "Select",
        group: 3,
        feature: "overlay",
        summary: "Choose a value from a bounded menu of labeled alternatives.",
        geometry: "32 pt trigger / 8 pt menu radius",
        role: "ComboBox",
        keys: "Arrows navigate, Enter selects, Esc closes",
        code: "Select::new(region, vec![\n    SelectOption::new(0, \"Europe (Frankfurt)\").icon(IconName::Folder),\n    SelectOption::new(1, \"Americas (Oregon)\").icon(IconName::Folder),\n])\n.label(\"Deployment region\")\n.view()",
        oxi_code: "// region_field.oxi: compose Select inside a settings row with helper copy.\npub(crate) view region_setting(region_select: View) {\n    <Node theme_type={CARD} style_patch={setting_row_patch()}>\n        <Text text={\"Deployment region\"} style={label_style()}/>\n        {region_select}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Slider,
        name: "Slider",
        group: 3,
        feature: "productivity",
        summary: "Tune a numeric quantity with pointer capture and discrete keyboard steps.",
        geometry: "1% steps / circular thumb",
        role: "Slider",
        keys: "Arrows step, Home and End reach limits",
        code: "Slider::new(storage_quota, 0.0..=100.0)\n    .step(1.0)\n    .label(\"Storage quota\")\n    .view()",
        oxi_code: "// quota_control.oxi: pair tabular readout text with the interactive Slider.\npub(crate) view quota_card(readout_text: View, quota_slider: View) {\n    <Node theme_type={CARD} style_patch={card_stack_patch()}>\n        {readout_text}\n        {quota_slider}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Chip,
        name: "FilterChip & Keycap",
        group: 4,
        feature: "toggle / button",
        summary: "Pair a selectable filter with a compact keyboard hint.",
        geometry: "26 pt chip / 6 pt chip and 4 pt keycap radii",
        role: "Checkbox",
        keys: "Space changes the filter",
        code: "let chip = FilterChip::default()\n    .bound_view(\"ERROR\", label_style, Some(palette.error), show_errors);\nlet shortcut = keycap(\"Cmd+E\");",
        oxi_code: "// filter_strip.oxi: group severity FilterChips alongside a shortcut keycap.\npub(crate) view filter_bar(warn_chip: View, error_chip: View, shortcut: View) {\n    <Node theme_type={BASE} style_patch={filter_row_patch()}>\n        {warn_chip}\n        {error_chip}\n        {shortcut}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Image,
        name: "ImageFit & Mask",
        group: 4,
        feature: "core",
        summary: "Preserve image identity while varying crop, scale and mask.",
        geometry: "Rounded clip / intrinsic image ratio",
        role: "Image",
        keys: "Use the fit selector with arrows",
        code: "let preview = image(bitmap)\n    .fit(ImageFit::Cover)\n    .build()\n    .style_patch(StylePatch::layout(LayoutPatch::new().size(Points(160.0), Points(96.0)))\n        .with_radii(CornerRadii::uniform(8.0)));",
        oxi_code: "// media_card.oxi: embed a Cover-clipped ImageView inside a bordered card.\npub(crate) view attachment_card(thumbnail: View, caption: View) {\n    <Node theme_type={CARD} style_patch={media_card_patch()}>\n        {thumbnail}\n        {caption}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Virtual,
        name: "VirtualList & Table",
        group: 4,
        feature: "collection",
        summary: "Browse thousands of keyed records with bounded retained row work.",
        geometry: "30 pt rows / two-row overscan",
        role: "List and table",
        keys: "Wheel scrolls, End reaches the last row",
        code: "let mut list = VirtualList::new(30.0, 2)?;\nlist.set_rows(1..=5_000)?;\n// Reconcile only the visible slice + overscan on viewport scroll.",
        oxi_code: "// log_pane.oxi: persistent shell hosts the VirtualList / VirtualTable viewport.\npub(crate) view collection_pane(sticky_header: View, virtual_viewport: View) {\n    <Node theme_type={ELEVATED} style_patch={collection_shell_patch()}>\n        {sticky_header}\n        {virtual_viewport}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Menu,
        name: "Dropdown & ContextMenu",
        group: 5,
        feature: "overlay",
        summary: "Expose the same commands at a toolbar anchor or pointer location.",
        geometry: "8 pt menu radius / 1 pt border",
        role: "Menu",
        keys: "Secondary click opens, Esc dismisses",
        code: "DropdownMenu::new(trigger_btn, vec![\n    MenuEntry::item(\"Duplicate\", on_duplicate).icon(IconName::Copy).shortcut(\"Cmd+D\"),\n    MenuEntry::separator(),\n    MenuEntry::item(\"Archive\", on_archive).destructive(true),\n])\n.view()",
        oxi_code: "// document_card.oxi: wrap a card in ContextMenu or mount a DropdownMenu trigger.\npub(crate) view document_header(title: View, actions_dropdown: View) {\n    <Node theme_type={ELEVATED} style_patch={doc_header_patch()}>\n        {title}\n        {actions_dropdown}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Tooltip,
        name: "Tooltip",
        group: 5,
        feature: "overlay",
        summary: "Explain an unfamiliar command at its anchor on hover or focus.",
        geometry: "Compact anchored surface",
        role: "Tooltip",
        keys: "Tab to reveal, Esc dismisses",
        code: "Tooltip::new(inspect_button, \"Inspect retained layer bounds\")\n    .shortcut(\"Cmd+I\")\n    .placement(AnchorPlacement::Top)\n    .view()",
        oxi_code: "// icon_toolbar.oxi: wrap compact icon controls in Tooltip helpers before mounting.\npub(crate) view inspect_strip(inspect_with_tip: View, export_with_tip: View) {\n    <Node theme_type={TOOLBAR} style_patch={compact_strip_patch()}>\n        {inspect_with_tip}\n        {export_with_tip}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Dialog,
        name: "Dialog",
        group: 5,
        feature: "productivity",
        summary: "Interrupt a workflow for an explicit decision and restore focus on dismissal.",
        geometry: "10 pt radius / modal scrim",
        role: "Dialog",
        keys: "Tab cycles actions, Esc dismisses",
        code: "Dialog::new(dialog_open, \"Archive revision?\", body_copy)\n    .description(\"Archived snapshots remain restorable for 30 days.\")\n    .footer(dialog_actions)\n    .view()",
        oxi_code: "// modal_host.oxi: declare modal body structure cleanly with an inline or module view.\npub(crate) view archive_dialog_body(summary: View, warning_banner: View) {\n    <Node style_patch={dialog_body_patch()}>\n        {summary}\n        {warning_banner}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Progress,
        name: "Progress & Toast",
        group: 5,
        feature: "productivity",
        summary: "Report progress inline and acknowledge the result without blocking work.",
        geometry: "6 pt track / bottom-right notification",
        role: "ProgressBar and status",
        keys: "Tab reaches toast actions",
        code: "let bar = Progress::determinate(upload_fraction).view();\ntoasts.push(ToastSpec::new(\"Revision published\")\n    .tone(ToastTone::Success)\n    .action(\"Undo\", on_undo))?;",
        oxi_code: "// status_shell.oxi: mount ToastHost once at the window root above workspace content.\npub(crate) view window_with_toasts(workspace: View, toast_host: View) {\n    <Node theme_type={CANVAS} style_patch={root_fill_patch()}>\n        {workspace}\n        {toast_host}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Radio,
        group: 3,
        name: "RadioGroup & Tri-State",
        feature: "toggle",
        summary: "Coordinate exclusive choices and partially selected groups.",
        geometry: "Two orientations",
        role: "Radio group",
        keys: "Arrows choose an option",
        code: "RadioGroup::new(mode, options).view(style)?",
        oxi_code: "pub(crate) view delivery_settings(heading: View, control: View, delivery_status: View) {\n    <Node theme_type={\"card\"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>\n        {heading}\n        {control}\n        {delivery_status}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::TextArea,
        group: 3,
        name: "TextArea",
        feature: "text-field",
        summary: "Edit or inspect multiline notes with read-only mode and atomic max_chars paste limits.",
        geometry: "96 pt editor / live counter",
        role: "Text box",
        keys: "Enter newline, Cmd/Ctrl+C/X/V & Undo",
        code: "TextArea::new(\"\")\n    .max_chars(Some(120))\n    .show_character_count(true)\n    .read_only(false)\n    .bound_view(\"Notes\", style, notes_signal)",
        oxi_code: "pub(crate) view release_notes(toolbar: View, notes: View) {\n    <Node theme_type={\"card\"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>\n        {toolbar}\n        {notes}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::NumberInput,
        group: 3,
        name: "NumberInput",
        feature: "text-field",
        summary: "Adjust dimensions with bounded steps and decimal precision.",
        geometry: "Decimal step",
        role: "Spin button",
        keys: "Arrows step the value",
        code: "NumberInput::new(width, 0.0..=100.0).unit(\"px\").view(style)",
        oxi_code: "pub(crate) view dimensions(heading: View, width: View, range_hint: View) {\n    <Node theme_type={\"card\"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>\n        {heading}\n        {width}\n        {range_hint}\n    </Node>\n}",
    },
    Entry {
        kind: Kind::Tree,
        group: 4,
        name: "TreeView",
        feature: "tree",
        summary: "Explore crate modules with independent focus and selection.",
        geometry: "28 pt rows",
        role: "Tree",
        keys: "Arrows navigate, Enter selects",
        code: "TreeView::new(roots, selected).default_expanded([\"src\"]).view(style)",
        oxi_code: "pub(crate) view workspace(heading: View, outline: View, selection_status: View) {\n    <Node theme_type={\"card\"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>\n        {heading}\n        {outline}\n        {selection_status}\n    </Node>\n}",
    },
];
impl Kind {
    pub(crate) const fn entry(self) -> &'static Entry {
        &ENTRIES[self as usize]
    }
}
impl Page {
    pub(crate) fn portal(self) -> Portal {
        match self {
            Self::Design(_) => Portal::Design,
            Self::Overview | Self::Detail(_) => Portal::Components,
            Self::Compositing(_) => Portal::Compositing,
            Self::DevTools(_) => Portal::DevTools,
            Self::Extension(_) => Portal::Extensions,
            Self::Pattern(_) => Portal::Patterns,
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Design(i) => DESIGN[i],
            Self::Overview => "Component Overview",
            Self::Detail(k) => k.entry().name,
            Self::Compositing(p) => p.title(crate::i18n::Locale::En),
            Self::DevTools(p) => p.title(crate::i18n::Locale::En),
            Self::Extension(i) => EXTENSIONS[i],
            Self::Pattern(i) => PATTERNS[i],
        }
    }
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        (0..DESIGN.len())
            .map(Self::Design)
            .chain([Self::Overview])
            .chain(ENTRIES.iter().map(|e| Self::Detail(e.kind)))
            .chain((0..EXTENSIONS.len()).map(Self::Extension))
            .chain(Showcase::ALL.map(Self::Compositing))
            .chain(DevTool::ALL.map(Self::DevTools))
            .chain((0..PATTERNS.len()).map(Self::Pattern))
    }
}
impl Portal {
    pub(crate) fn home(self) -> Page {
        match self {
            Self::Design => Page::Design(0),
            Self::Components => Page::Overview,
            Self::Extensions => Page::Extension(0),
            Self::Compositing => Page::Compositing(Showcase::Viewport),
            Self::DevTools => Page::DevTools(DevTool::Inspector),
            Self::Patterns => Page::Pattern(0),
        }
    }
}
impl Entry {
    pub(crate) fn matches(&self, query: &str) -> bool {
        let zh = crate::i18n::Locale::Zh;
        [
            self.name,
            GROUPS[self.group],
            self.feature,
            self.summary,
            zh.kind_title(self.kind),
            zh.group_title(self.group),
            zh.kind_summary(self.kind),
        ]
        .iter()
        .any(|s| s.to_lowercase().contains(query))
    }
}
