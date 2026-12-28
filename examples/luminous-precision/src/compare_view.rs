//! Two full-width renderings share a logical coordinate system. Dragging only moves their clips.

use crate::app::StudioState;
use oxiview::desktop::PointerButton;
use oxiview::input::{NodeSemantics, PointerEventKind, SemanticRole};
use oxiview::luminous::{
    CometBorderTrail, CometMode, CometTrailOptions, LuminousAppearance, LuminousPalette,
    LuminousScrollArea, LuminousTypeRole, luminous_text_style,
};
use oxiview::style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style, linear::LinearPalette,
};
use oxiview::{CornerRadii, PointerCursor, Signal, Slider, UiError, View, node, text};

pub(crate) fn view(state: &StudioState, palette: LuminousPalette) -> Result<View, UiError> {
    let ratio = state.split_ratio;
    let controls = node()
        .style(Style {
            layout: LayoutStyle {
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            "Material comparison",
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        width: Length::Points(268.0),
                        flex_direction: FlexDirection::Column,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(
                    text(
                        "",
                        luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
                    )
                    .bind_text(move || Ok(format!("Drag the divider    {:.0}%", ratio.get()?))),
                )
                .child(
                    Slider::new(ratio, 5.0..=95.0)
                        .step(1.0)
                        .label("Before After Split Curtain")
                        .view(),
                ),
        );
    let stage = node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Comparison stage"))
        .style(Style {
            overflow: Overflow::Clip,
            border_radii: CornerRadii::uniform(16.),
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.),
                height: Length::Points(488.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(pane(palette, ratio, Side::Before))
        .child(pane(palette, ratio, Side::After))
        .child(divider(palette, ratio));
    let stack = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.),
                padding: Edges::all(Length::Points(24.)),
                row_gap: Length::Points(16.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(controls)
        .child(stage);
    Ok(LuminousScrollArea::new(palette).vertical("Compare scroll", stack))
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Before,
    After,
}

fn pane(palette: LuminousPalette, ratio: Signal<f64>, side: Side) -> View {
    let before = side == Side::Before;
    let linear = LinearPalette::for_dark(palette.appearance == LuminousAppearance::ObsidianDark);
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
                background: if before {
                    linear.container
                } else {
                    palette.plate
                },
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
        .child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        inset: Edges {
                            top: Length::Points(22.),
                            left: if before {
                                Length::Points(24.)
                            } else {
                                Length::Auto
                            },
                            right: if before {
                                Length::Auto
                            } else {
                                Length::Points(24.)
                            },
                            bottom: Length::Auto,
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(text(
                    if before {
                        "01   Linear Precision"
                    } else {
                        "02   Luminous Precision"
                    },
                    luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
                )),
        )
        .child(sample(palette, linear, side));
    node()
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
        .child(canvas)
}

fn sample(p: LuminousPalette, l: LinearPalette, side: Side) -> View {
    let before = side == Side::Before;
    let mut card = node()
        .style(Style {
            background: if before { l.elevated } else { p.glass_fill },
            border_radii: CornerRadii::uniform(if before { 8. } else { 16. }),
            border_color: if before {
                l.border_subtle
            } else {
                p.border_strong
            },
            layout: LayoutStyle {
                width: Length::Percent(0.72),
                max_width: Length::Points(880.),
                flex_direction: FlexDirection::Column,
                padding: Edges::all(Length::Points(24.)),
                border_width: Edges::all(1.),
                row_gap: Length::Points(8.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            "Frame pipeline",
            luminous_text_style(
                LuminousTypeRole::SectionTitle,
                if before {
                    l.text_primary
                } else {
                    p.text_primary
                },
            ),
        ))
        .child(text(
            "Render passes    /    Simulated durations",
            luminous_text_style(
                LuminousTypeRole::Body,
                if before {
                    l.text_secondary
                } else {
                    p.text_secondary
                },
            ),
        ));
    for (idx, (label, duration)) in [
        ("Prepare geometry", "0.23 ms"),
        ("Composite optical layers", "0.54 ms"),
        ("Encode scene", "0.72 ms"),
        ("Present frame", "0.18 ms"),
    ]
    .into_iter()
    .enumerate()
    {
        card = card.child(pass_row(p, l, before, idx == 1, label, duration));
    }
    card
}

fn pass_row(
    p: LuminousPalette,
    l: LinearPalette,
    before: bool,
    selected: bool,
    label: &str,
    duration: &str,
) -> View {
    let ink = match (before, selected) {
        (true, true) => l.on_accent,
        (true, false) => l.text_primary,
        (false, _) => p.text_primary,
    };
    let content = node()
        .style(Style {
            layout: LayoutStyle {
                width: Length::Percent(1.),
                height: Length::Points(22.),
                justify_content: ContentAlignment::SpaceBetween,
                align_items: Alignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(text(
            label,
            luminous_text_style(LuminousTypeRole::Body, ink),
        ))
        .child(text(
            duration,
            luminous_text_style(
                LuminousTypeRole::MonoMeta,
                if selected && !before { p.cyan } else { ink },
            ),
        ));
    if selected && !before {
        CometBorderTrail::new(p, content)
            .options(CometTrailOptions::default().mode(CometMode::DualFiber))
            .active(false)
            .padding(12.)
            .view()
    } else {
        node()
            .style(Style {
                background: if selected {
                    l.accent
                } else if before {
                    l.container
                } else {
                    p.plate
                },
                border_radii: CornerRadii::uniform(if before { 8. } else { 12. }),
                layout: LayoutStyle {
                    padding: Edges::all(Length::Points(12.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(content)
    }
}

fn divider(p: LuminousPalette, ratio: Signal<f64>) -> View {
    let mut dragging = false;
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
                        left: Length::Points(-14.),
                        ..Edges::all(Length::Points(0.))
                    },
                    width: Length::Points(28.),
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
                    dragging = true;
                    commands.capture(id);
                }
                PointerEventKind::Move if dragging => {
                    if let Ok(Some(stage)) = tree.parent(id)
                        && let Ok(rect) = tree.bounds(stage)
                        && rect.size().width() > 0.
                    {
                        let next =
                            100. * (event.position.x() - rect.origin().x()) / rect.size().width();
                        let _ = ratio.set_if_changed(next.clamp(5., 95.).round());
                    }
                }
                PointerEventKind::Up | PointerEventKind::Cancel if dragging => {
                    dragging = false;
                    commands.release_capture(id);
                }
                _ => return,
            }
            commands.stop_propagation();
        })
        .child(node().style(Style {
            hit_test: false,
            background: p.cyan,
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
                    background: p.plate,
                    border_color: p.cyan,
                    border_radii: CornerRadii::uniform(14.),
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        width: Length::Points(28.),
                        height: Length::Points(44.),
                        border_width: Edges::all(1.),
                        align_items: Alignment::Center,
                        justify_content: ContentAlignment::Center,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(text(
                    "II",
                    luminous_text_style(LuminousTypeRole::CardTitle, p.cyan),
                )),
        )
}
