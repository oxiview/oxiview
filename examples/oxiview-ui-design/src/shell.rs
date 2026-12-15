//! Sticky portal header and independently scrollable navigation and document panes.
use crate::{app::Studio, art, catalog::*, components, design, i18n::Locale, patterns, ui::*};
use oxiview::style::{Edges, LayoutPatch, Length};
use oxiview::{
    CommandItem, CommandPalette, Icon, IconName, IconTone, ScrollArea, Segmented, SplitPane,
    TabItem, TabStyleVariant, Tabs, ToastHost, View, keycap, node,
};

pub(crate) fn view(s: Studio) -> Ui {
    let ratio = state(0.195)?;
    let locale = s.locale;
    let head_model = s.clone();
    let header = changing(move || locale.get(), move |l| header(&head_model, l));
    let portal = s.portal;
    let side = s.clone();
    let nav = changing(
        move || Ok((portal.get()?, locale.get()?)),
        move |(p, l)| sidebar(&side, p, l),
    )
    .grow()
    .theme_type("canvas");
    let page = s.page;
    let content = s.clone();
    let document = changing(
        move || Ok((page.get()?, locale.get()?)),
        move |(route, l)| {
            content.external.borrow_mut().leave().map_err(err)?;
            content.devtools.borrow_mut().leave(None);
            let body = match route {
                Page::Compositing(p) => crate::compositing::page(&content, p, l),
                Page::DevTools(p) => crate::devtools::page(&content, p, l),
                Page::Design(i) => design::page(&content, i, l),
                Page::Overview => components::overview(&content, l),
                Page::Detail(k) => components::detail(&content, k, l),
                Page::Extension(i) => crate::extensions::page(&content, i, l),
                Page::Pattern(i) => patterns::page(&content, i, l),
            }?;
            if route == Page::Compositing(Showcase::Game) {
                return survey_document(body);
            }
            Ok(ScrollArea::default()
                .vertical("Page content", body.pad(28., 32.))?
                .grow()
                .theme_type("base"))
        },
    )
    .grow();
    let split = SplitPane::horizontal(ratio, nav, document)
        .min_first(204.)
        .min_second(660.)
        .default_ratio(0.195)
        .label("Navigation width")
        .view()
        .grow();
    let cmd_model = s.clone();
    let palette = changing(move || locale.get(), move |l| Ok(commands(&cmd_model, l)));
    Ok(col(0.)
        .style_patch(patch(LayoutPatch {
            width: Some(Length::Percent(1.)),
            height: Some(Length::Percent(1.)),
            ..Default::default()
        }))
        .child(header)
        .child(split)
        .child(palette)
        .child(ToastHost::new(s.toasts).view()))
}

fn survey_document(body: View) -> Ui {
    use oxiview::style::{Position, linear::LinearMetrics};
    // The gutter is part of the opaque document chrome, outside the underlay's layout box.
    let gutter = node().theme_type("base").style_patch(patch(LayoutPatch {
        position: Some(Position::Absolute),
        inset: Some(Edges {
            left: Length::Auto,
            ..Edges::all(px(0.))
        }),
        width: Some(px(LinearMetrics::SPACE_3 + LinearMetrics::SPACE_1)),
        ..Default::default()
    }));
    Ok(col(0.)
        .grow()
        .child(gutter)
        .child(ScrollArea::default().vertical("Page content", body)?.grow()))
}

fn header(s: &Studio, l: Locale) -> Ui {
    let tabs = Tabs::new(
        s.portal,
        vec![
            TabItem::new(Portal::Design, l.portal_title(Portal::Design)),
            TabItem::new(Portal::Components, l.portal_title(Portal::Components)),
            TabItem::new(Portal::Extensions, l.portal_title(Portal::Extensions)),
            TabItem::new(Portal::Compositing, l.portal_title(Portal::Compositing)),
            TabItem::new(Portal::DevTools, l.portal_title(Portal::DevTools)),
            TabItem::new(Portal::Patterns, l.portal_title(Portal::Patterns)),
        ],
    )
    .variant(TabStyleVariant::Underline)
    .view("Portals", font(TypeRole::LabelLg))?;
    let zh_label = if s.cjk_capable { "中文" } else { "ZH" };
    let lang = Segmented::new(s.locale, Locale::En, "EN", Locale::Zh, zh_label)
        .selection_view("Language", font(TypeRole::LabelSm))?
        .w(92.);
    let appearance = Segmented::new(
        s.appearance,
        0,
        l.tr("Light", "浅色"),
        1,
        l.tr("Dark", "深色"),
    )
    .selection_view("Appearance", font(TypeRole::LabelSm))?
    .w(112.);
    let open = s.palette;
    let jump = action(
        row(8.)
            .h(32.)
            .pad(0., 10.)
            .border()
            .theme_type("card")
            .child(
                Icon::new(IconName::Search)
                    .size(14.)
                    .tone(IconTone::Muted)
                    .view(),
            )
            .child(
                centered_label(l.tr("Quick Jump...", "快速跳转..."), TypeRole::BodySm)
                    .theme_type("secondary"),
            )
            .child(keycap("⌘K")),
        "Quick Jump",
        move || {
            let _ = open.set(true);
        },
    );
    Ok(row(6.)
        .pad(0., 12.)
        .h(52.)
        .theme_type("header")
        .style_patch(patch(LayoutPatch {
            border_width: Some(Edges {
                bottom: 1.,
                ..Edges::all(0.)
            }),
            ..Default::default()
        }))
        .child(art::prism(s.appearance)?)
        .child(centered_label("Linear Precision", TypeRole::HeadlineMd))
        .child(node().grow())
        .child(tabs.w(474.))
        .child(node().grow())
        .child(jump)
        .child(lang)
        .child(appearance))
}

fn commands(s: &Studio, l: Locale) -> View {
    let mut items: Vec<_> = Page::all()
        .map(|p| {
            let model = s.clone();
            let title = format!("{} ({})", l.page_title(p), p.name());
            let label = match l {
                Locale::En => p.name().to_owned(),
                Locale::Zh => title,
            };
            CommandItem::new(format!("{p:?}"), label, move || model.go(p))
                .group(l.portal_title(p.portal()))
                .icon(IconName::File)
        })
        .collect();
    for (i, (id, en, zh)) in [
        (
            "Switch to Light",
            "Switch to Light",
            "切换为浅色模式 (Switch to Light)",
        ),
        (
            "Switch to Dark",
            "Switch to Dark",
            "切换为深色模式 (Switch to Dark)",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mode = s.appearance;
        items.push(
            CommandItem::new(id, l.tr(en, zh), move || {
                let _ = mode.set(i);
            })
            .group(l.tr("Appearance", "外观"))
            .icon(IconName::Eye),
        );
    }
    let locale = s.locale;
    let next_locale = l.pick(Locale::Zh, Locale::En);
    let zh_cmd = if s.cjk_capable {
        "Switch language to 中文"
    } else {
        "Switch language to ZH"
    };
    items.push(
        CommandItem::new(
            "toggle-locale",
            l.tr(zh_cmd, "切换界面语言为 English"),
            move || {
                let _ = locale.set(next_locale);
            },
        )
        .group(l.tr("Language", "语言"))
        .icon(IconName::Sparkles),
    );
    CommandPalette::new(s.palette, items).view()
}

fn sidebar(s: &Studio, portal: Portal, l: Locale) -> Ui {
    let mut content = col(17.).pad(20., 10.);
    let group = |name: &str, pages: Vec<Page>| {
        let header_text = if matches!(l, Locale::En) {
            name.to_ascii_uppercase()
        } else {
            name.to_owned()
        };
        let mut rows = col(2.).child(
            label(&header_text, TypeRole::CaptionXs)
                .theme_type("muted")
                .pad(3., 10.),
        );
        for p in pages {
            rows = rows.child(nav(s, p, l));
        }
        rows
    };
    match portal {
        Portal::Design => {
            content = content
                .child(group(
                    l.tr("Linear Precision", "设计体系"),
                    (0..3).map(Page::Design).collect(),
                ))
                .child(group(
                    l.tr("Foundations", "基础要素"),
                    (3..7).map(Page::Design).collect(),
                ));
        }
        Portal::Components => {
            content = content.child(group(l.tr("Library", "组件库"), vec![Page::Overview]));
            for i in 0..GROUPS.len() {
                content = content.child(group(
                    l.group_title(i),
                    ENTRIES
                        .iter()
                        .filter(|e| e.group == i)
                        .map(|e| Page::Detail(e.kind))
                        .collect(),
                ));
            }
        }
        Portal::Extensions => {
            for (title, range) in [
                (l.tr("Canvas", "画布"), 0..2),
                (l.tr("Charts", "图表"), 2..4),
                (l.tr("Graphs", "节点图"), 4..6),
                (l.tr("Developer tools", "开发工具"), 6..8),
            ] {
                content = content.child(group(title, range.map(Page::Extension).collect()));
            }
        }
        Portal::Compositing => {
            content = content.child(group(
                l.tr("3D & External Content", "3D 与外部内容"),
                Showcase::ALL.map(Page::Compositing).to_vec(),
            ));
        }
        Portal::DevTools => {
            content = content.child(group(
                l.tr("Developer Tools", "开发者工具"),
                DevTool::ALL.map(Page::DevTools).to_vec(),
            ));
        }
        Portal::Patterns => {
            content = content.child(group(
                l.tr("Desktop workflows", "桌面工作流范式"),
                (0..3).map(Page::Pattern).collect(),
            ));
        }
    }
    ScrollArea::default().vertical("Navigation", content)
}

fn nav(s: &Studio, p: Page, l: Locale) -> View {
    let model = s.clone();
    let page = s.page;
    let display = l.page_title(p);
    let item = changing(
        move || page.get().map(|x| x == p),
        move |active| {
            let mark = node()
                .w(2.5)
                .h(16.)
                .theme_type(if active { "mark" } else { "empty" });
            Ok(row(7.5).h(30.).child(mark).child(
                centered_label(
                    display,
                    if active {
                        TypeRole::TitleSm
                    } else {
                        TypeRole::BodySm
                    },
                )
                .ellipsis(),
            ))
        },
    );
    action(item.h(30.).theme_type("nav"), display, move || model.go(p)).on_binding(
        move |id, sender| {
            oxiview::effect(move || {
                let active = page.get()?;
                sender
                    .update(id, move |t| {
                        t.set_selected(id, active == p)?;
                        t.set_theme_type(id, if active == p { "active" } else { "nav" })
                            .map(|_| ())
                    })
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(err)
        },
    )
}
