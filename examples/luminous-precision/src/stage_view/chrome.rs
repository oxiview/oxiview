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
    let labels = if compact {
        ["① 主舞台", "② 动态画廊", "③ 对比"]
    } else {
        [
            "① 动态交互主舞台 (WGSL + Spring + FLIP)",
            "② Stitch 3 屏动态画廊",
            "③ Before / After 对比",
        ]
    };
    let nav = DualSpeedSegmented::new(
        p,
        "Studio view switcher",
        state.active_view,
        ["stage", "gallery", "compare"]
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
        .semantics(NodeSemantics::new(SemanticRole::Toolbar, "Top studio bar"))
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
        .semantics(NodeSemantics::new(SemanticRole::Button, "Power mode"))
        .focusable(FocusPolicy::Tab)
        .on_action(
            Action::new("studio.playback", "Toggle stream"),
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
                        format!("{sample} · LIVE STREAM")
                    }
                } else if compact {
                    "SETTLED".into()
                } else {
                    "0.0 FPS · SETTLED".into()
                })
            },
        ));
    let mut layout = row(7.);
    layout.layout.flex_wrap = FlexWrap::Wrap;
    layout.layout.max_width = Length::Points(if compact { 464. } else { 536. });
    layout.layout.row_gap = Length::Points(7.);

    let mut group = node().style(layout).child(capsule);
    for (title, cmd) in [
        ("↻ 重播入场", StudioCommand::Replay),
        (
            if cfg!(target_os = "macos") {
                "⌘K"
            } else {
                "Ctrl K"
            },
            StudioCommand::Palette,
        ),
        ("浅/深色", StudioCommand::Theme),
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
        LuminousButton::new(p, if reduced { "RM: 开" } else { "RM: 关" })
            .variant(ButtonVariant::Secondary)
            .on_click(move || rm.toggle_reduced_motion())
            .view(),
    )
}

pub(super) fn bottom_optical_dock(state: &StudioState, p: LuminousPalette) -> View {
    use StudioCommand::{Compare, Gallery, Matrix, Palette, Pulse, Stage};
    let artwork = [
        "M9.5 1L2.5 9H7L6 15L13.5 6.5H9Z",
        "M8 1L10 3L8 5L6 3Z M3 6L5 8L3 10L1 8Z M13 6L15 8L13 10L11 8Z M8 11L10 13L8 15L6 13Z",
        "M8 1Q8.5 7.5 15 8Q8.5 8.5 8 15Q7.5 8.5 1 8Q7.5 7.5 8 1Z",
        "M8 1L15 8L8 15L1 8Z M8 4L12 8L8 12L4 8Z",
        "M5.75 5.75h-2a2 2 0 1 1 2-2v8.5a2 2 0 1 1-2-2h8.5a2 2 0 1 1-2 2v-8.5a2 2 0 1 1 2 2z",
        "M8 2Q9 7 14 8Q9 9 8 14Q7 9 2 8Q7 7 8 2Z",
        "M2 5H14L11 2M14 11H2L5 14",
        "M12 6a4 4 0 1 1-8 0a4 4 0 1 1 8 0M5 9L1 13",
    ];
    let items = [
        ("lab", "⚡", "动态主舞台", Stage),
        ("matrix", "❖", "8 大进阶原语矩阵", Matrix),
        ("s1", "✦", "Stitch 屏 1 · Bento 剧场", Gallery(0)),
        ("s2", "◈", "Stitch 屏 2 · 遥测工作台", Gallery(1)),
        ("s3", "⌘", "Stitch 屏 3 · ⌘K 毛玻璃", Gallery(2)),
        ("pulse", "✧", "发射信号脉冲", Pulse),
        ("compare", "⇄", "Before / After 对比", Compare),
        ("cmd", "⌕", "打开 ⌘K 命令面板", Palette),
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
    let items = palette_items(state);
    Ok(OpticalCommandPalette::new(p, state.palette_open, items)
        .map_err(to_ui_err)?
        .search_help(
            "输入命令过滤（如 pulse / stitch / theme / replay）...",
            command_footer(p),
        )
        .view())
}

fn palette_items(state: &StudioState) -> Vec<LuminousCommandItem> {
    use StudioCommand::{Comet, Compare, Gallery, Island, Matrix, Pulse, Replay, Theme, Tour};
    [
        (
            "matrix",
            "❖ 滚动至 8 大进阶光学原语矩阵 (Interactive Case Matrix)",
            "M",
            Matrix,
        ),
        (
            "comet",
            "☄ 切换 BorderTrail 白炽彗星 / 旧 Conic 对比",
            "B",
            Comet,
        ),
        (
            "island",
            "🏝 切换灵动状态胶囊 (DynamicStatusIsland)",
            "I",
            Island,
        ),
        (
            "tour",
            "▶ 运行自动动效编排巡礼 (Auto Choreography Tour)",
            "A",
            Tour,
        ),
        (
            "replay",
            "↻ 重播首屏入场动画 (BlurText + Stagger + Odometers)",
            "R",
            Replay,
        ),
        (
            "pulse",
            "⚡ 发射多跳信号光脉冲 (SignalPulseEdge)",
            "P",
            Pulse,
        ),
        (
            "screen-1",
            "🎨 打开 Stitch 动态屏 1：首屏剧场与 Bento 舞台",
            "1",
            Gallery(0),
        ),
        (
            "screen-2",
            "🎨 打开 Stitch 动态屏 2：10万点遥测与节点工作台",
            "2",
            Gallery(1),
        ),
        (
            "screen-3",
            "🎨 打开 Stitch 动态屏 3：光学毛玻璃 ⌘K 与控件矩阵",
            "3",
            Gallery(2),
        ),
        ("compare", "⇄ Before / After 视觉直观对比", "C", Compare),
        (
            "theme",
            "🌙 切换明暗外观 (Obsidian Dark / Porcelain Light)",
            "T",
            Theme,
        ),
        (
            "glass",
            "④ 打开 Clear Glass Studio 毛玻璃工作台",
            "4",
            StudioCommand::Glass,
        ),
    ]
    .into_iter()
    .map(|(id, title, key, cmd)| {
        let target = state.clone();
        use oxiview::IconName;
        let icon = match cmd {
            Matrix => Some(IconName::Sliders),
            Comet => Some(IconName::Sparkles),
            Island => Some(IconName::MoreHorizontal),
            Compare => Some(IconName::Copy),
            _ => None,
        };
        let display = if icon.is_some() {
            title.split_once(' ').map_or(title, |(_, rest)| rest)
        } else {
            title
        };
        let item = LuminousCommandItem::new(id, display, move || target.navigate(cmd))
            .group(id)
            .shortcut(key);
        match icon {
            Some(name) => item.icon(name),
            None => item,
        }
    })
    .collect()
}

fn command_footer(p: LuminousPalette) -> View {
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
                .child(text("0ms 瞬切导航 · Enter 执行", label.clone())),
        )
        .child(text("OpticalGlass · Layer 200", label))
}
