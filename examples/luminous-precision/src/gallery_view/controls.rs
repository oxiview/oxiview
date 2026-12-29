//! Component matrix and workbench-local command search. The gallery controls remain accessible
//! while the local glass sheet is open.

mod search;
use super::overview::entrance;
use super::{
    LuminousLanguage, LuminousPalette, StudioState, action, column, icon, label, mono, pill, plate,
    row, spacer, to_ui_err,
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
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let density = state.gallery.density;
    let header = row(8.)
        .child(
            column(5.)
                .child(mono(
                    lang.text(
                        "LUMINOUS PRECISION  ·  NATIVE VISUAL PACK",
                        "LUMINOUS PRECISION  ·  原生视觉组件包",
                    ),
                    p.iris,
                ))
                .child(label(
                    lang.text("Tactile Component Control Matrix", "触感交互控件矩阵"),
                    24.,
                    600,
                    p.text_primary,
                )),
        )
        .child(spacer())
        .child(pill(p).child(mono("", p.text_secondary).bind_text(move || {
            Ok(if density.get()? {
                lang.text("Density  ·  Airy", "密度  ·  宽松")
            } else {
                lang.text("Density  ·  Precision", "密度  ·  紧凑")
            }
            .into())
        })))
        .child(pill(p).child(mono(
            lang.text("Focus  ·  Dual halo", "焦点  ·  双重光环"),
            p.text_secondary,
        )));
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
        .child(entrance(buttons(state, p, lang), state, 45))
        .child(entrance(fields(state.gallery, p, lang)?, state, 90));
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
        .child(entrance(table(state, p, density, lang), state, 135));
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
        .child(
            LuminousScrollArea::new(p).vertical(lang.text("Control matrix", "控件矩阵"), content),
        )
        .child(
            show(dialog, move || {
                search::sheet(&studio, p, dialog, density, lang)
            })
            .style(Style {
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

fn buttons(state: &StudioState, p: LuminousPalette, lang: LuminousLanguage) -> View {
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
            LuminousButton::new(p, lang.text("Inspect Shader", "查看着色器"))
                .variant(ButtonVariant::Secondary)
                .on_click(move || {
                    let _ = screen.set(1);
                })
                .view(),
        )
        .child(pill(p).child(icon(IconName::Sparkles, p.cyan)).child(label(
            lang.text("Compiling", "编译中"),
            12.,
            500,
            p.text_secondary,
        )))
        .child(pill(p).child(icon(IconName::Check, p.iris)).child(label(
            lang.text("Copied", "已复制"),
            12.,
            500,
            p.iris,
        )));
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
                .child(label(
                    lang.text("Buttons & Morphing States", "按钮与状态变化"),
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(mono(
                    lang.text("32 px  ·  8 px radius", "32 px  ·  圆角 8 px"),
                    p.text_secondary,
                )),
        )
        .child(label(
            lang.text(
                "Monochrome porcelain, specular glass and a morphing commit action.",
                "瓷白与镜面玻璃按钮，提交时平滑切换状态。",
            ),
            12.,
            400,
            p.text_secondary,
        ))
        .child(spacer())
        .child(matrix)
}

fn address_error(source: &str, lang: LuminousLanguage) -> Option<String> {
    let digits = source.trim().trim_start_matches("0x").replace('_', "");
    let message = match u64::from_str_radix(&digits, 16) {
        Ok(n) if n < 1 << 48 => return None,
        Ok(_) => lang.text(
            "Memory address exceeds 48-bit virtual descriptor range.",
            "内存地址超出 48 位虚拟地址范围。",
        ),
        Err(_) => lang.text(
            "Enter a hexadecimal address within 48 bits.",
            "请输入不超过 48 位的十六进制地址。",
        ),
    };
    Some(message.to_owned())
}

fn fields(
    gallery: super::GalleryState,
    p: LuminousPalette,
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let style = luminous_text_style(LuminousTypeRole::Body, p.text_primary);
    let query = TextField::default().with_leading(move || icon(IconName::Search, p.iris));
    let initial = gallery.address.get().map_err(to_ui_err)?;
    let error = signal(address_error(&initial, lang)).map_err(to_ui_err)?;
    let address = TextField::new(initial);
    let invalid = address.bind_error(
        address.view_with_validation(lang.text("Virtual address", "虚拟地址"), style.clone()),
        error,
    );
    let validator = address.on_change(invalid, move |source, _, _| {
        let _ = gallery.address.set_if_changed(source.to_owned());
        let _ = error.set_if_changed(address_error(source, lang));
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
                .child(label(
                    lang.text("Inputs & Dual-Halo Focus", "输入框与双重焦点光环"),
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(mono(lang.text("2 px Halo", "2 px 光环"), p.iris)),
        )
        .child(label(
            lang.text(
                "Soft dual-ring focus halo and inline validation.",
                "聚焦时显示柔和的双环，输入时即时校验。",
            ),
            12.,
            400,
            p.text_secondary,
        ))
        .child(
            query
                .bound_view(
                    lang.text("Pass filter", "筛选渲染通道"),
                    style,
                    gallery.pass_filter,
                )
                .style_patch(fixed(36.)),
        )
        .child(validator.style_patch(fixed(36.)))
        .child(spacer()))
}

fn table(
    state: &StudioState,
    p: LuminousPalette,
    density: Signal<bool>,
    lang: LuminousLanguage,
) -> View {
    let selected = state.gallery.selected_pass;
    let hdr = state.gallery.hdr;
    let title = table_title(state, p, hdr, lang);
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
        .child(cells(
            p,
            [
                lang.text("PASS_ID", "通道编号"),
                lang.text("PIPELINE STAGE", "管线阶段"),
                lang.text("STATE", "状态"),
                lang.text("GPU TIME", "GPU 耗时"),
            ],
        ));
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
                        lang.text("Selected", "已选择")
                    } else {
                        lang.text("Ready", "就绪")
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
    plate(p, 0., 20., 14.).child(title).child(rows)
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

fn table_title(
    state: &StudioState,
    p: LuminousPalette,
    hdr: Signal<bool>,
    lang: LuminousLanguage,
) -> View {
    row(12.)
        .child(
            column(4.)
                .child(label(
                    lang.text(
                        "Tactile Switches, Arc Gauges & Virtual Data Table",
                        "触感开关、弧形仪表和虚拟数据表",
                    ),
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(label(
                    lang.text(
                        "Select a pass or use Tab to focus it independently.",
                        "点击选择渲染通道，或按 Tab 键只移动焦点。",
                    ),
                    12.,
                    400,
                    p.text_secondary,
                )),
        )
        .child(spacer())
        .child(label(
            lang.text("VSync", "垂直同步"),
            12.,
            500,
            p.text_secondary,
        ))
        .child(SquishSwitch::new(p, lang.text("Playback", "播放"), state.live_stream).view())
        .child(label("HDR10", 12., 500, p.text_secondary))
        .child(SquishSwitch::new(p, "HDR10", hdr).view())
        .child(
            mono("", p.cyan)
                .bind_text(move || Ok(if hdr.get()? { "100%" } else { "75%" }.to_owned())),
        )
}
