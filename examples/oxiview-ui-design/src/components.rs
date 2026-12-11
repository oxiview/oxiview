//! Searchable component catalog and the shared interactive reference-page structure.
mod collections;
mod playground;
mod standard;
use crate::{
    app::Studio,
    catalog::{ENTRIES, GROUPS, Kind, Page},
    highlight,
    i18n::Locale,
    snippets, thumbnails,
    ui::*,
};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::{Icon, IconName, IconTone, Segmented, TextField, Toggle, ToggleKind, node};
pub(crate) use standard::reveal_toggle_button;

pub(crate) fn overview(s: &Studio, l: Locale) -> Ui {
    let query = s.query;
    let model = s.clone();
    let field = TextField::new(query.get().map_err(err)?)
        .with_leading(|| {
            Icon::new(IconName::Search)
                .size(15.)
                .tone(IconTone::Muted)
                .view()
        })
        .with_placeholder(l.tr(
            "Search 24 components by name, category, or Cargo feature...",
            "按名称、分类或 Cargo feature 搜索 24 个原生组件...",
        ));
    Ok(col(17.)
        .child(title(
            l.tr("Component Overview", "组件总览"),
            l.tr(
                "Explore the geometry, behavior and keyboard contracts of 24 native components.",
                "浏览 24 个原生桌面组件的几何尺寸、状态交互与键盘无障碍契约。",
            ),
        ))
        .child(field.bound_view("Search components", font(TypeRole::BodyMd), query))
        .child(changing(
            move || query.get(),
            move |value| {
                let query = value.trim().to_lowercase();
                let count = ENTRIES.iter().filter(|e| e.matches(&query)).count();
                let summary_text = match l {
                    Locale::En => format!("{count} of 24 components"),
                    Locale::Zh => format!("共匹配 {count} / 24 个组件"),
                };
                let mut groups =
                    col(18.).child(label(&summary_text, TypeRole::LabelSm).theme_type("secondary"));
                for i in 0..GROUPS.len() {
                    let entries: Vec<_> = ENTRIES
                        .iter()
                        .filter(|e| e.group == i && e.matches(&query))
                        .collect();
                    if entries.is_empty() {
                        continue;
                    }
                    let mut cards = wall(12.);
                    let group_count = entries.len();
                    for e in entries {
                        let model = model.clone();
                        let card_title = match l {
                            Locale::En => e.name,
                            Locale::Zh => l.kind_title(e.kind),
                        };
                        let face = col(0.)
                            .w(228.)
                            .h(164.)
                            .border()
                            .theme_type("card")
                            .child(
                                row(6.)
                                    .h(37.)
                                    .pad(0., 10.)
                                    .child(
                                        centered_label(card_title, TypeRole::LabelSm)
                                            .ellipsis()
                                            .grow(),
                                    )
                                    .child(badge(e.feature)),
                            )
                            .child(node().h(1.).theme_type("line"))
                            .child(thumbnails::thumbnail(e.kind, model.appearance)?);
                        cards =
                            cards.child(action(face, &format!("Explore {}", e.name), move || {
                                model.go(Page::Detail(e.kind));
                            }));
                    }
                    groups = groups.child(
                        col(9.)
                            .child(
                                row(8.)
                                    .child(heading(l.group_title(i)))
                                    .child(badge(&group_count.to_string())),
                            )
                            .child(cards),
                    );
                }
                if count == 0 {
                    groups = groups.child(
                        panel()
                            .child(heading(l.tr("No matching components", "未找到匹配的组件")))
                            .child(note(l.tr(
                                "Try a category such as Layout or a feature such as overlay.",
                                "请尝试搜索分类（如“布局”）或 Cargo 特性（如 overlay）。",
                            ))),
                    );
                }
                Ok(groups)
            },
        )))
}

pub(crate) fn detail(s: &Studio, k: Kind, l: Locale) -> Ui {
    let e = k.entry();
    let back = s.clone();
    let backlink = action(
        row(6.)
            .child(Icon::new(IconName::ArrowLeft).size(14.).view())
            .child(centered_label(
                l.tr("Component Overview", "返回组件总览"),
                TypeRole::LabelLg,
            )),
        "Back to Component Overview",
        move || back.go(Page::Overview),
    );
    let head = col(7.)
        .child(
            row(12.)
                .child(label(l.kind_title(k), TypeRole::DisplayLg))
                .child(badge(&format!("oxiview / {}", e.feature))),
        )
        .child(note(l.kind_summary(k)));
    let (geometry, keys, role) = l.kind_specs(k);
    let specs = panel()
        .child(heading(l.tr(
            "Specifications & Keyboard Accessibility",
            "几何规格与键盘无障碍契约",
        )))
        .child(spec(l.tr("Geometry", "几何尺寸"), geometry))
        .child(spec(l.tr("Semantic tokens", "语义色令牌"), tokens(k)))
        .child(spec(l.tr("Keyboard", "键盘交互"), keys))
        .child(spec(l.tr("Accessibility role", "无障碍角色"), role));
    let usage = code_examples_panel(s, k, l)?;
    Ok(col(14.)
        .child(backlink)
        .child(head)
        .child(
            panel()
                .semantics(NodeSemantics::new(
                    SemanticRole::Region,
                    "Live Interactive Playground",
                ))
                .child(heading(
                    l.tr("Live Interactive Playground", "实时交互演练场"),
                ))
                .child(playground::demo(s, k, l)?),
        )
        .child(specs)
        .child(usage))
}

fn code_examples_panel(s: &Studio, k: Kind, l: Locale) -> Ui {
    let e = k.entry();
    let copy = s.clone();
    let syntax = s.code_syntax;
    let full_code = s.full_code;
    let appearance = s.appearance;
    let full_toggle = Toggle::default().bound_view(
        l.tr("Full example", "完整代码"),
        font(TypeRole::LabelSm),
        ToggleKind::Checkbox,
        full_code,
    );
    let switcher = Segmented::new(syntax, 0, "Rust", 1, ".oxi")
        .selection_view("Code syntax", font(TypeRole::LabelSm))?
        .w(118.);
    Ok(panel()
        .child(
            row(12.)
                .child(heading(l.tr("Code Examples", "代码示例")).grow())
                .child(full_toggle)
                .child(switcher)
                .child(action(
                    row(6.)
                        .h(32.)
                        .pad(0., 11.)
                        .border()
                        .theme_type("card")
                        .child(Icon::new(IconName::Copy).size(14.).view())
                        .child(centered_label(
                            l.tr("Copy Code", "复制代码"),
                            TypeRole::LabelSm,
                        )),
                    "Copy Code",
                    move || {
                        let is_oxi = syntax.get().unwrap_or(0) == 1;
                        let is_full = full_code.get().unwrap_or(false);
                        let source = select_snippet(k, e.code, e.oxi_code, is_oxi, is_full);
                        let receipt = match (l, is_oxi) {
                            (Locale::En, true) => "Copied .oxi example",
                            (Locale::En, false) => "Copied Rust example",
                            (Locale::Zh, true) => "已复制 .oxi 代码示例",
                            (Locale::Zh, false) => "已复制 Rust 代码示例",
                        };
                        copy.copy(source, receipt);
                    },
                )),
        )
        .child(changing(
            move || Ok((syntax.get()?, full_code.get()?, appearance.get()?)),
            move |(mode, full, dark)| {
                let is_oxi = mode == 1;
                let snippet = select_snippet(k, e.code, e.oxi_code, is_oxi, full);
                let sem_name = if is_oxi {
                    ".oxi example"
                } else {
                    "Rust example"
                };
                Ok(highlight::code_block(snippet, sem_name, dark == 1))
            },
        )))
}

fn select_snippet(
    k: Kind,
    short_rust: &'static str,
    short_oxi: &'static str,
    is_oxi: bool,
    is_full: bool,
) -> &'static str {
    match (is_oxi, is_full) {
        (false, false) => short_rust,
        (false, true) => snippets::full_rust(k),
        (true, false) => short_oxi,
        (true, true) => snippets::full_oxi(k),
    }
}

fn spec(name: &str, value: &str) -> oxiview::View {
    row(12.)
        .child(label(name, TypeRole::LabelSm).w(148.))
        .child(note(value))
}

fn tokens(k: Kind) -> &'static str {
    match k {
        Kind::Palette | Kind::Menu | Kind::Tooltip | Kind::Dialog | Kind::Select => {
            "@elevated, @border_subtle, @focus_ring"
        }
        Kind::Typography | Kind::Icon => "@text_primary, @text_secondary",
        Kind::Split | Kind::Flex | Kind::Scroll | Kind::Virtual => {
            "@base, @border_subtle, @accent_container"
        }
        _ => "@accent, @elevated, @focus_ring",
    }
}
