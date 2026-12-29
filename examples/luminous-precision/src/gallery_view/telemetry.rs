//! Split telemetry workspace with time windows, a shader graph and a live OKLCH inspector.

mod graph;
use super::overview::entrance;
use super::{
    LuminousPalette, StudioState, action, bar, chart, column, dot, icon, label, mono, pill, plate,
    row, segments, spacer, to_ui_err,
};
use oxiview::luminous::{LuminousButton, LuminousScrollArea, oklch_to_srgb, with_alpha};
use oxiview::style::{
    Alignment, Edges, FlexDirection, FlexWrap, LayoutStyle, Length, Overflow, Style,
};
use oxiview::{
    Color, CornerRadii, IconName, PointerCursor, Signal, Slider, UiError, View, node, signal,
};

const NAV: [(&str, IconName, &str); 6] = [
    ("Frame Telemetry", IconName::Sliders, "108k"),
    ("Signal Graph", IconName::Sparkles, "4"),
    ("Scene Layers", IconName::Copy, "18"),
    ("WGSL Shaders", IconName::File, "12"),
    ("Optical Glass", IconName::Eye, "3"),
    ("Pixel Snapshots", IconName::Clipboard, "6"),
];

#[derive(Clone, Copy)]
struct Inspector {
    channels: [Signal<f64>; 3],
    selected: Signal<usize>,
    pulse: Signal<u64>,
}

impl Inspector {
    fn new() -> Result<Self, UiError> {
        Ok(Self {
            channels: [
                signal(68.).map_err(to_ui_err)?,
                signal(19.).map_err(to_ui_err)?,
                signal(264.).map_err(to_ui_err)?,
            ],
            selected: signal(1).map_err(to_ui_err)?,
            pulse: signal(0).map_err(to_ui_err)?,
        })
    }
    fn tint(self) -> Result<Color, oxiview::ReactiveError> {
        let [l, c, h] = self.channels;
        Ok(oklch_to_srgb(
            l.get()? / 100.,
            c.get()? / 100.,
            h.get()?,
            1.,
        ))
    }
    fn emit(self) {
        let _ = self
            .pulse
            .set(self.pulse.get().unwrap_or(0).wrapping_add(1));
    }
}

pub(super) fn view(state: &StudioState, p: LuminousPalette) -> Result<View, UiError> {
    let model = Inspector::new()?;
    let window = signal(3).map_err(to_ui_err)?;
    let toolbar = toolbar(state, p, window, model)?;
    let mut legends = row(8.);
    for (name, color) in [
        ("GPU Frame", p.iris),
        ("Layout Pass", p.cyan),
        ("Scene Encode", p.text_primary),
    ] {
        legends = legends.child(pill(p).child(dot(color)).child(label(
            name,
            11.,
            500,
            p.text_primary,
        )));
    }
    let head = node()
        .style(Style {
            layout: LayoutStyle {
                align_items: Alignment::Center,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Length::Points(10.),
                row_gap: Length::Points(6.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(label(
            "108k-Point Frame Budget Telemetry",
            14.,
            600,
            p.text_primary,
        ))
        .child(spacer())
        .child(legends);
    let chart = plate(p, 0., 16., 12.)
        .child(head)
        .child(chart::plot(state, p, Some(window))?);
    let lower = node()
        .style(Style {
            layout: LayoutStyle {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Length::Points(16.),
                row_gap: Length::Points(16.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(entrance(graph::view(p, model)?, state, 90))
        .child(entrance(inspector(p, model), state, 135));
    let content = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.),
                padding: Edges::all(Length::Points(16.)),
                row_gap: Length::Points(16.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(entrance(chart, state, 45))
        .child(lower);
    let area = LuminousScrollArea::new(p);
    let rail = sidebar(state, p, model, area.clone())?;
    let body = node()
        .style(Style {
            layout: LayoutStyle {
                flex_grow: 1.,
                min_height: Length::Points(0.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(entrance(rail, state, 0))
        .child(area.vertical("Telemetry and graph", content));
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
        .child(toolbar)
        .child(body))
}

fn toolbar(
    state: &StudioState,
    p: LuminousPalette,
    window: Signal<usize>,
    model: Inspector,
) -> Result<View, UiError> {
    let palette = state.palette_open;
    let live = state.live_stream;
    let toolbar = bar(p, 44.)
        .child(
            row(6.)
                .child(dot(p.rose))
                .child(dot(p.text_secondary))
                .child(dot(p.cyan)),
        )
        .child(
            row(8.)
                .child(icon(IconName::File, p.text_secondary))
                .child(label("oxiview-bench", 12., 550, p.text_primary)),
        )
        .child(spacer())
        .child(
            pill(p)
                .child(dot(p.cyan))
                .child(mono("", p.text_primary).bind_text(move || {
                    Ok(if live.get()? {
                        "Sampling · 120 Hz"
                    } else {
                        "Sample · Paused"
                    }
                    .to_owned())
                })),
        )
        .child(segments(
            p,
            "Time window",
            window,
            &["1m", "5m", "15m", "Live"],
        )?)
        .child(spacer())
        .child(
            LuminousButton::new(p, "Emit Test Pulse")
                .on_click(move || model.emit())
                .view(),
        )
        .child(action(
            pill(p)
                .child(icon(IconName::Command, p.text_primary))
                .child(mono("K", p.text_primary)),
            "Find a command",
            move || {
                let _ = palette.set(true);
            },
        ));
    Ok(toolbar)
}
fn sidebar(
    state: &StudioState,
    p: LuminousPalette,
    model: Inspector,
    area: LuminousScrollArea,
) -> Result<View, UiError> {
    let selected = signal(0usize).map_err(to_ui_err)?;
    let mut rail = node().style(Style {
        background: p.base,
        border_color: p.border_hairline,
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            width: Length::Points(220.),
            flex_shrink: 0.,
            padding: Edges::symmetric(Length::Points(10.), Length::Points(12.)),
            border_width: Edges {
                right: 1.,
                ..Edges::all(0.)
            },
            row_gap: Length::Points(4.),
            ..Default::default()
        },
        ..Default::default()
    });
    for (idx, (name, _, _)) in NAV.into_iter().enumerate() {
        if idx == 0 || idx == 3 {
            rail = rail.child(
                node()
                    .style(Style {
                        layout: LayoutStyle {
                            padding: Edges::symmetric(Length::Points(10.), Length::Points(9.)),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .child(mono(
                        if idx == 0 {
                            "OBSERVABILITY"
                        } else {
                            "MATERIALS"
                        },
                        p.text_secondary,
                    )),
            );
        }
        let item = sidebar_item(p, selected, idx);
        let area = area.clone();
        let screen = state.gallery_render_mode;
        let active = state.active_view;
        let entry = action(item, name, move || {
            let _ = selected.set_if_changed(idx);
            match idx {
                1..=3 => {
                    let _ = model.selected.set_if_changed([0, 1, 3, 2][idx]);
                    model.emit();
                }
                4 => {
                    let _ = active.set_if_changed(3);
                }
                5 => {
                    let _ = screen.set_if_changed(1);
                }
                _ => {}
            }
        });
        rail = rail.child(entry.on_binding(move |_, sender| {
            oxiview::effect(move || {
                if selected.get()? == idx
                    && idx < 4
                    && let Some(vp) = area.viewport_node()
                {
                    sender
                        .update(vp, move |tree| {
                            let y = if idx == 0 {
                                0.
                            } else {
                                tree.scroll_max_offset(vp)?.y()
                            };
                            tree.set_scroll_offset(vp, oxiview::Point::new(0., y))
                                .map(|_| ())
                        })
                        .map_err(|e| oxiview::ReactiveError::User(e.to_string()))?;
                }
                Ok(())
            })
            .map(|_| ())
            .map_err(to_ui_err)
        }));
    }
    let vram = vram_pool(p);
    Ok(rail.child(spacer()).child(vram))
}

fn inspector(p: LuminousPalette, model: Inspector) -> View {
    let mut metrics = row(8.);
    let mut sliders = column(4.);
    for ((name, axis, max, min), value) in [
        ("Lightness", "L", 95., 10.),
        ("Chroma", "C", 37., 0.),
        ("Hue", "H", 360., 0.),
    ]
    .into_iter()
    .zip(model.channels)
    {
        let display = move || {
            let val = value.get()?;
            Ok(if axis == "H" {
                format!("{val:.0}°")
            } else {
                format!("{:.2}", val / 100.)
            })
        };
        metrics = metrics.child(
            node()
                .style(Style {
                    background: p.well,
                    border_radii: CornerRadii::uniform(7.),
                    layout: LayoutStyle {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.,
                        flex_basis: Length::Points(0.),
                        row_gap: Length::Points(4.),
                        padding: Edges::all(Length::Points(9.)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(label(name, 10., 500, p.text_secondary))
                .child(mono("", p.text_primary).bind_text(display)),
        );
        sliders = sliders
            .child(
                row(6.)
                    .child(label(format!("OKLCH {axis}"), 11., 450, p.text_secondary))
                    .child(spacer())
                    .child(mono("", p.text_primary).bind_text(display)),
            )
            .child(Slider::new(value, min..=max).step(1.).label(name).view());
    }
    let title = row(6.)
        .child(icon(IconName::Sliders, p.cyan))
        .child(label(
            "Optical Property Inspector",
            12.,
            600,
            p.text_primary,
        ))
        .child(spacer())
        .child(
            mono("", p.text_secondary)
                .bind_text(move || Ok(graph::NAMES[model.selected.get()?].to_owned())),
        );
    let response = spring_response(p, model);
    plate(p, 1., 16., 14.)
        .style_patch(oxiview::style::StylePatch {
            layout: oxiview::style::LayoutPatch {
                min_width: Some(Length::Points(306.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(title)
        .child(metrics)
        .child(sliders)
        .child(response)
}

fn sidebar_item(p: LuminousPalette, selected: Signal<usize>, idx: usize) -> View {
    let (name, glyph, count) = NAV[idx];
    node()
        .bind_style(move || {
            let active = selected.get()? == idx;
            Ok(Style {
                background: if active {
                    with_alpha(p.iris, 0.11)
                } else {
                    Color::from_rgba8(0, 0, 0, 0)
                },
                border_color: with_alpha(p.iris, if active { 1.0 } else { 0. }),
                border_radii: CornerRadii::uniform(8.),
                cursor: Some(PointerCursor::Hand),
                layout: LayoutStyle {
                    height: Length::Points(34.),
                    align_items: Alignment::Center,
                    column_gap: Length::Points(9.),
                    padding: Edges::symmetric(Length::Points(9.), Length::Points(0.)),
                    border_width: Edges {
                        left: 2.,
                        ..Edges::all(0.)
                    },
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .child(icon(glyph, p.text_secondary))
        .child(label(name, 12., 500, p.text_primary))
        .child(spacer())
        .child(mono(count, p.text_secondary))
}

fn vram_pool(p: LuminousPalette) -> View {
    plate(p, 0., 10., 6.)
        .child(
            row(6.)
                .child(label("VRAM Pool", 11., 450, p.text_secondary))
                .child(spacer())
                .child(mono("142.8 MB", p.text_primary)),
        )
        .child(node().style(Style {
            background: p.iris,
            border_radii: CornerRadii::uniform(2.),
            layout: LayoutStyle {
                height: Length::Points(4.),
                width: Length::Points(68.),
                ..Default::default()
            },
            ..Default::default()
        }))
}

fn spring_response(p: LuminousPalette, model: Inspector) -> View {
    node()
        .style(Style {
            background: p.well,
            border_radii: CornerRadii::uniform(9.),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                padding: Edges::all(Length::Points(10.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            row(8.)
                .child(label("Spring Response", 11., 600, p.text_primary))
                .child(spacer())
                .child(node().bind_style(move || {
                    Ok(Style {
                        background: model.tint()?,
                        border_radii: CornerRadii::uniform(4.),
                        layout: LayoutStyle {
                            width: Length::Points(36.),
                            height: Length::Points(9.),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                })),
        )
        .child(super::overview::response(p, 66., None))
        .child(mono("M  0.25       K  300       D  24", p.text_secondary))
}
