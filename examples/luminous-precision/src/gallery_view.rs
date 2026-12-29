//! Three independent desktop compositions, with an alternate view of their original artwork.

pub(crate) mod art;
mod chart;
mod controls;
mod overview;
mod telemetry;

use crate::app::{StudioCommand, StudioState, reactive_col, to_ui_err};
use oxiview::input::{Action, FocusPolicy, NodeSemantics, SemanticRole};
use oxiview::luminous::{
    DualSpeedSegmented, LuminousAppearance, LuminousLanguage, LuminousPalette, LuminousScrollArea,
    LuminousSegmentOption, LuminousTypeRole, luminous_text_style, with_alpha,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, StateVariant, Style, StylePatch,
};
use oxiview::{
    Color, CornerRadii, Icon, IconName, PointerCursor, ReactiveError, Signal, UiError, View, node,
    signal, text,
};

// The stage rebuilds its gallery on a language or theme change. Keep committed
// values in the studio's scope and give each new editor its own input session.
#[derive(Clone, Copy)]
pub(crate) struct GalleryState {
    search_open: Signal<bool>,
    search_query: Signal<String>,
    density: Signal<bool>,
    hdr: Signal<bool>,
    selected_pass: Signal<usize>,
    pass_filter: Signal<String>,
    address: Signal<String>,
}

impl GalleryState {
    pub(crate) fn new() -> Result<Self, ReactiveError> {
        Ok(Self {
            search_open: signal(true)?,
            search_query: signal(String::new())?,
            density: signal(false)?,
            hdr: signal(false)?,
            selected_pass: signal(1)?,
            pass_filter: signal("wgpu::RenderPass".to_owned())?,
            address: signal("0xFF_D3A1_21_FF9_72".to_owned())?,
        })
    }
}

const COMMAND_KEY: &str = if cfg!(target_os = "macos") {
    "⌘K"
} else {
    "Ctrl K"
};

pub(crate) fn view(state: &StudioState, outer: LuminousPalette) -> Result<View, UiError> {
    let lang = state.lang();
    let screen = state.gallery_screen;
    let mode = state.gallery_render_mode;
    let toolbar = toolbar(outer, lang, screen, mode)?;
    let studio = state.clone();
    let frame = reactive_col(
        true,
        move || Ok((screen.get()?, mode.get()?)),
        move |(index, display)| {
            let p = screen_palette(outer);
            let content = if display == 1 {
                let frame = node()
                    .style(Style {
                        layout: LayoutStyle {
                            padding: Edges::all(Length::Points(16.)),
                            width: Length::Percent(1.),
                            flex_direction: FlexDirection::Column,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .child(art::still(index, &studio)?);
                LuminousScrollArea::new(p)
                    .vertical(lang.text("Original gallery artwork", "画廊原稿"), frame)
            } else {
                live_screen(&studio, p, index, lang)?
            };
            Ok(node()
                .style(Style {
                    background: p.canvas,
                    border_color: outer.border_hairline,
                    border_radii: CornerRadii::uniform(14.),
                    overflow: Overflow::Clip,
                    layout: LayoutStyle {
                        flex_grow: 1.,
                        min_height: Length::Points(0.),
                        flex_direction: FlexDirection::Column,
                        border_width: Edges::all(1.),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(content))
        },
    );
    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                width: Length::Percent(1.),
                height: Length::Percent(1.),
                flex_direction: FlexDirection::Column,
                padding: Edges::symmetric(Length::Points(20.), Length::Points(14.)),
                row_gap: Length::Points(12.),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            lang.text("3-Screen desktop gallery", "三屏桌面画廊"),
        ))
        .child(toolbar)
        .child(frame))
}

fn toolbar(
    outer: LuminousPalette,
    lang: LuminousLanguage,
    screen: Signal<usize>,
    mode: Signal<usize>,
) -> Result<View, UiError> {
    let switcher = segments(
        outer,
        lang.text("Gallery screen selector", "选择画廊画面"),
        screen,
        &[
            lang.text("1 · Stage & Bento", "1 · 首屏剧场与 Bento 舞台"),
            lang.text("2 · Telemetry & graph", "2 · 10.8 万点遥测与节点图"),
            lang.text("3 · Commands & controls", "3 · 命令与控件矩阵"),
        ],
    )?;
    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_wrap: FlexWrap::Wrap,
                justify_content: ContentAlignment::SpaceBetween,
                column_gap: Length::Points(12.),
                row_gap: Length::Points(8.),
                align_items: Alignment::Center,
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(switcher)
        .child(
            row(10.)
                .child(label(
                    lang.text("1  2  3  Switch screens", "1  2  3  切屏"),
                    11.,
                    500,
                    outer.text_secondary,
                ))
                .child(segments(
                    outer,
                    lang.text("Gallery render mode", "画廊显示模式"),
                    mode,
                    &[
                        lang.text("Live demo", "动态演示"),
                        lang.text("Original artwork", "高清原稿"),
                    ],
                )?),
        ))
}

fn segments(
    p: LuminousPalette,
    name: &str,
    selected: Signal<usize>,
    labels: &[&str],
) -> Result<View, UiError> {
    let options = labels
        .iter()
        .enumerate()
        .map(|(index, &label)| LuminousSegmentOption::new(index.to_string(), label))
        .collect();
    DualSpeedSegmented::new(p, name, selected, options)
        .map(|widget| widget.view())
        .map_err(to_ui_err)
}

// The three design exports use a cooler graphite palette inside their desktop frame.
fn screen_palette(mut p: LuminousPalette) -> LuminousPalette {
    if p.appearance == LuminousAppearance::ObsidianDark {
        let rgb = |r, g, b| Color::from_rgba8(r, g, b, 255);
        p.canvas = rgb(13, 14, 17);
        p.base = rgb(18, 19, 24);
        p.plate = rgb(23, 25, 31);
        p.well = rgb(0, 0, 0);
        p.iris = rgb(138, 149, 255);
        p.cyan = rgb(125, 233, 255);
        p.text_primary = rgb(227, 229, 241);
        p.text_secondary = rgb(168, 171, 182);
        p.border_hairline = Color::from_rgba8(130, 136, 159, 52);
        p.glass_fill = with_alpha(p.plate, 0.84);
    }
    p
}

fn live_screen(
    state: &StudioState,
    p: LuminousPalette,
    index: usize,
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let dialog = state.gallery.search_open;
    let content = match index {
        1 => telemetry::view(state, p, lang)?,
        2 => controls::view(state, p, dialog, lang)?,
        _ => overview::view(state, p, lang)?,
    };
    let header = navigation(state, p, index, lang);
    let footer = bar(p, 38.)
        .child(mono(
            lang.text(
                "oxiview Luminous Precision  ·  wgpu  ·  Simulated telemetry",
                "oxiview Luminous Precision  ·  wgpu  ·  模拟遥测",
            ),
            p.text_secondary,
        ))
        .child(spacer())
        .child(mono(
            format!(
                "{COMMAND_KEY}  {}",
                lang.text("Command palette", "命令面板")
            ),
            p.text_secondary,
        ))
        .child(mono(
            lang.text("↔  0 ms Nav", "↔  0 ms 导航"),
            p.text_secondary,
        ))
        .child(mono(lang.text("Telemetry", "遥测"), p.cyan));
    Ok(node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.,
                min_height: Length::Points(0.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(header)
        .child(content)
        .child(footer))
}

fn navigation(
    state: &StudioState,
    p: LuminousPalette,
    index: usize,
    lang: LuminousLanguage,
) -> View {
    let mut header = bar(p, 48.).child(brand(p, index));
    let screen = state.gallery_screen;
    for (id, name) in [
        (0, lang.text("Stage", "舞台")),
        (2, lang.text("Components", "组件")),
        (1, lang.text("Telemetry & Graph", "遥测与节点图")),
    ] {
        let selected = id == index;
        let nav = node()
            .style(Style {
                border_color: p.iris,
                cursor: Some(PointerCursor::Hand),
                layout: LayoutStyle {
                    align_items: Alignment::Center,
                    padding: Edges::symmetric(Length::Points(4.), Length::Points(6.)),
                    border_width: Edges {
                        bottom: if selected { 2. } else { 0. },
                        ..Edges::all(0.)
                    },
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(label(
                name,
                12.,
                if selected { 600 } else { 400 },
                if selected {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            ));
        header = header.child(action(nav, name, move || {
            let _ = screen.set_if_changed(id);
        }));
    }
    for (name, command) in [
        (lang.text("Compositing", "合成"), StudioCommand::Glass),
        (lang.text("Patterns", "设计模式"), StudioCommand::Stage),
    ] {
        let studio = state.clone();
        header = header.child(action(
            label(name, 12., 400, p.text_secondary),
            name,
            move || {
                studio.navigate(command);
            },
        ));
    }
    let theme = state.clone();
    let live = state.live_stream;
    header = header
        .child(spacer())
        .child(
            pill(p)
                .child(dot(p.cyan))
                .child(mono("", p.text_secondary).bind_text(move || {
                    Ok(if live.get()? {
                        lang.text("wgpu · 120 Hz sample", "wgpu · 120 Hz 采样")
                    } else {
                        lang.text("wgpu · Paused", "wgpu · 已暂停")
                    }
                    .to_owned())
                })),
        );
    if index != 1 {
        header = header.child(quick_find(state, p, index == 2, lang));
    }
    header.child(action(
        icon(IconName::Sparkles, p.text_primary),
        lang.text("Toggle appearance", "切换外观"),
        move || theme.toggle_appearance(),
    ))
}

fn quick_find(
    state: &StudioState,
    p: LuminousPalette,
    local: bool,
    lang: LuminousLanguage,
) -> View {
    let search = pill(p)
        .child(icon(IconName::Search, p.text_secondary))
        .child(label(
            lang.text("Quick Find…", "快速查找…"),
            12.,
            400,
            p.text_secondary,
        ));
    let name = lang.text("Quick Find", "快速查找");
    // The matrix has its own search. The keyboard shortcut opens the global palette.
    if local {
        let dialog = state.gallery.search_open;
        let query = state.gallery.search_query;
        return action(search, name, move || {
            if matches!(dialog.get(), Ok(false)) {
                let _ = query.set_if_changed(String::new());
                let _ = dialog.set(true);
            }
        });
    }
    let palette = state.palette_open;
    action(
        search.child(mono(COMMAND_KEY, p.text_secondary)),
        name,
        move || {
            let _ = palette.set(true);
        },
    )
}

fn brand(p: LuminousPalette, index: usize) -> View {
    let mut brand = row(8.);
    if index == 0 {
        for color in [p.rose, p.cyan, p.iris] {
            brand = brand.child(dot(color));
        }
    }
    brand
        .child(icon(IconName::Sparkles, p.iris))
        .child(label("oxiview", 14., 650, p.text_primary))
}

fn bar(p: LuminousPalette, height: f64) -> View {
    node().style(Style {
        background: p.canvas,
        border_color: p.border_hairline,
        layout: LayoutStyle {
            flex_shrink: 0.,
            align_items: Alignment::Center,
            column_gap: Length::Points(20.),
            height: Length::Points(height),
            padding: Edges::symmetric(Length::Points(16.), Length::Points(0.)),
            border_width: Edges {
                bottom: 1.,
                ..Edges::all(0.)
            },
            ..Default::default()
        },
        ..Default::default()
    })
}

fn label(source: impl Into<String>, size: f64, weight: u16, color: Color) -> View {
    let mut style = luminous_text_style(LuminousTypeRole::Body, color);
    style.font_size = size;
    style.weight = weight;
    style.line_height = 1.35;
    text(source, style)
}

fn mono(source: impl Into<String>, color: Color) -> View {
    text(
        source,
        luminous_text_style(LuminousTypeRole::MonoMeta, color),
    )
}

fn action(view: View, name: &str, run: impl Fn() + 'static) -> View {
    view.focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, name))
        .style_variant(
            StateVariant::Hovered,
            StylePatch {
                background: Some(Color::from_rgba8(128, 132, 161, 36)),
                ..Default::default()
            },
        )
        .style_variant(
            StateVariant::Focused,
            StylePatch {
                focus_ring: Some(oxiview::style::FocusRing {
                    color: Color::from_rgba8(138, 149, 255, 255),
                    width: 2.,
                }),
                ..Default::default()
            },
        )
        .on_action(Action::new("gallery.activate", name), move |_, _, _| run())
        .activate_with("gallery.activate")
}

fn row(gap: f64) -> View {
    node().style(Style {
        layout: LayoutStyle {
            align_items: Alignment::Center,
            column_gap: Length::Points(gap),
            ..Default::default()
        },
        ..Default::default()
    })
}
fn column(gap: f64) -> View {
    node().style(Style {
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(gap),
            ..Default::default()
        },
        ..Default::default()
    })
}
fn spacer() -> View {
    node().style(Style {
        layout: LayoutStyle {
            flex_grow: 1.,
            ..Default::default()
        },
        ..Default::default()
    })
}
fn icon(name: IconName, color: Color) -> View {
    Icon::new(name).color(color).view()
}

fn pill(p: LuminousPalette) -> View {
    node().style(Style {
        background: p.well,
        border_color: p.border_hairline,
        border_radii: CornerRadii::uniform(14.),
        layout: LayoutStyle {
            align_items: Alignment::Center,
            column_gap: Length::Points(7.),
            padding: Edges::symmetric(Length::Points(10.), Length::Points(4.)),
            border_width: Edges::all(1.),
            ..Default::default()
        },
        ..Default::default()
    })
}
fn dot(color: Color) -> View {
    node().style(Style {
        background: color,
        border_radii: CornerRadii::uniform(4.),
        layout: LayoutStyle {
            width: Length::Points(7.),
            height: Length::Points(7.),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn plate(p: LuminousPalette, weight: f64, padding: f64, gap: f64) -> View {
    node().style(Style {
        background: p.plate,
        border_color: p.border_hairline,
        border_radii: CornerRadii::uniform(12.),
        box_shadow: vec![BoxShadow {
            offset_y: 1.,
            inset: true,
            ..BoxShadow::new(p.catchlight)
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            flex_grow: weight,
            flex_basis: if weight > 0. {
                Length::Points(0.)
            } else {
                Length::Auto
            },
            min_width: Length::Points(0.),
            border_width: Edges::all(1.),
            padding: Edges::all(Length::Points(padding)),
            row_gap: Length::Points(gap),
            ..Default::default()
        },
        ..Default::default()
    })
}

#[cfg(test)]
mod tests;
