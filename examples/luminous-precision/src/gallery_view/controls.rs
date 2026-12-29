//! Component matrix and workbench-local command search. The gallery controls remain accessible
//! while the local glass sheet is open.

mod search;
use super::overview::entrance;
use super::{
    LuminousPalette, StudioState, action, column, icon, label, mono, pill, plate, row, spacer,
    to_ui_err,
};
use oxiview::luminous::{
    ButtonVariant, LuminousButton, LuminousScrollArea, LuminousTypeRole, SquishSwitch,
    luminous_text_style, with_alpha,
};
use oxiview::style::{
    Alignment, Edges, FlexDirection, FlexWrap, LayoutPatch, LayoutStyle, Length, Overflow,
    Position, Style, StylePatch,
};
use oxiview::{CornerRadii, IconName, Signal, TextField, UiError, View, node, show, signal};

pub(super) fn view(
    state: &StudioState,
    p: LuminousPalette,
    dialog: Signal<bool>,
) -> Result<View, UiError> {
    let density = signal(false).map_err(to_ui_err)?;
    let header = row(8.)
        .child(
            column(5.)
                .child(mono("LUMINOUS PRECISION  ·  NATIVE VISUAL PACK", p.iris))
                .child(label(
                    "Tactile Component Control Matrix",
                    24.,
                    600,
                    p.text_primary,
                )),
        )
        .child(spacer())
        .child(pill(p).child(mono("", p.text_secondary).bind_text(move || {
            Ok(if density.get()? {
                "Density  ·  Airy"
            } else {
                "Density  ·  Precision"
            }
            .into())
        })))
        .child(pill(p).child(mono("Focus  ·  Dual halo", p.text_secondary)));
    let strips = node()
        .style(Style {
            layout: LayoutStyle {
                flex_wrap: FlexWrap::Wrap,
                column_gap: Length::Points(20.),
                row_gap: Length::Points(20.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(entrance(buttons(state, p), state, 45))
        .child(entrance(fields(p)?, state, 90));
    let content = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.),
                row_gap: Length::Points(20.),
                padding: Edges::all(Length::Points(28.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(header)
        .child(strips)
        .child(entrance(table(state, p, density)?, state, 135));
    let studio = state.clone();
    Ok(node()
        .style(Style {
            overflow: Overflow::Clip,
            background: p.base,
            layout: LayoutStyle {
                position: Position::Relative,
                flex_grow: 1.,
                min_height: Length::Points(0.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(LuminousScrollArea::new(p).vertical("Control matrix", content))
        .child(
            show(dialog, move || search::sheet(&studio, p, dialog, density)).style(Style {
                hit_test: false,
                layout: LayoutStyle {
                    position: Position::Absolute,
                    inset: Edges::all(Length::Points(0.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ))
}

fn buttons(state: &StudioState, p: LuminousPalette) -> View {
    let commit = state.clone();
    let screen = state.gallery_screen;
    let matrix = node()
        .style(Style {
            background: p.well,
            border_radii: CornerRadii::uniform(9.),
            layout: LayoutStyle {
                padding: Edges::all(Length::Points(14.)),
                column_gap: Length::Points(12.),
                row_gap: Length::Points(8.),
                flex_wrap: FlexWrap::Wrap,
                align_items: Alignment::Center,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            LuminousButton::reactive(p, state.commit_label)
                .on_click(move || commit.trigger_commit())
                .view(),
        )
        .child(
            LuminousButton::new(p, "Inspect Shader")
                .variant(ButtonVariant::Secondary)
                .on_click(move || {
                    let _ = screen.set(1);
                })
                .view(),
        )
        .child(pill(p).child(icon(IconName::Sparkles, p.cyan)).child(label(
            "Compiling",
            12.,
            500,
            p.text_secondary,
        )))
        .child(
            pill(p)
                .child(icon(IconName::Check, p.iris))
                .child(label("Copied", 12., 500, p.iris)),
        );
    plate(p, 7., 20., 10.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(Length::Points(450.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            row(5.)
                .child(label("Buttons & Morphing States", 14., 600, p.text_primary))
                .child(spacer())
                .child(mono("32 px  ·  8 px radius", p.text_secondary)),
        )
        .child(label(
            "Monochrome porcelain, specular glass and a morphing commit action.",
            12.,
            400,
            p.text_secondary,
        ))
        .child(spacer())
        .child(matrix)
}

fn fields(p: LuminousPalette) -> Result<View, UiError> {
    let style = luminous_text_style(LuminousTypeRole::Body, p.text_primary);
    let query =
        TextField::new("wgpu::RenderPass").with_leading(move || icon(IconName::Search, p.iris));
    let address = TextField::new("0xFF_D3A1_21_FF9_72");
    let error = signal(Some(
        "Memory address exceeds 48-bit virtual descriptor range.".to_owned(),
    ))
    .map_err(to_ui_err)?;
    let invalid = address.bind_error(
        address.view_with_validation("Virtual address", style.clone()),
        error,
    );
    let validator = address.on_change(invalid, move |source, _, _| {
        let digits = source.trim().trim_start_matches("0x").replace('_', "");
        let valid = u64::from_str_radix(&digits, 16).is_ok_and(|n| n < 1 << 48);
        let _ = error
            .set_if_changed((!valid).then(|| "Enter a hexadecimal address within 48 bits.".into()));
    });
    let fixed = |height| StylePatch {
        layout: LayoutPatch {
            flex_grow: Some(0.),
            flex_basis: Some(Length::Auto),
            height: Some(Length::Points(height)),
            ..Default::default()
        },
        ..Default::default()
    };
    Ok(plate(p, 5., 20., 10.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(Length::Points(362.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            row(6.)
                .child(label("Inputs & Dual-Halo Focus", 14., 600, p.text_primary))
                .child(spacer())
                .child(mono("2 px Halo", p.iris)),
        )
        .child(label(
            "Soft dual-ring focus halo and inline validation.",
            12.,
            400,
            p.text_secondary,
        ))
        .child(query.view("Pass filter", style).style_patch(fixed(36.)))
        .child(validator.style_patch(fixed(36.)))
        .child(spacer()))
}

fn table(state: &StudioState, p: LuminousPalette, density: Signal<bool>) -> Result<View, UiError> {
    let selected = signal(1usize).map_err(to_ui_err)?;
    let hdr = signal(false).map_err(to_ui_err)?;
    let title = table_title(state, p, hdr);
    let mut rows = node()
        .style(Style {
            background: p.well,
            border_radii: CornerRadii::uniform(9.),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(cells(p, ["PASS_ID", "PIPELINE STAGE", "STATE", "GPU TIME"]));
    for (index, (id, pass, ms)) in [
        ("0x01A4", "ShadowMap_Cascade_0", "0.42 ms"),
        ("0x01A5", "OpticalGlass_Blur_Composite", "0.84 ms"),
        ("0x01A6", "ToneMap_ACES_Filmic", "0.19 ms"),
        ("0x01A7", "Present_Swapchain_120Hz", "0.08 ms"),
    ]
    .into_iter()
    .enumerate()
    {
        let item = cells(p, [id, pass, "", ms]).bind_style(move || {
            let active = selected.get()? == index;
            Ok(Style {
                background: if active {
                    with_alpha(p.iris, 0.11)
                } else {
                    p.well
                },
                border_color: if active { p.iris } else { p.well },
                cursor: Some(oxiview::PointerCursor::Hand),
                layout: LayoutStyle {
                    position: Position::Relative,
                    height: Length::Points(if density.get()? { 46. } else { 34. }),
                    align_items: Alignment::Center,
                    border_width: Edges {
                        left: 2.,
                        ..Edges::all(0.)
                    },
                    padding: Edges::symmetric(Length::Points(14.), Length::Points(0.)),
                    ..Default::default()
                },
                ..Default::default()
            })
        });
        let item = item.child(
            mono("", p.cyan)
                .bind_text(move || {
                    Ok(if selected.get()? == index {
                        "Selected"
                    } else {
                        "Ready"
                    }
                    .into())
                })
                .style(Style {
                    layout: LayoutStyle {
                        position: Position::Absolute,
                        inset: Edges {
                            left: Length::Percent(0.67),
                            top: Length::Points(9.),
                            right: Length::Auto,
                            bottom: Length::Auto,
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
        rows = rows.child(action(item, pass, move || {
            let _ = selected.set_if_changed(index);
        }));
    }
    Ok(plate(p, 0., 20., 14.).child(title).child(rows))
}

fn cells(p: LuminousPalette, labels: [&str; 4]) -> View {
    let mut line = node().style(Style {
        layout: LayoutStyle {
            position: Position::Relative,
            height: Length::Points(34.),
            align_items: Alignment::Center,
            padding: Edges::symmetric(Length::Points(16.), Length::Points(0.)),
            ..Default::default()
        },
        ..Default::default()
    });
    for (idx, (label, width)) in labels.into_iter().zip([0.16, 0.51, 0.20, 0.13]).enumerate() {
        line = line.child(
            mono(
                label,
                if idx == 1 {
                    p.text_primary
                } else {
                    p.text_secondary
                },
            )
            .style(Style {
                layout: LayoutStyle {
                    width: Length::Percent(width),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }
    line
}

fn table_title(state: &StudioState, p: LuminousPalette, hdr: Signal<bool>) -> View {
    row(12.)
        .child(
            column(4.)
                .child(label(
                    "Tactile Switches, Arc Gauges & Virtual Data Table",
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(label(
                    "Select a pass or use Tab to focus it independently.",
                    12.,
                    400,
                    p.text_secondary,
                )),
        )
        .child(spacer())
        .child(label("VSync", 12., 500, p.text_secondary))
        .child(SquishSwitch::new(p, "Playback", state.live_stream).view())
        .child(label("HDR10", 12., 500, p.text_secondary))
        .child(SquishSwitch::new(p, "HDR10", hdr).view())
        .child(
            mono("", p.cyan)
                .bind_text(move || Ok(if hdr.get()? { "100%" } else { "75%" }.to_owned())),
        )
}
