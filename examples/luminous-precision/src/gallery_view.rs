//! Three independent desktop compositions, with an alternate view of their original artwork.

pub(crate) mod art;
mod chart;
mod controls;
mod overview;
mod telemetry;

use crate::app::{StudioState, reactive_col, to_ui_err};
use oxiview::input::{Action, FocusPolicy, NodeSemantics, SemanticRole};
use oxiview::luminous::{
    DualSpeedSegmented, LuminousAppearance, LuminousPalette, LuminousScrollArea,
    LuminousSegmentOption, LuminousTypeRole, luminous_text_style, with_alpha,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, StateVariant, Style, StylePatch,
};
use oxiview::{
    Color, CornerRadii, Icon, IconName, PointerCursor, Signal, UiError, View, node, text,
};

pub(crate) fn view(state: &StudioState, outer: LuminousPalette) -> Result<View, UiError> {
    let screen = state.gallery_screen;
    let mode = state.gallery_render_mode;
    let switcher = segments(
        outer,
        "Gallery screen selector",
        screen,
        &[
            "1 · 首屏剧场与 Bento 舞台",
            "2 · 10万点遥测与节点工作台",
            "3 · 光学毛玻璃 ⌘K 与控件矩阵",
        ],
    )?;
    let toolbar = node()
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
                .child(label("1  2  3  切屏", 11., 500, outer.text_secondary))
                .child(segments(
                    outer,
                    "Gallery render mode",
                    mode,
                    &["动态演示", "高清渲染图"],
                )?),
        );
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
                    .child(art::still(index)?);
                LuminousScrollArea::new(p).vertical("Original gallery artwork", frame)
            } else {
                live_screen(&studio, p, index)?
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
            "3-Screen desktop gallery",
        ))
        .child(toolbar)
        .child(frame))
}

pub(crate) fn segments(
    p: LuminousPalette,
    name: &str,
    selected: Signal<usize>,
    labels: &[&str],
) -> Result<View, UiError> {
    let options = labels
        .iter()
        .map(|&s| LuminousSegmentOption::new(s, s))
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

fn live_screen(state: &StudioState, p: LuminousPalette, index: usize) -> Result<View, UiError> {
    let dialog = oxiview::signal(index == 2).map_err(to_ui_err)?;
    let content = match index {
        1 => telemetry::view(state, p)?,
        2 => controls::view(state, p, dialog)?,
        _ => overview::view(state, p)?,
    };
    let header = navigation(state, p, index, dialog);
    let footer = bar(p, 38.)
        .child(mono(
            "oxiview Luminous Precision  ·  wgpu  ·  Simulated telemetry",
            p.text_secondary,
        ))
        .child(spacer())
        .child(mono("Cmd K  Command", p.text_secondary))
        .child(mono("↔  0 ms Nav", p.text_secondary))
        .child(mono("Telemetry", p.cyan));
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

fn navigation(state: &StudioState, p: LuminousPalette, index: usize, dialog: Signal<bool>) -> View {
    let mut header = bar(p, 48.).child(brand(p, index));
    let screen = state.gallery_screen;
    for (id, name) in [(0, "Stage"), (2, "Components"), (1, "Telemetry & Graph")] {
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
    let active = state.active_view;
    let palette = state.palette_open;
    let theme = state.clone();
    let live = state.live_stream;
    header = header
        .child(action(
            label("Compositing", 12., 400, p.text_secondary),
            "Compositing",
            move || {
                let _ = active.set_if_changed(3);
            },
        ))
        .child(action(
            label("Patterns", 12., 400, p.text_secondary),
            "Patterns",
            move || {
                let _ = active.set_if_changed(0);
            },
        ))
        .child(spacer())
        .child(
            pill(p)
                .child(dot(p.cyan))
                .child(mono("", p.text_secondary).bind_text(move || {
                    Ok(if live.get()? {
                        "wgpu · 120 Hz sample"
                    } else {
                        "wgpu · Paused"
                    }
                    .to_owned())
                })),
        );
    if index != 1 {
        let search = pill(p)
            .child(icon(IconName::Search, p.text_secondary))
            .child(label("Quick Find…", 12., 400, p.text_secondary))
            .child(mono("Cmd K", p.text_secondary));
        header = header.child(action(search, "Quick Find", move || {
            let _ = if index == 2 {
                dialog.set(true)
            } else {
                palette.set(true)
            };
        }));
    }
    header = header.child(action(
        icon(IconName::Sparkles, p.text_primary),
        "Toggle appearance",
        move || theme.toggle_appearance(),
    ));
    header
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
