//! Before and after share a full-size canvas. The divider moves only their clips.

use crate::app::{StudioState, reactive_slot};
use crate::gallery_view::{art, segments};
use oxiview::desktop::PointerButton;
use oxiview::input::{NodeSemantics, PointerEventKind, SemanticRole};
use oxiview::luminous::{
    LuminousPalette, LuminousScrollArea, LuminousTypeRole, luminous_text_style,
};
use oxiview::style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, Position, Style,
};
use oxiview::{Color, CornerRadii, PointerCursor, Signal, Slider, UiError, View, node, text};

pub(crate) fn view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let ratio = state.split_ratio;
    let pair = state.compare_pair;
    let controls = node()
        .style(Style {
            layout: LayoutStyle {
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                flex_wrap: FlexWrap::Wrap,
                row_gap: Length::Points(8.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        flex_direction: FlexDirection::Column,
                        row_gap: Length::Points(4.),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(text(
                    "Before vs. After 视觉直观对比",
                    luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
                ))
                .child(text(
                    "左侧为 oxiview 原始快照，右侧为 Luminous Precision 设计稿。",
                    luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
                )),
        )
        .child(segments(
            palette,
            "Comparison pair",
            pair,
            &[
                "工作台对比 (Workbench vs Telemetry)",
                "控件看板对比 (DevTools vs Stage)",
            ],
        )?);
    let stage = reactive_slot(
        Style {
            layout: LayoutStyle {
                width: Length::Percent(1.),
                aspect_ratio: Some(1.6),
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        },
        move || pair.get(),
        move |index| curtain(palette, ratio, index),
    );
    let slider = ratio_slider(palette, ratio);
    let stack = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.),
                padding: Edges::all(Length::Points(24.)),
                row_gap: Length::Points(14.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(controls)
        .child(stage)
        .child(slider);
    Ok(LuminousScrollArea::new(palette).vertical("Compare scroll", stack))
}

fn curtain(p: LuminousPalette, ratio: Signal<f64>, pair: usize) -> Result<View, UiError> {
    Ok(node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Comparison stage"))
        .style(Style {
            overflow: Overflow::Clip,
            border_radii: CornerRadii::uniform(14.),
            background: p.base,
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.),
                height: Length::Percent(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(pane(pair, ratio, Side::Before)?)
        .child(pane(pair, ratio, Side::After)?)
        .child(tag(true))
        .child(tag(false))
        .child(divider(p, ratio)))
}

fn tag(before: bool) -> View {
    let (label, ink) = if before {
        (
            "BEFORE  ·  oxiview 原始快照",
            Color::from_rgba8(253, 164, 175, 255),
        )
    } else {
        (
            "AFTER  ·  Luminous Precision",
            Color::from_rgba8(110, 231, 183, 255),
        )
    };
    node()
        .style(Style {
            hit_test: false,
            background: Color::from_rgba8(9, 10, 13, 215),
            border_color: Color::from_rgba8(255, 255, 255, 41),
            border_radii: CornerRadii::uniform(14.),
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges {
                    left: if before {
                        Length::Points(12.)
                    } else {
                        Length::Auto
                    },
                    right: if before {
                        Length::Auto
                    } else {
                        Length::Points(12.)
                    },
                    top: Length::Points(12.),
                    bottom: Length::Auto,
                },
                padding: Edges::symmetric(Length::Points(10.), Length::Points(4.)),
                border_width: Edges::all(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            label,
            luminous_text_style(LuminousTypeRole::MonoMeta, ink),
        ))
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Before,
    After,
}

fn pane(pair: usize, ratio: Signal<f64>, side: Side) -> Result<View, UiError> {
    let before = side == Side::Before;
    let anchor = |side: Side| {
        let zero = Length::Points(0.);
        Edges {
            top: zero,
            bottom: zero,
            left: if side == Side::Before {
                zero
            } else {
                Length::Auto
            },
            right: if side == Side::Before {
                Length::Auto
            } else {
                zero
            },
        }
    };
    let fraction = move || {
        let t = ratio.get()?.clamp(5., 95.) / 100.;
        Ok::<_, oxiview::ReactiveError>(if before { t } else { 1. - t })
    };
    let canvas = node()
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            if before {
                "Linear sample"
            } else {
                "Luminous sample"
            },
        ))
        .bind_style(move || {
            Ok(Style {
                background: Color::from_rgba8(13, 14, 17, 255),
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: anchor(side),
                    width: Length::Percent(1. / fraction()?),
                    flex_direction: FlexDirection::Column,
                    justify_content: ContentAlignment::Center,
                    align_items: Alignment::Center,
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .child(art::comparison(pair, before)?);
    Ok(node()
        .bind_style(move || {
            Ok(Style {
                overflow: Overflow::Clip,
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: anchor(side),
                    width: Length::Percent(fraction()?),
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .child(canvas))
}

fn divider(p: LuminousPalette, ratio: Signal<f64>) -> View {
    node()
        .semantics(NodeSemantics::new(
            SemanticRole::Generic,
            "Split curtain divider",
        ))
        .bind_style(move || {
            Ok(Style {
                cursor: Some(PointerCursor::ColResize),
                z_index: Some(1),
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges {
                        top: Length::Points(0.),
                        bottom: Length::Points(0.),
                        left: Length::Percent(ratio.get()?.clamp(5., 95.) / 100.),
                        right: Length::Auto,
                    },
                    margin: Edges {
                        left: Length::Points(-17.),
                        ..Edges::all(Length::Points(0.))
                    },
                    width: Length::Points(34.),
                    justify_content: ContentAlignment::Center,
                    align_items: Alignment::Center,
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .on_pointer(move |event, tree, commands| {
            let id = event.current_target;
            match event.kind {
                PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                    commands.capture(id);
                }
                PointerEventKind::Move if tree.capture_holder() == Some(id) => {
                    if let Ok(Some(stage)) = tree.parent(id)
                        && let Ok(rect) = tree.bounds(stage)
                        && rect.size().width() > 0.
                    {
                        let next =
                            100. * (event.position.x() - rect.origin().x()) / rect.size().width();
                        let _ = ratio.set_if_changed(next.clamp(5., 95.).round());
                    }
                }
                PointerEventKind::Up
                    if event.button == Some(PointerButton::Primary)
                        && tree.capture_holder() == Some(id) =>
                {
                    commands.release_capture(id);
                }
                _ => return,
            }
            commands.stop_propagation();
        })
        .child(node().style(Style {
            hit_test: false,
            background: p.cyan,
            box_shadow: vec![BoxShadow {
                blur: 14.,
                ..BoxShadow::new(oxiview::luminous::with_alpha(p.cyan, 0.28))
            }],
            layout: LayoutStyle {
                width: Length::Points(2.),
                height: Length::Percent(1.),
                ..Default::default()
            },
            ..Default::default()
        }))
        .child(
            node()
                .style(Style {
                    hit_test: false,
                    background: p.cta_bg,
                    border_color: p.cta_bg,
                    border_radii: CornerRadii::uniform(17.),
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        width: Length::Points(34.),
                        height: Length::Points(34.),
                        border_width: Edges::all(1.),
                        align_items: Alignment::Center,
                        justify_content: ContentAlignment::Center,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(
                    oxiview::Icon::new(oxiview::IconName::ChevronLeft)
                        .size(12.)
                        .color(p.cta_fg)
                        .view(),
                )
                .child(
                    oxiview::Icon::new(oxiview::IconName::ChevronRight)
                        .size(12.)
                        .color(p.cta_fg)
                        .view(),
                ),
        )
}

fn ratio_slider(palette: LuminousPalette, ratio: Signal<f64>) -> View {
    node()
        .style(Style {
            layout: LayoutStyle {
                column_gap: Length::Points(12.),
                align_items: Alignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            "对比切片位置",
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        ))
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        flex_grow: 1.,
                        flex_direction: FlexDirection::Column,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(
                    Slider::new(ratio, 5.0..=95.0)
                        .step(1.)
                        .label("Before After Split Curtain")
                        .view(),
                ),
        )
        .child(
            text(
                "",
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_primary),
            )
            .bind_text(move || Ok(format!("{:.0}%", ratio.get()?))),
        )
}
