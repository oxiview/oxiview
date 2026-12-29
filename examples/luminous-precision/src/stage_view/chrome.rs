//! Window chrome, shared Dock actions and searchable keyboard commands.

use super::*;
use crate::app::StudioCommand;
use oxiview::{
    PointerCursor,
    input::{Action, FocusPolicy},
};

pub(super) fn top_studio_bar(state: &StudioState) -> Result<View, UiError> {
    let p = state.palette();
    let compact = state.compact.get().map_err(to_ui_err)?;
    let lang = state.lang();
    let labels = if compact {
        [
            lang.text("Stage", "主舞台"),
            lang.text("Gallery", "画廊"),
            lang.text("Glass", "玻璃"),
        ]
    } else {
        [
            lang.text("Main Stage", "主舞台"),
            lang.text("Motion Gallery", "动态画廊"),
            lang.text("Clear Glass Studio", "玻璃工作台"),
        ]
    };
    let nav = DualSpeedSegmented::new(
        p,
        lang.text("Studio view switcher", "切换工作台视图"),
        state.active_view,
        ["stage", "gallery", "glass"]
            .into_iter()
            .zip(labels)
            .map(|(id, title)| LuminousSegmentOption::new(id, title))
            .collect(),
    )
    .map_err(to_ui_err)?
    .view();
    let bar = Style {
        background: p.glass_fill,
        border_color: p.border_hairline,
        layout: LayoutStyle {
            min_height: Length::Points(53.),
            flex_wrap: FlexWrap::Wrap,
            justify_content: ContentAlignment::SpaceBetween,
            width: Length::Percent(1.),
            row_gap: Length::Points(7.),
            padding: Edges {
                right: Length::Points(27.),
                ..Edges::symmetric(Length::Points(16.), Length::Points(9.))
            },
            border_width: Edges {
                bottom: 1.,
                ..Edges::all(0.)
            },
            ..row(10.).layout
        },
        ..Default::default()
    };
    Ok(node()
        .semantics(NodeSemantics::new(
            SemanticRole::Toolbar,
            lang.text("Top studio bar", "工作台工具栏"),
        ))
        .style(bar)
        .child(studio_brand(p, compact))
        .child(nav)
        .child(actions(state, p, compact)))
}

fn studio_brand(p: LuminousPalette, compact: bool) -> View {
    let mut brand = node().style(row(9.));
    if !compact {
        let mut traffic = node().style(row(6.));
        for color in [Color::from_rgba8(239, 68, 68, 255), p.amber, p.emerald] {
            traffic = traffic.child(node().style(Style {
                background: oxiview::luminous::with_alpha(color, 0.85),
                border_radii: CornerRadii::uniform(5.),
                layout: LayoutStyle {
                    width: Length::Points(10.),
                    height: Length::Points(10.),
                    ..Default::default()
                },
                ..Default::default()
            }));
        }
        brand = brand.child(traffic);
    }
    let prism = node()
        .style(Style {
            background_gradient: Some(BackgroundGradient::Linear {
                angle_deg: 135.,
                stops: vec![
                    GradientStop {
                        position: 0.,
                        color: p.iris,
                    },
                    GradientStop {
                        position: 1.,
                        color: p.cyan,
                    },
                ],
            }),
            border_radii: CornerRadii::uniform(6.),
            layout: LayoutStyle {
                width: Length::Points(21.),
                height: Length::Points(21.),
                align_items: Alignment::Center,
                justify_content: ContentAlignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            "O",
            label(
                LuminousTypeRole::CardTitle,
                Color::from_rgba8(9, 10, 13, 255),
                11.,
                14.,
            ),
        ));
    let title = node().style(row(3.)).child(text(
        "oxiview",
        label(LuminousTypeRole::CardTitle, p.text_primary, 13., 16.),
    ));
    let title = if compact {
        title
    } else {
        title.child(text(
            "· Luminous Precision",
            label(LuminousTypeRole::ControlLabel, p.text_secondary, 13., 16.),
        ))
    };
    brand.child(prism).child(title)
}

fn actions(state: &StudioState, p: LuminousPalette, compact: bool) -> View {
    let lang = state.lang();
    let live = state.live_stream.get().unwrap_or(false);
    let reduced = state.reduced_motion.get().unwrap_or(false);
    let power = state.clone();
    let fps = state.fps_label;
    let mut capsule_style = row(7.);
    capsule_style.background = p.well;
    capsule_style.border_color = p.border_hairline;
    capsule_style.border_radii = CornerRadii::uniform(13.);
    capsule_style.cursor = Some(PointerCursor::Hand);
    capsule_style.layout.border_width = Edges::all(1.);
    capsule_style.layout.padding = Edges::symmetric(Length::Points(10.), Length::Points(0.));
    capsule_style.layout.height = Length::Points(26.);
    capsule_style.layout.width = Length::Points(if compact { 116. } else { 190. });
    let running = live && !reduced;
    let capsule = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Button,
            lang.text("Power mode", "播放模式"),
        ))
        .focusable(FocusPolicy::Tab)
        .on_action(
            Action::new(
                "studio.playback",
                lang.text("Toggle stream", "暂停或恢复播放"),
            ),
            move |_, _, _| power.toggle_live_stream(),
        )
        .activate_with("studio.playback")
        .style(capsule_style)
        .child(node().style(Style {
            background: if running { p.cyan } else { p.text_muted },
            border_radii: CornerRadii::uniform(4.),
            layout: LayoutStyle {
                width: Length::Points(7.),
                height: Length::Points(7.),
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        }))
        .child(oxiview::luminous::readout::bind(
            if compact { 80. } else { 154. },
            p.text_secondary,
            move || {
                let sample = fps.get()?;
                Ok(if running {
                    if compact {
                        sample
                    } else {
                        format!("{sample} · {}", lang.text("LIVE STREAM", "实时播放"))
                    }
                } else if compact {
                    lang.text("SETTLED", "静止").into()
                } else {
                    lang.text("0.0 FPS · SETTLED", "0.0 FPS · 静止").into()
                })
            },
        ));
    let mut layout = row(7.);
    layout.layout.flex_wrap = FlexWrap::Wrap;
    layout.layout.max_width = Length::Points(if compact { 550. } else { 640. });
    layout.layout.row_gap = Length::Points(7.);

    let mut group = node().style(layout).child(capsule);
    for (title, cmd) in [
        (lang.text("↻ Replay", "↻ 重播入场"), StudioCommand::Replay),
        (
            if cfg!(target_os = "macos") {
                "⌘K"
            } else {
                "Ctrl K"
            },
            StudioCommand::Palette,
        ),
        (lang.text("Theme", "浅/深色"), StudioCommand::Theme),
        (lang.text("中文", "English"), StudioCommand::Language),
    ] {
        let target = state.clone();
        group = group.child(
            LuminousButton::new(p, title)
                .variant(ButtonVariant::Secondary)
                .on_click(move || target.navigate(cmd))
                .view(),
        );
    }
    let rm = state.clone();
    group.child(
        LuminousButton::new(
            p,
            if reduced {
                lang.text("RM: On", "RM: 开")
            } else {
                lang.text("RM: Off", "RM: 关")
            },
        )
        .variant(ButtonVariant::Secondary)
        .on_click(move || rm.toggle_reduced_motion())
        .view(),
    )
}

pub(super) fn bottom_optical_dock(state: &StudioState, p: LuminousPalette) -> View {
    use StudioCommand::{Gallery, Glass, Matrix, Palette, Pulse, Stage};
    let lang = state.lang();
    let artwork = [
        "M9.5 1L2.5 9H7L6 15L13.5 6.5H9Z",
        "M8 1L10 3L8 5L6 3Z M3 6L5 8L3 10L1 8Z M13 6L15 8L13 10L11 8Z M8 11L10 13L8 15L6 13Z",
        "M8 1Q8.5 7.5 15 8Q8.5 8.5 8 15Q7.5 8.5 1 8Q7.5 7.5 8 1Z",
        "M8 1L15 8L8 15L1 8Z M8 4L12 8L8 12L4 8Z",
        "M5.75 5.75h-2a2 2 0 1 1 2-2v8.5a2 2 0 1 1-2-2h8.5a2 2 0 1 1-2 2v-8.5a2 2 0 1 1 2 2z",
        "M8 2Q9 7 14 8Q9 9 8 14Q7 9 2 8Q7 7 8 2Z",
        "M3 2H13Q15 2 15 4V12Q15 14 13 14H3Q1 14 1 12V4Q1 2 3 2Z M5 2V14 M9 8L12 5 M10 11L13 8",
        "M12 6a4 4 0 1 1-8 0a4 4 0 1 1 8 0M5 9L1 13",
    ];
    let items = [
        ("lab", "⚡", lang.text("Main Stage", "主舞台"), Stage),
        (
            "matrix",
            "❖",
            lang.text("Effect Matrix", "光学原语矩阵"),
            Matrix,
        ),
        ("s1", "✦", lang.text("Bento Stage", "首屏剧场"), Gallery(0)),
        ("s2", "◈", lang.text("Telemetry", "遥测工作台"), Gallery(1)),
        ("s3", "⌘", lang.text("Controls", "控件矩阵"), Gallery(2)),
        (
            "pulse",
            "✧",
            lang.text("Emit Signal Pulse", "发射信号脉冲"),
            Pulse,
        ),
        (
            "glass",
            "◇",
            lang.text("Clear Glass Studio", "玻璃工作台"),
            Glass,
        ),
        (
            "cmd",
            "⌕",
            lang.text("Command Palette", "命令面板"),
            Palette,
        ),
    ]
    .into_iter()
    .zip(artwork)
    .map(|((key, mark, label, action), path)| {
        let target = state.clone();
        let item = DockItem::new(key, mark, label, move || target.navigate(action));
        if let Ok(icon) = oxiview::Icon::from_svg_path(16., path) {
            item.artwork(icon.size(14.).stroke_width(1.2).color(if key == "lab" {
                p.amber
            } else {
                p.text_primary
            }))
        } else {
            item
        }
    })
    .collect();
    node()
        .style(Style {
            hit_test: false,
            z_index: Some(45),
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    bottom: Length::Points(16.),
                    left: Length::Points(0.),
                    right: Length::Points(11.),
                    top: Length::Auto,
                },
                justify_content: ContentAlignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(OpticalDock::new(p, items).view())
}

pub(super) fn command_palette_modal(
    state: &StudioState,
    p: LuminousPalette,
) -> Result<View, UiError> {
    let lang = state.lang();
    let items = palette_items(state);
    Ok(OpticalCommandPalette::new(p, state.palette_open, items)
        .map_err(to_ui_err)?
        .language(lang)
        .search_help(
            lang.text(
                "Search commands, effects or screens…",
                "搜索命令、效果或画廊…",
            ),
            command_footer(p, lang),
        )
        .view())
}

fn palette_items(state: &StudioState) -> Vec<LuminousCommandItem> {
    use StudioCommand::{
        Comet, Gallery, Glass, Island, Language, Matrix, Pulse, Replay, Theme, Tour,
    };
    let lang = state.lang();
    // Search both languages without changing the command identity or shortcut.
    [
        (
            "matrix",
            "Open the effect matrix",
            "打开光学原语矩阵",
            "M",
            Matrix,
        ),
        (
            "comet",
            "Switch comet trail mode",
            "切换彗星轨迹模式",
            "B",
            Comet,
        ),
        (
            "island",
            "Cycle status island",
            "切换灵动状态胶囊",
            "I",
            Island,
        ),
        ("tour", "Start the guided tour", "开始自动巡礼", "A", Tour),
        ("replay", "Replay the entrance", "重播入场动画", "R", Replay),
        ("pulse", "Emit a signal pulse", "发射信号脉冲", "P", Pulse),
        (
            "screen-1",
            "Gallery 1 · Bento Stage",
            "画廊 1 · 首屏剧场",
            "1",
            Gallery(0),
        ),
        (
            "screen-2",
            "Gallery 2 · Telemetry",
            "画廊 2 · 遥测工作台",
            "2",
            Gallery(1),
        ),
        (
            "screen-3",
            "Gallery 3 · Controls",
            "画廊 3 · 控件矩阵",
            "3",
            Gallery(2),
        ),
        (
            "glass",
            "Open Clear Glass Studio",
            "打开玻璃工作台",
            "4",
            Glass,
        ),
        (
            "theme",
            "Switch between light and dark themes",
            "切换浅色和深色主题",
            "T",
            Theme,
        ),
        ("language", "Switch to Chinese", "切换为英文", "", Language),
    ]
    .into_iter()
    .map(|(id, en, zh, key, cmd)| {
        let target = state.clone();
        use oxiview::IconName;
        let icon = match cmd {
            Matrix => IconName::Sliders,
            Comet | Pulse | Tour => IconName::Sparkles,
            Island => IconName::MoreHorizontal,
            Gallery(_) | Glass => IconName::Folder,
            Theme => IconName::Eye,
            _ => IconName::Command,
        };
        let aliases = match cmd {
            Gallery(_) => "stitch",
            Language => "中文 English en zh 语言",
            _ => "",
        };
        let item = LuminousCommandItem::new(id, lang.text(en, zh), move || target.navigate(cmd))
            .group(format!("{id} {en} {zh} {aliases}"))
            .icon(icon);
        if key.is_empty() {
            item
        } else {
            item.shortcut(key)
        }
    })
    .collect()
}

fn command_footer(p: LuminousPalette, lang: LuminousLanguage) -> View {
    let mut style = row(8.);
    style.layout.justify_content = ContentAlignment::SpaceBetween;
    style.layout.padding = Edges::symmetric(Length::Points(6.), Length::Points(4.));
    style.layout.border_width.top = 1.;
    style.border_color = p.border_hairline;
    let label = luminous_text_style(LuminousTypeRole::MonoMeta, p.text_secondary);
    node()
        .style(style)
        .child(
            node()
                .style(row(5.))
                .child(oxiview::luminous::LuminousKeycap::new(p, "↑").view())
                .child(oxiview::luminous::LuminousKeycap::new(p, "↓").view())
                .child(text(
                    lang.text("Navigate · Enter to run", "导航 · Enter 执行"),
                    label.clone(),
                )),
        )
        .child(text(lang.text("Esc to close", "Esc 关闭"), label))
}
