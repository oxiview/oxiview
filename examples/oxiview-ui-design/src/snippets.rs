//! Self-contained, import-complete Rust and `.oxi` code examples for every catalog component.

use crate::catalog::Kind;

pub(crate) const fn full_rust(kind: Kind) -> &'static str {
    match kind {
        Kind::Radio => RADIO_RUST,
        Kind::Tree => TREE_RUST,
        Kind::TextArea => TEXT_AREA_RUST,
        Kind::NumberInput => NUMBER_INPUT_RUST,
        Kind::Button => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, UiError, View, node, signal};

pub fn build_action_bar() -> Result<View, UiError> {
    let loading = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let label_style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);

    let publish_btn = Button::default();
    let publish = publish_btn.primary_view("Publish", label_style.clone(), move || {
        let _ = loading.set(true);
    });
    let publish = publish_btn.bind_loading(publish, loading);
    let reset = Button::default().view("Reset", label_style, move || {
        let _ = loading.set(false);
    });

    Ok(node()
        .style_patch(StylePatch::layout(
            LayoutPatch::row(Points(8.0)).padding(Edges::all(Points(12.0))),
        ))
        .child(publish)
        .child(reset))
}"#
        }
        Kind::Icon => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Icon, IconName, IconTone, View, node, text};

pub fn build_suggestion_badge() -> View {
    let icon = Icon::new(IconName::Sparkles)
        .size(16.0)
        .tone(IconTone::Accent)
        .label("Automated suggestion")
        .view();
    let caption = text(
        "Optical centerline",
        linear_text_style(TypeRole::LabelSm, LinearPalette::light().text_primary),
    );
    node()
        .style_patch(StylePatch::layout(
            LayoutPatch::row(Points(6.0)).align_items(Alignment::Center),
        ))
        .children([icon, caption])
}"#
        }
        Kind::Typography => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::{ InlineView, RichText, linear_text_style, rich_text_inlines };
use oxiview::{View, keycap};

pub fn build_shortcut_paragraph() -> View {
    let body_style = linear_text_style(TypeRole::BodyMd, LinearPalette::light().text_primary);
    rich_text_inlines(
        RichText::plain("Press  to run workspace diagnostics."),
        body_style,
        vec![InlineView::new(6, keycap("Enter"))],
    )
    .selectable(true)
}"#
        }
        Kind::Flex => {
            r#"use oxiview::style::{Alignment, Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::{View, node};

pub fn build_toolbar_row(leading: View, detail: View, trailing: View) -> View {
    node()
        .theme_type("surface")
        .style_patch(StylePatch::layout(
            LayoutPatch::row(Points(12.0))
                .align_items(Alignment::Center)
                .padding(Edges::symmetric(Points(16.0), Points(12.0))),
        ))
        .children([leading, detail, trailing])
}"#
        }
        _ => full_rust_nav(kind),
    }
}

const fn full_rust_nav(kind: Kind) -> &'static str {
    match kind {
        Kind::Split => {
            r#"use oxiview::{SplitPane, UiError, View, signal};

pub fn build_workspace_split(sidebar_view: View, editor_view: View) -> Result<View, UiError> {
    let split_ratio = signal(0.24).map_err(|e| UiError::View(e.to_string()))?;
    Ok(SplitPane::horizontal(split_ratio, sidebar_view, editor_view)
        .min_first(180.0)
        .min_second(360.0)
        .default_ratio(0.24)
        .label("Workspace panes")
        .view())
}"#
        }
        Kind::Scroll => {
            r#"use oxiview::style::{LayoutPatch, Length::Points, StylePatch};
use oxiview::{ScrollArea, UiError, View, node};

pub fn build_scrollable_notes(rows: Vec<View>) -> Result<View, UiError> {
    let document_column = node()
        .style_patch(StylePatch::layout(LayoutPatch::column(Points(6.0))))
        .children(rows);
    Ok(ScrollArea::default()
        .vertical("Release notes", document_column)?
        .style_patch(StylePatch::layout(LayoutPatch::new().height(Points(240.0)))))
}"#
        }
        Kind::Segments => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{IconName, SegmentOption, Segmented, UiError, View, signal};

pub fn build_mode_switcher() -> Result<View, UiError> {
    let mode = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    let label_style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    Segmented::from_options(
        mode,
        vec![
            SegmentOption::new(0, "Preview").icon(IconName::Eye),
            SegmentOption::new(1, "Source").icon(IconName::File),
            SegmentOption::new(2, "Inspect").icon(IconName::Sliders),
        ],
    )
    .selection_view("View mode", label_style)
}"#
        }
        Kind::Tabs => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{IconName, TabItem, TabStyleVariant, Tabs, UiError, View, signal};

pub fn build_project_tabs() -> Result<View, UiError> {
    let active_tab = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    let label_style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    Tabs::new(
        active_tab,
        vec![
            TabItem::new(0, "Overview").icon(IconName::Sparkles),
            TabItem::new(1, "Activity").badge("4"),
        ],
    )
    .variant(TabStyleVariant::Underline)
    .view("Project sections", label_style)
}"#
        }
        Kind::Palette => {
            r#"use oxiview::{CommandItem, CommandPalette, IconName, UiError, View, signal};

pub fn build_command_palette(on_publish: impl Fn() + 'static) -> Result<View, UiError> {
    let palette_open = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    Ok(CommandPalette::new(
        palette_open,
        vec![
            CommandItem::new("publish", "Publish revision", on_publish)
                .group("Workspace")
                .icon(IconName::Sparkles)
                .shortcut("Cmd+P"),
        ],
    )
    .view())
}"#
        }
        _ => full_rust_inputs(kind),
    }
}

const fn full_rust_inputs(kind: Kind) -> &'static str {
    match kind {
        Kind::Field => FIELD_RUST,
        Kind::Toggle => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Toggle, ToggleKind, UiError, View, node, signal};

pub fn build_preference_toggles() -> Result<View, UiError> {
    let saved = signal(true).map_err(|e| UiError::View(e.to_string()))?;
    let numbered = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);

    let auto_save = Toggle::default().bound_view("Auto-save drafts", style.clone(), ToggleKind::Switch, saved);
    let line_nums = Toggle::default().bound_view("Show line numbers", style, ToggleKind::Checkbox, numbered);
    Ok(node()
        .style_patch(StylePatch::layout(LayoutPatch::column(Points(10.0))))
        .children([auto_save, line_nums]))
}"#
        }
        Kind::Select => {
            r#"use oxiview::{IconName, Select, SelectOption, UiError, View, signal};

pub fn build_region_select() -> Result<View, UiError> {
    let region = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    Ok(Select::new(
        region,
        vec![
            SelectOption::new(0, "Europe (Frankfurt)").icon(IconName::Folder),
            SelectOption::new(1, "Americas (Oregon)").icon(IconName::Folder),
        ],
    )
    .label("Deployment region")
    .view())
}"#
        }
        Kind::Slider => {
            r#"use oxiview::{Slider, UiError, View, signal};

pub fn build_quota_slider() -> Result<View, UiError> {
    let storage_quota = signal(40.0_f64).map_err(|e| UiError::View(e.to_string()))?;
    Ok(Slider::new(storage_quota, 0.0..=100.0)
        .step(1.0)
        .label("Storage quota")
        .view())
}"#
        }
        Kind::Chip => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{FilterChip, UiError, View, keycap, node, signal};

pub fn build_filter_row() -> Result<View, UiError> {
    let show_errors = signal(true).map_err(|e| UiError::View(e.to_string()))?;
    let palette = LinearPalette::light();
    let label_style = linear_text_style(TypeRole::LabelLg, palette.text_primary);
    let chip = FilterChip::default().bound_view("Errors", label_style, Some(palette.error), show_errors);
    Ok(node()
        .style_patch(StylePatch::layout(
            LayoutPatch::row(Points(8.0)).align_items(Alignment::Center),
        ))
        .children([chip, keycap("Space")]))
}"#
        }
        Kind::Image => {
            r#"use oxiview::style::{LayoutPatch, Length::Points, StylePatch};
use oxiview::{CornerRadii, ImageFit, PixelSize, RgbaImage, UiError, View, image};

pub fn build_cover_thumbnail(pixels: Vec<u8>, width: u32, height: u32) -> Result<View, UiError> {
    let bitmap = RgbaImage::new(PixelSize { width, height }, pixels)
        .map_err(|e| UiError::View(e.to_string()))?;
    Ok(image(bitmap)
        .fit(ImageFit::Cover)
        .build()
        .style_patch(
            StylePatch::layout(LayoutPatch::new().size(Points(168.0), Points(100.0)))
                .with_radii(CornerRadii::uniform(8.0)),
        ))
}"#
        }
        _ => full_rust_overlays(kind),
    }
}

const fn full_rust_overlays(kind: Kind) -> &'static str {
    match kind {
        Kind::Virtual => {
            r#"use oxiview::{ScrollArea, Size, UiError, View, VirtualList, node, text};

pub fn build_virtual_log() -> Result<View, UiError> {
    let area = ScrollArea::default();
    let mut list = VirtualList::new(30.0, 2).map_err(|e| UiError::View(e.to_string()))?;
    list.set_rows(1..=5_000).map_err(|e| UiError::View(e.to_string()))?;
    let content = node().on_setup(move |tree, id| {
        tree.set_scroll_content_extent(id, Size::new(0.0, list.total_height()))?;
        tree.add_scroll_listener(id, move |state, tree| {
            list.reconcile(tree, id, state.offset.y(), state.viewport, |row| {
                text(format!("Record #{:04}", row.key), Default::default())
            })
            .map_err(|e| UiError::View(e.to_string()))?;
            Ok(())
        })
    });
    area.virtual_vertical("5,000 records", content)
}"#
        }
        Kind::Menu => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Button, DropdownMenu, IconName, MenuEntry, View};

pub fn build_actions_menu(on_duplicate: impl Fn() + 'static, on_archive: impl Fn() + 'static) -> View {
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let trigger = Button::default().view("Actions", style, || {});
    DropdownMenu::new(
        trigger,
        vec![
            MenuEntry::item("Duplicate", on_duplicate).icon(IconName::Copy).shortcut("⌘D"),
            MenuEntry::separator(),
            MenuEntry::item("Archive", on_archive).destructive(true),
        ],
    )
    .view()
}"#
        }
        Kind::Tooltip => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{AnchorPlacement, Button, Tooltip, View};

pub fn build_inspect_button(on_inspect: impl FnMut() + 'static) -> View {
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let target = Button::default().view("Inspect layer", style, on_inspect);
    Tooltip::new(target, "Inspect retained layer bounds")
        .shortcut("Enter")
        .placement(AnchorPlacement::Top)
        .view()
}"#
        }
        Kind::Dialog => {
            r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Button, Dialog, UiError, View, signal, text};

pub fn build_archive_dialog() -> Result<View, UiError> {
    let dialog_open = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let body_style = linear_text_style(TypeRole::BodyMd, LinearPalette::light().text_secondary);
    let label_style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let close = dialog_open;
    let cancel = Button::default().view("Cancel", label_style, move || {
        let _ = close.set(false);
    });
    Ok(Dialog::new(dialog_open, "Archive revision?", text("Snapshots remain restorable.", body_style))
        .footer(cancel)
        .view())
}"#
        }
        Kind::Progress => {
            r#"use oxiview::style::{LayoutPatch, Length::Points, StylePatch};
use oxiview::{Progress, ToastHost, ToastQueue, ToastSpec, ToastTone, UiError, View, node, signal};

pub fn build_progress_with_toasts() -> Result<(View, ToastQueue), UiError> {
    let fraction = signal(0.45_f64).map_err(|e| UiError::View(e.to_string()))?;
    let toasts = ToastQueue::new().map_err(|e| UiError::View(e.to_string()))?;
    toasts
        .push(ToastSpec::new("Revision published").tone(ToastTone::Success))
        .map_err(|e| UiError::View(e.to_string()))?;
    let root = node()
        .style_patch(StylePatch::layout(LayoutPatch::column(Points(12.0))))
        .child(Progress::determinate(fraction).view())
        .child(ToastHost::new(toasts.clone()).view());
    Ok((root, toasts))
}"#
        }
        _ => "",
    }
}

pub(crate) const fn full_oxi(kind: Kind) -> &'static str {
    match kind {
        Kind::Radio => RADIO_OXI,
        Kind::Tree => TREE_OXI,
        Kind::TextArea => TEXT_AREA_OXI,
        Kind::NumberInput => NUMBER_INPUT_OXI,
        Kind::Button => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Button, View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(actions);

pub fn mount_actions(on_publish: impl FnMut() + 'static, on_reset: impl FnMut() + 'static) -> View {
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let publish = Button::default().primary_view("Publish", style.clone(), on_publish);
    let reset = Button::default().view("Reset", style, on_reset);
    actions::action_bar(publish, reset)
}

// --- src/actions.oxi ---
use crate::oxi_theme::types::FOOTER;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view action_bar(publish_btn: View, reset_btn: View) {
    <Node theme_type={FOOTER} style_patch={StylePatch::layout(LayoutPatch::row(Points(8.0)))}>
        {publish_btn}
        {reset_btn}
    </Node>
}"#
        }
        Kind::Typography => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::{InlineView, RichText, linear_text_style, rich_text_inlines};
use oxiview::{View, keycap, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(article);

pub fn mount_article() -> View {
    let body = linear_text_style(TypeRole::BodyMd, LinearPalette::light().text_primary);
    let hint = rich_text_inlines(
        RichText::plain("Press  to run diagnostics."),
        body,
        vec![InlineView::new(6, keycap("Enter"))],
    );
    article::article_header(hint)
}

// --- src/article.oxi ---
use crate::oxi_theme::types::ELEVATED;
use oxiview::View;
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::{TextStyle, linear_text_style};

pub(crate) view article_header(shortcut_hint: View) {
    <Node theme_type={ELEVATED}>
        <Text text={"Diagnostics"} style={headline_style()}/>
        {shortcut_hint}
    </Node>
}

fn headline_style() -> TextStyle {
    linear_text_style(TypeRole::HeadlineMd, LinearPalette::light().text_primary)
}"#
        }
        _ => full_oxi_shared(kind),
    }
}

const fn full_oxi_shared(kind: Kind) -> &'static str {
    match kind {
        Kind::Icon => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Icon, IconName, IconTone, View, oxi_module, oxi_theme, text};

oxi_theme!();
oxi_module!(status_badge);

pub fn mount_badge() -> View {
    let icon = Icon::new(IconName::Sparkles).size(16.0).tone(IconTone::Accent).view();
    let label = text("Ready", linear_text_style(TypeRole::LabelSm, LinearPalette::light().text_primary));
    status_badge::suggestion_chip(icon, label)
}

// --- src/status_badge.oxi ---
use crate::oxi_theme::types::CHIP;
use oxiview::View;
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};

pub(crate) view suggestion_chip(sparkles_icon: View, title: View) {
    <Node theme_type={CHIP} style_patch={StylePatch::layout(LayoutPatch::row(Points(6.0)).align_items(Alignment::Center))}>
        {sparkles_icon}
        {title}
    </Node>
}"#
        }
        Kind::Flex => {
            r#"// --- src/main.rs ---
use oxiview::{View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(toolbar);

pub fn mount_toolbar(leading: View, detail: View, trailing: View) -> View {
    toolbar::toolbar_row(leading, detail, trailing)
}

// --- src/toolbar.oxi ---
use crate::oxi_theme::types::TOOLBAR;
use oxiview::View;
use oxiview::style::{Alignment, Edges, LayoutStyle, Length::Points as px, StylePatch};

pub(crate) view toolbar_row(leading: View, detail: View, trailing: View) {
    <Node theme_type={TOOLBAR} style_patch={StylePatch::layout(toolbar().layout)}>
        {leading}
        {detail}
        {trailing}
    </Node>
}

style toolbar() {
    layout: LayoutStyle {
        height: px(48.0),
        align_items: Alignment::Center,
        padding: Edges::symmetric(px(16.0), px(0.0)),
        column_gap: px(12.0),
        ..LayoutStyle::default()
    },
}"#
        }
        Kind::Split => {
            r#"// --- src/main.rs ---
use oxiview::{SplitPane, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(workbench);

pub fn mount_workbench(header: View, nav: View, editor: View, status: View) -> Result<View, UiError> {
    let ratio = signal(0.22).map_err(|e| UiError::View(e.to_string()))?;
    let split = SplitPane::horizontal(ratio, nav, editor).min_first(180.0).view();
    Ok(workbench::workbench_shell(header, split, status))
}

// --- src/workbench.oxi ---
use crate::oxi_theme::types::CANVAS;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view workbench_shell(header: View, split_workspace: View, status: View) {
    <Node theme_type={CANVAS} style_patch={StylePatch::layout(LayoutPatch::column(Points(0.0)))}>
        {header}
        {split_workspace}
        {status}
    </Node>
}"#
        }
        _ => full_oxi_nav(kind),
    }
}

const fn full_oxi_nav(kind: Kind) -> &'static str {
    match kind {
        Kind::Scroll => {
            r#"// --- src/main.rs ---
use oxiview::{ScrollArea, UiError, View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(reader);

pub fn mount_reader(toolbar: View, body: View) -> Result<View, UiError> {
    let scroll = ScrollArea::default().vertical("Document", body)?;
    Ok(reader::reader_pane(toolbar, scroll))
}

// --- src/reader.oxi ---
use crate::oxi_theme::types::ELEVATED;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view reader_pane(toolbar: View, scroll_document: View) {
    <Node theme_type={ELEVATED} style_patch={StylePatch::layout(LayoutPatch::column(Points(0.0)))}>
        {toolbar}
        {scroll_document}
    </Node>
}"#
        }
        Kind::Segments => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Segmented, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(inspector_bar);

pub fn mount_header(title: View) -> Result<View, UiError> {
    let mode = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let segments = Segmented::new(mode, 0, "Preview", 1, "Inspect").selection_view("Mode", style)?;
    Ok(inspector_bar::inspector_header(title, segments))
}

// --- src/inspector_bar.oxi ---
use crate::oxi_theme::types::BASE;
use oxiview::View;
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};

pub(crate) view inspector_header(title: View, mode_segments: View) {
    <Node theme_type={BASE} style_patch={StylePatch::layout(LayoutPatch::row(Points(12.0)).align_items(Alignment::Center))}>
        {title}
        {mode_segments}
    </Node>
}"#
        }
        Kind::Tabs => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{TabItem, Tabs, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(project_tabs);

pub fn mount_tabs(active_body: View) -> Result<View, UiError> {
    let tab = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let bar = Tabs::new(tab, vec![TabItem::new(0, "Overview"), TabItem::new(1, "Activity")])
        .view("Sections", style)?;
    Ok(project_tabs::project_panel(bar, active_body))
}

// --- src/project_tabs.oxi ---
use crate::oxi_theme::types::ELEVATED;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view project_panel(tab_bar: View, active_body: View) {
    <Node theme_type={ELEVATED} style_patch={StylePatch::layout(LayoutPatch::column(Points(12.0)))}>
        {tab_bar}
        {active_body}
    </Node>
}"#
        }
        _ => full_oxi_entry(kind),
    }
}

const fn full_oxi_entry(kind: Kind) -> &'static str {
    match kind {
        Kind::Palette => {
            r#"// --- src/main.rs ---
use oxiview::{CommandItem, CommandPalette, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(app_root);

pub fn mount_root(workspace: View) -> Result<View, UiError> {
    let open = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let palette = CommandPalette::new(open, vec![CommandItem::new("home", "Go Home", || {})]).view();
    Ok(app_root::app_root(workspace, palette))
}

// --- src/app_root.oxi ---
use crate::oxi_theme::types::CANVAS;
use oxiview::View;

pub(crate) view app_root(workspace: View, command_palette: View) {
    <Node theme_type={CANVAS}>
        {workspace}
        {command_palette}
    </Node>
}"#
        }
        Kind::Field => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{TextField, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(credentials);

pub fn mount_credentials(reveal_btn: View) -> Result<View, UiError> {
    let slug = signal(String::from("studio-main")).map_err(|e| UiError::View(e.to_string()))?;
    let body = linear_text_style(TypeRole::BodyMd, LinearPalette::light().text_primary);
    let endpoint = TextField::new("https://eu.oxiview.app/studio-main")
        .read_only(true)
        .bound_view("Endpoint", body.clone(), slug);
    let token = TextField::new("sk-live-8f42c9")
        .secure(true)
        .view("API token", body);
    Ok(credentials::credential_form(endpoint, token, reveal_btn))
}

// --- src/credentials.oxi ---
use oxiview::View;
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};

pub(crate) view credential_form(endpoint_input: View, token_input: View, reveal_btn: View) {
    <Node style_patch={StylePatch::layout(LayoutPatch::column(Points(10.0)))}>
        {endpoint_input}
        <Node style_patch={StylePatch::layout(LayoutPatch::row(Points(8.0)).align_items(Alignment::Center))}>
            {token_input}
            {reveal_btn}
        </Node>
    </Node>
}"#
        }
        Kind::Toggle => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{Toggle, ToggleKind, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(preferences);

pub fn mount_preferences() -> Result<View, UiError> {
    let saved = signal(true).map_err(|e| UiError::View(e.to_string()))?;
    let numbered = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let style = linear_text_style(TypeRole::LabelLg, LinearPalette::light().text_primary);
    let a = Toggle::default().bound_view("Auto-save", style.clone(), ToggleKind::Switch, saved);
    let b = Toggle::default().bound_view("Line numbers", style, ToggleKind::Checkbox, numbered);
    Ok(preferences::editor_preferences(a, b))
}

// --- src/preferences.oxi ---
use crate::oxi_theme::types::CARD;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view editor_preferences(auto_save: View, line_numbers: View) {
    <Node theme_type={CARD} style_patch={StylePatch::layout(LayoutPatch::column(Points(10.0)))}>
        {auto_save}
        {line_numbers}
    </Node>
}"#
        }
        _ => full_oxi_inputs(kind),
    }
}

const fn full_oxi_inputs(kind: Kind) -> &'static str {
    match kind {
        Kind::Select => {
            r#"// --- src/main.rs ---
use oxiview::{Select, SelectOption, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(region_field);

pub fn mount_region() -> Result<View, UiError> {
    let region = signal(0usize).map_err(|e| UiError::View(e.to_string()))?;
    let select = Select::new(region, vec![SelectOption::new(0, "Europe"), SelectOption::new(1, "Americas")])
        .label("Region")
        .view();
    Ok(region_field::region_setting(select))
}

// --- src/region_field.oxi ---
use crate::oxi_theme::types::CARD;
use oxiview::View;
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::{TextStyle, linear_text_style};

pub(crate) view region_setting(region_select: View) {
    <Node theme_type={CARD}>
        <Text text={"Deployment region"} style={label_style()}/>
        {region_select}
    </Node>
}

fn label_style() -> TextStyle {
    linear_text_style(TypeRole::LabelSm, LinearPalette::light().text_primary)
}"#
        }
        Kind::Slider => {
            r#"// --- src/main.rs ---
use oxiview::{Slider, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(quota_control);

pub fn mount_quota(readout_text: View) -> Result<View, UiError> {
    let quota = signal(40.0_f64).map_err(|e| UiError::View(e.to_string()))?;
    let slider = Slider::new(quota, 0.0..=100.0).step(5.0).label("Quota").view();
    Ok(quota_control::quota_card(readout_text, slider))
}

// --- src/quota_control.oxi ---
use crate::oxi_theme::types::CARD;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view quota_card(readout_text: View, quota_slider: View) {
    <Node theme_type={CARD} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {readout_text}
        {quota_slider}
    </Node>
}"#
        }
        Kind::Chip => {
            r#"// --- src/main.rs ---
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::text::linear_text_style;
use oxiview::{FilterChip, UiError, View, keycap, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(filter_strip);

pub fn mount_filters() -> Result<View, UiError> {
    let errs = signal(true).map_err(|e| UiError::View(e.to_string()))?;
    let p = LinearPalette::light();
    let style = linear_text_style(TypeRole::LabelLg, p.text_primary);
    let error_chip = FilterChip::default().bound_view("Errors", style, Some(p.error), errs);
    Ok(filter_strip::filter_bar(error_chip, keycap("Space")))
}

// --- src/filter_strip.oxi ---
use crate::oxi_theme::types::BASE;
use oxiview::View;
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};

pub(crate) view filter_bar(error_chip: View, shortcut: View) {
    <Node theme_type={BASE} style_patch={StylePatch::layout(LayoutPatch::row(Points(8.0)).align_items(Alignment::Center))}>
        {error_chip}
        {shortcut}
    </Node>
}"#
        }
        _ => full_oxi_media(kind),
    }
}

const fn full_oxi_media(kind: Kind) -> &'static str {
    match kind {
        Kind::Image => {
            r#"// --- src/main.rs ---
use oxiview::{ImageFit, RgbaImage, View, image, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(media_card);

pub fn mount_media(bitmap: RgbaImage, caption: View) -> View {
    let thumb = image(bitmap).fit(ImageFit::Cover).build();
    media_card::attachment_card(thumb, caption)
}

// --- src/media_card.oxi ---
use crate::oxi_theme::types::CARD;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view attachment_card(thumbnail: View, caption: View) {
    <Node theme_type={CARD} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {thumbnail}
        {caption}
    </Node>
}"#
        }
        Kind::Virtual => {
            r#"// --- src/main.rs ---
use oxiview::{ScrollArea, UiError, View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(log_pane);

pub fn mount_collection(sticky_header: View, virtual_content: View) -> Result<View, UiError> {
    let viewport = ScrollArea::default().virtual_vertical("Records", virtual_content)?;
    Ok(log_pane::collection_pane(sticky_header, viewport))
}

// --- src/log_pane.oxi ---
use crate::oxi_theme::types::ELEVATED;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view collection_pane(sticky_header: View, virtual_viewport: View) {
    <Node theme_type={ELEVATED} style_patch={StylePatch::layout(LayoutPatch::column(Points(0.0)))}>
        {sticky_header}
        {virtual_viewport}
    </Node>
}"#
        }
        Kind::Menu => {
            r#"// --- src/main.rs ---
use oxiview::{DropdownMenu, MenuEntry, View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(document_card);

pub fn mount_doc_header(title: View, trigger: View) -> View {
    let menu = DropdownMenu::new(trigger, vec![MenuEntry::item("Archive", || {})]).view();
    document_card::document_header(title, menu)
}

// --- src/document_card.oxi ---
use crate::oxi_theme::types::ELEVATED;
use oxiview::View;
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};

pub(crate) view document_header(title: View, actions_dropdown: View) {
    <Node theme_type={ELEVATED} style_patch={StylePatch::layout(LayoutPatch::row(Points(8.0)).align_items(Alignment::Center))}>
        {title}
        {actions_dropdown}
    </Node>
}"#
        }
        _ => full_oxi_overlays(kind),
    }
}

const fn full_oxi_overlays(kind: Kind) -> &'static str {
    match kind {
        Kind::Tooltip => {
            r#"// --- src/main.rs ---
use oxiview::{Tooltip, View, oxi_module, oxi_theme};

oxi_theme!();
oxi_module!(icon_toolbar);

pub fn mount_strip(inspect_btn: View, export_btn: View) -> View {
    let a = Tooltip::new(inspect_btn, "Inspect layer").shortcut("Enter").view();
    let b = Tooltip::new(export_btn, "Export scene").shortcut("⌘E").view();
    icon_toolbar::inspect_strip(a, b)
}

// --- src/icon_toolbar.oxi ---
use crate::oxi_theme::types::TOOLBAR;
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view inspect_strip(inspect_with_tip: View, export_with_tip: View) {
    <Node theme_type={TOOLBAR} style_patch={StylePatch::layout(LayoutPatch::row(Points(6.0)))}>
        {inspect_with_tip}
        {export_with_tip}
    </Node>
}"#
        }
        Kind::Dialog => {
            r#"// --- src/main.rs ---
use oxiview::{Dialog, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(modal_host);

pub fn mount_dialog(summary: View, warning: View, footer: View) -> Result<View, UiError> {
    let open = signal(false).map_err(|e| UiError::View(e.to_string()))?;
    let body = modal_host::archive_dialog_body(summary, warning);
    Ok(Dialog::new(open, "Archive revision?", body).footer(footer).view())
}

// --- src/modal_host.oxi ---
use oxiview::View;
use oxiview::style::{LayoutPatch, Length::Points, StylePatch};

pub(crate) view archive_dialog_body(summary: View, warning_banner: View) {
    <Node style_patch={StylePatch::layout(LayoutPatch::column(Points(10.0)))}>
        {summary}
        {warning_banner}
    </Node>
}"#
        }
        _ => {
            r#"// --- src/main.rs ---
use oxiview::{Progress, ToastHost, ToastQueue, UiError, View, oxi_module, oxi_theme, signal};

oxi_theme!();
oxi_module!(status_shell);

pub fn mount_status_shell() -> Result<View, UiError> {
    let fraction = signal(0.5_f64).map_err(|e| UiError::View(e.to_string()))?;
    let toasts = ToastQueue::new().map_err(|e| UiError::View(e.to_string()))?;
    Ok(status_shell::window_with_toasts(
        Progress::determinate(fraction).view(),
        ToastHost::new(toasts).view(),
    ))
}

// --- src/status_shell.oxi ---
use crate::oxi_theme::types::CANVAS;
use oxiview::View;

pub(crate) view window_with_toasts(workspace: View, toast_host: View) {
    <Node theme_type={CANVAS}>
        {workspace}
        {toast_host}
    </Node>
}"#
        }
    }
}

const FIELD_RUST: &str = r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Alignment, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, Icon, IconName, IconTone, TextField, UiError, View, node, signal};

pub fn build_credential_fields() -> Result<View, UiError> {
    let endpoint = signal(String::from("https://eu.oxiview.app/studio"))
        .map_err(|e| UiError::View(e.to_string()))?;
    let palette = LinearPalette::light();
    let body = linear_text_style(TypeRole::BodyMd, palette.text_primary);
    let label = linear_text_style(TypeRole::LabelSm, palette.text_primary);

    let url = TextField::default()
        .read_only(true)
        .with_leading(|| Icon::new(IconName::File).size(15.0).tone(IconTone::Muted).view())
        .bound_view("Endpoint URL", body.clone(), endpoint);

    let secret = TextField::new("sk-live-8f42c9").secure(true);
    let secret_view = secret.view("API token", body);
    let toggle_field = secret.clone();
    let reveal = Button::default().view("Reveal", label, move || {})
        .on_setup(move |tree, btn_id| {
            let field = toggle_field.clone();
            tree.register_action(
                btn_id,
                oxiview::input::Action::new("demo.reveal", "Reveal"),
                move |_, _, commands| {
                    if let Some(editor_id) = field.node() {
                        let f = field.clone();
                        commands.update(editor_id, move |t| f.toggle_reveal(t).map(|_| ()));
                    }
                },
            )
        })
        .activate_with("demo.reveal");

    let secret_row = node()
        .style_patch(StylePatch::layout(
            LayoutPatch::row(Points(8.0)).align_items(Alignment::Center),
        ))
        .children([secret_view, reveal]);

    Ok(node()
        .style_patch(StylePatch::layout(LayoutPatch::column(Points(10.0))))
        .children([url, secret_row]))
}"#;

const RADIO_RUST: &str = r#"use oxiview::{RadioGroup, RadioOption, Signal, UiError, View};

pub fn delivery(mode: Signal<usize>) -> Result<View, UiError> {
    RadioGroup::new(mode, vec![
        RadioOption::new(0, "Local"),
        RadioOption::new(1, "Shared"),
    ]).label("Delivery").view(Default::default())
}"#;

const TREE_RUST: &str = r#"use oxiview::{TreeNode, TreeView, Signal, View};

pub fn outline(selected: Signal<Option<&'static str>>) -> View {
    let src = TreeNode::new("src", "Source")
        .child(TreeNode::new("lib", "lib.rs"));
    TreeView::new(vec![src], selected)
        .default_expanded(["src"]).view(Default::default())
}"#;

const TEXT_AREA_RUST: &str = r#"use oxiview::{Signal, TextArea, View};

pub fn notes(value: Signal<String>, read_only: bool) -> View {
    TextArea::new("")
        .with_placeholder("Write or paste release notes...")
        .show_character_count(true)
        .max_chars(Some(120))
        .read_only(read_only)
        .bound_view("Notes", Default::default(), value)
}"#;

const NUMBER_INPUT_RUST: &str = r#"use oxiview::{NumberInput, Signal, View};

pub fn width(value: Signal<f64>) -> View {
    NumberInput::new(value, 32.0..=240.0)
        .step(4.0).precision(0).unit("px")
        .label("Width").view(Default::default())
}"#;

const RADIO_OXI: &str = r#"// src/delivery_settings.rs
use oxiview::View;

mod delivery_settings_view {
    oxiview::oxi_module!("src/delivery_settings_view.oxi");
}

pub fn mount(heading: View, control: View, delivery_status: View) -> View {
    delivery_settings_view::panel(heading, control, delivery_status)
}

// src/delivery_settings_view.oxi
use oxiview::{View, style::{LayoutPatch, Length::Points, StylePatch}};
pub(crate) view panel(heading: View, control: View, delivery_status: View) {
    <Node theme_type={"card"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {heading}
        {control}
        {delivery_status}
    </Node>
}"#;

const TREE_OXI: &str = r#"// src/workspace.rs
use oxiview::View;

mod workspace_view {
    oxiview::oxi_module!("src/workspace_view.oxi");
}

pub fn mount(heading: View, outline: View, selection_status: View) -> View {
    workspace_view::panel(heading, outline, selection_status)
}

// src/workspace_view.oxi
use oxiview::{View, style::{LayoutPatch, Length::Points, StylePatch}};
pub(crate) view panel(heading: View, outline: View, selection_status: View) {
    <Node theme_type={"card"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {heading}
        {outline}
        {selection_status}
    </Node>
}"#;

const TEXT_AREA_OXI: &str = r#"// src/release_notes.rs
use oxiview::{Signal, TextArea, View};

mod release_notes_view {
    oxiview::oxi_module!("src/release_notes_view.oxi");
}

pub fn mount(toolbar: View, value: Signal<String>) -> View {
    let notes = TextArea::new("")
        .max_chars(Some(120))
        .show_character_count(true)
        .bound_view("Release notes", Default::default(), value);
    release_notes_view::panel(toolbar, notes)
}

// src/release_notes_view.oxi
use oxiview::{View, style::{LayoutPatch, Length::Points, StylePatch}};
pub(crate) view panel(toolbar: View, notes: View) {
    <Node theme_type={"card"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {toolbar}
        {notes}
    </Node>
}"#;

const NUMBER_INPUT_OXI: &str = r#"// src/dimensions.rs
use oxiview::View;

mod dimensions_view {
    oxiview::oxi_module!("src/dimensions_view.oxi");
}

pub fn mount(heading: View, width: View, range_hint: View) -> View {
    dimensions_view::panel(heading, width, range_hint)
}

// src/dimensions_view.oxi
use oxiview::{View, style::{LayoutPatch, Length::Points, StylePatch}};
pub(crate) view panel(heading: View, width: View, range_hint: View) {
    <Node theme_type={"card"} style_patch={StylePatch::layout(LayoutPatch::column(Points(8.0)))}>
        {heading}
        {width}
        {range_hint}
    </Node>
}"#;
