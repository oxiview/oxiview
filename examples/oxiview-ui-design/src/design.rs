//! Design introduction, starter guide, keyboard-state studies and the live type specimen.
mod foundations;
mod getting_started;
use crate::{app::Studio, art, catalog::Page, i18n::Locale, ui::*};
use oxiview::input::FocusEventKind;
use oxiview::style::{
    Edges, Style,
    motion::{MotionSpec, Spring},
};
use oxiview::text::RichText;
use oxiview::{
    Icon, IconName, IconTone, InlineView, Segmented, View, keycap, node, rich_text_inlines,
};

pub(crate) fn page(s: &Studio, i: usize, l: Locale) -> Ui {
    match i {
        0 => intro(s, l),
        1 => getting_started::page(s, l),
        2 => principles(s, l),
        3 => foundations::colors(s, l),
        4 => typography(s, l),
        5 => foundations::materials(s, l),
        _ => foundations::icons(s, l),
    }
}

type Bilingual = (&'static str, &'static str);

const VALUES: [(IconName, Bilingual, Bilingual); 4] = [
    (
        IconName::Sliders,
        ("Crisp Density", "紧凑而清晰"),
        (
            "Use a four-point grid and optical alignment to keep compact workspaces readable.",
            "基于 4 pt 空间栅格与字体光学居中对齐，让高信息密度桌面界面依然清晰易读。",
        ),
    ),
    (
        IconName::Eye,
        ("State Orthogonality", "状态正交表达"),
        (
            "Give selection a persistent fill and keyboard focus its own independent outline.",
            "选中态使用持久底色填充，键盘焦点态拥有独立外扩描边环，两者互不覆盖冲突。",
        ),
    ),
    (
        IconName::Command,
        ("Predictable Desktop Input", "可预期的桌面输入"),
        (
            "Keep pointer, keyboard and IME on the same editing and activation paths.",
            "指针点击、键盘快捷键与原生输入法（IME）共享同一套动作派发与编辑语义。",
        ),
    ),
    (
        IconName::Sparkles,
        ("Interruptible Motion", "可打断物理动效"),
        (
            "Retarget transitions from their current position and honor Reduce Motion.",
            "动画途中可随时重设目标并保留当前速度平滑衔接，同时严格遵循减弱动效偏好。",
        ),
    ),
];

fn intro(s: &Studio, l: Locale) -> Ui {
    let mut values = col(10.);
    for pair in VALUES.chunks(2) {
        let mut cards = row(12.);
        for &(icon, (en_t, zh_t), (en_d, zh_d)) in pair {
            cards = cards.child(
                panel()
                    .grow()
                    .child(
                        row(10.)
                            .child(Icon::new(icon).size(20.).tone(IconTone::Accent).view())
                            .child(heading(l.tr(en_t, zh_t))),
                    )
                    .child(note(l.tr(en_d, zh_d))),
            );
        }
        values = values.child(cards);
    }
    let start_model = s.clone();
    let comp_model = s.clone();
    let cta = row(10.)
        .child(primary(l.tr("Get Started", "快速上手"), move || {
            start_model.go(Page::Design(1));
        }))
        .child(button(
            l.tr("Browse Components", "浏览全部组件"),
            move || {
                comp_model.go(Page::Overview);
            },
        ));
    let mut resources = wall(10.);
    for p in [
        Page::Design(1),
        Page::Design(3),
        Page::Design(4),
        Page::Design(6),
        Page::Overview,
    ] {
        let model = s.clone();
        let link_title = l.page_title(p);
        resources = resources.child(action(
            row(10.)
                .h(34.)
                .pad(0., 13.)
                .border()
                .theme_type("card")
                .child(centered_label(link_title, TypeRole::LabelLg))
                .child(Icon::new(IconName::ArrowRight).size(14.).view()),
            p.name(),
            move || model.go(p),
        ));
    }
    let intro = title(
        "Linear Precision",
        l.tr(
            "A self-drawn design language and native UI component system for macOS, Windows and Linux.",
            "面向 macOS、Windows 与 Linux 原生桌面应用的自绘设计语言与高性能组件体系。",
        ),
    );
    Ok(col(18.).children([
        intro,
        cta,
        art::hero(s.appearance)?,
        heading(l.tr("Core values", "核心设计理念")),
        values,
        heading(l.tr("Design resources", "快速导航资源")),
        resources,
    ]))
}

fn principles(s: &Studio, l: Locale) -> Ui {
    let selected = state(0usize)?;
    let focused = state(None)?;
    let layer_names = [
        l.tr("Layout guides", "布局参考线"),
        l.tr("Vector handles", "贝塞尔控制柄"),
        l.tr("Baseline grid", "基线对齐网格"),
    ];
    let mut rows = col(4.);
    for (i, name) in layer_names.into_iter().enumerate() {
        let face = changing(
            move || selected.get().map(|n| n == i),
            move |active| {
                Ok(row(9.)
                    .h(30.)
                    .theme_type(if active { "active" } else { "nav" })
                    .child(
                        node()
                            .w(2.5)
                            .h(16.)
                            .theme_type(if active { "mark" } else { "empty" }),
                    )
                    .child(centered_label(name, TypeRole::LabelLg)))
            },
        );
        rows = rows.child(
            action(face.theme_type("nav"), name, move || {
                let _ = selected.set(i);
            })
            .on_focus(move |e, _, _| {
                let _ = focused.set(if e.kind == FocusEventKind::Focus {
                    Some(name)
                } else {
                    None
                });
            }),
        );
    }
    let outside = l.tr("outside the list", "列表外部");
    let selection = panel()
        .child(heading(l.tr("Selection and focus", "选中态与焦点态分离")))
        .child(note(l.tr(
            "Select a layer and use Tab to move focus. Space selects the focused layer.",
            "点击选中图层后按 Tab 移动键盘焦点，按 Space 将当前焦点行设为选中。",
        )))
        .child(rows)
        .child(live(move || {
            let focus = focused.get()?.unwrap_or(outside);
            Ok(match l {
                Locale::En => format!(
                    "Selected layer {}     Keyboard focus: {focus}",
                    selected.get()? + 1
                ),
                Locale::Zh => format!("已选图层 #{}     键盘焦点：{focus}", selected.get()? + 1),
            })
        }));
    let motion = motion_panel(s, l)?;
    let rules = principle_guide(s, l)?;
    Ok(col(16.)
        .child(title(
            l.tr("Design Principles", "设计原则"),
            l.tr(
                "Five rules for composing a native workspace.",
                "构建专业级原生桌面工作区的五项交互与视觉准则。",
            ),
        ))
        .child(rules)
        .child(selection)
        .child(motion))
}

fn motion_panel(s: &Studio, l: Locale) -> Ui {
    let offset = state(false)?;
    let moving = row(0.)
        .child(badge(l.tr("Spring sample", "弹簧动效样本")))
        .animate_layout(MotionSpec::Spring(Spring::default()))
        .bind_style(move || {
            let mut style = Style::default();
            style.layout.margin = Edges {
                left: px(if offset.get()? { 140. } else { 0. }),
                ..Edges::all(px(0.))
            };
            Ok(style)
        });
    Ok(panel()
        .child(heading(
            l.tr("Motion and accessibility", "动效与减弱动态偏好"),
        ))
        .child(
            row(12.)
                .child(
                    Segmented::new(
                        s.reduce,
                        false,
                        l.tr("System", "跟随系统"),
                        true,
                        l.tr("Always reduce", "始终减弱动效"),
                    )
                    .selection_view("Motion policy", font(TypeRole::LabelSm))?
                    .w(292.),
                )
                .child(button(l.tr("Move sample", "移动样本"), move || {
                    let _ = offset.update(|x| *x = !*x);
                })),
        )
        .child(row(0.).h(32.).child(moving)))
}

fn principle_guide(s: &Studio, l: Locale) -> Ui {
    let current = state(0usize)?;
    let lessons = [
        (
            l.tr("Make dense work legible", "让高密度信息清晰易读"),
            l.tr(
                "Compare the aligned event timestamps with the spacious message inspector.",
                "对比等宽对齐的事件流时间戳与层次分明的详情检查器。",
            ),
            Page::Pattern(1),
        ),
        (
            l.tr("Give each state a distinct meaning", "为每种交互态赋予清晰语义"),
            l.tr(
                "Select a layer below and move keyboard focus to a different row.",
                "在下方选中一行，再将键盘焦点移动到另一行观察正交状态反馈。",
            ),
            Page::Design(3),
        ),
        (
            l.tr("Make desktop input predictable", "保持桌面输入路径一致"),
            l.tr(
                "Activate a button with a pointer, Space or Enter. Each path invokes the same action.",
                "使用鼠标点击、Space 或 Enter 激活按钮，所有路径汇入同一套 Action。",
            ),
            Page::Detail(crate::catalog::Kind::Button),
        ),
        (
            l.tr("Preserve context as content changes", "在数据变化时维持视觉上下文"),
            l.tr(
                "Retarget the spring below while it is moving, then repeat with reduced motion.",
                "在弹簧运动中途连续点击反向重设目标，对比开启减弱动效后的瞬时响应。",
            ),
            Page::Detail(crate::catalog::Kind::Virtual),
        ),
        (
            l.tr("Let applications supply their own behavior", "将业务控制权交还应用层"),
            l.tr(
                "Follow a menu command through confirmation and undo in a workspace.",
                "体验从菜单触发、模态二次确认到通知栏一键撤销的完整闭环。",
            ),
            Page::Pattern(2),
        ),
    ];
    let options = col(2.).children(lessons.iter().enumerate().map(|(i, &(name, _, _))| {
        let row = changing(
            move || current.get().map(|n| n == i),
            move |active| {
                Ok(crate::ui::row(8.)
                    .h(30.)
                    .pad(0., 8.)
                    .theme_type(if active { "active" } else { "nav" })
                    .child(centered_label(name, TypeRole::LabelLg)))
            },
        );
        action(row.theme_type("nav"), name, move || {
            let _ = current.set_if_changed(i);
        })
    }));
    let model = s.clone();
    let explanation = changing(
        move || current.get(),
        move |i| {
            let (name, body, page) = lessons[i];
            let model = model.clone();
            Ok(col(10.)
                .pad(12., 16.)
                .child(heading(name))
                .child(note(body))
                .child(
                    crate::ui::row(6.).child(button(l.page_title(page), move || model.go(page))),
                ))
        },
    );
    Ok(panel().child(row(16.).child(options.grow()).child(explanation.grow())))
}

pub(crate) fn inline_sample(l: Locale) -> View {
    let (source, first_idx, second_anchor) = match l {
        Locale::En => (
            "Use  to inspect a layer, then press  to apply.",
            4,
            " to apply",
        ),
        Locale::Zh => (
            "调用  检查图层属性，随后按下  立即应用。",
            "调用 ".len(),
            " 立即应用",
        ),
    };
    let pill = row(0.)
        .h(20.)
        .pad(0., 6.)
        .theme_type("badge")
        .child(centered_label("inspect()", TypeRole::CodeSm).theme_type("badge-ink"));
    rich_text_inlines(
        RichText::plain(source),
        font(TypeRole::BodyMd),
        vec![
            InlineView::new(first_idx, pill),
            InlineView::new(
                source.find(second_anchor).unwrap_or(source.len()),
                keycap("Enter"),
            ),
        ],
    )
    .theme_type("ink")
    .selectable(true)
}

fn typography(s: &Studio, l: Locale) -> Ui {
    use TypeRole::*;
    let tick = s.tick;
    let tab_col = col(4.)
        .grow()
        .pad(10., 12.)
        .theme_type("sample")
        .child(label(
            l.tr("Tabular figures (tnum)", "等宽数字 (Tabular tnum)"),
            LabelSm,
        ))
        .child(label("111,111.11 ms", TabularSm))
        .child(label("888,888.88 ms", TabularSm))
        .child(
            label("", TabularSm)
                .theme_type("secondary")
                .bind_text(move || Ok(format!("{:06}.42 ms", 120_111 + tick.get()? % 1000))),
        );
    let prop_col = col(4.)
        .grow()
        .pad(10., 12.)
        .theme_type("sample")
        .child(label(
            l.tr("Proportional body", "比例正文数字 (Proportional)"),
            LabelSm,
        ))
        .child(label("111,111.11 ms", BodySm))
        .child(label("888,888.88 ms", BodySm))
        .child(
            label("", BodySm)
                .theme_type("secondary")
                .bind_text(move || Ok(format!("{:06}.42 ms", 120_111 + tick.get()? % 1000))),
        );
    let specimen = panel()
        .child(heading(l.tr(
            "Aligned figures & inline controls",
            "等宽数字对比与内联控件对齐",
        )))
        .child(row(14.).child(tab_col).child(prop_col))
        .child(inline_sample(l));
    let headers = row(14.)
        .child(label(l.tr("Role", "字阶角色"), LabelSm).w(108.))
        .child(label(l.tr("Specimen", "排版示例"), LabelSm).grow())
        .child(label(l.tr("Size / leading", "字号 / 行高"), LabelSm).w(98.))
        .child(label(l.tr("Weight", "字重"), LabelSm).w(65.))
        .child(label(l.tr("Tracking", "字距"), LabelSm).w(72.));
    let mut table = panel()
        .child(heading(l.tr("Type scale", "12 级类型字阶")))
        .child(headers);
    for r in [
        DisplayLg, HeadlineLg, HeadlineMd, TitleSm, BodyMd, BodySm, LabelLg, LabelSm, CaptionXs,
        TabularSm, CodeMd, CodeSm,
    ] {
        let m = r.metrics();
        table = table.child(
            row(14.)
                .child(label(&format!("{r:?}"), LabelSm).w(108.))
                .child(label("Precision 0123", r).grow())
                .child(label(&format!("{} / {} pt", m.size, m.line_height), TabularSm).w(98.))
                .child(label(&m.weight.to_string(), TabularSm).w(65.))
                .child(label(&format!("{:+.2} pt", m.tracking), TabularSm).w(72.)),
        );
    }
    Ok(col(16.)
        .child(title(
            l.tr("Typography", "排版与字体"),
            l.tr(
                "Twelve native type roles share an optical baseline from display titles to inline code.",
                "从大标题到内联代码共 12 级语义字阶，共享一致的光学基线与数位对齐。",
            ),
        ))
        .child(specimen)
        .child(table))
}
