//! Focused live sandboxes mounted inside each component detail page.
use super::collections;
use crate::{app::Studio, catalog::Kind, design, i18n::Locale, patterns, ui::*};
use oxiview::style::{Display, LayoutPatch, TrackSize};
use oxiview::{
    Button, FilterChip, Icon, IconName, IconTone, ImageFit, PixelSize, Progress, RgbaImage,
    ScrollArea, Segmented, Slider, SplitPane, TabItem, Tabs, TextField, Toggle, ToggleKind,
    Tooltip, View, image, image_mask, keycap,
};

pub(super) fn demo(s: &Studio, k: Kind, l: Locale) -> Ui {
    match k {
        Kind::Button => buttons(s, l),
        Kind::Icon => icon(l),
        Kind::Typography => type_demo(l),
        Kind::Flex => flex(l),
        Kind::Split => split(l),
        Kind::Scroll => scroll(l),
        Kind::Segments | Kind::Tabs => choices(k, l),
        Kind::Palette => {
            let open = s.palette;
            Ok(col(10.)
                .child(row(10.).child(primary(
                    l.tr("Open CommandPalette", "唤起命令面板"),
                    move || {
                        let _ = open.set(true);
                    },
                )))
                .child(note(l.tr(
                    "Or press Command+K / Ctrl+K from any page.",
                    "也可在任意页面按下 ⌘K 或 Ctrl+K 快捷键唤起。",
                ))))
        }
        Kind::Radio => super::standard::radio(l),
        Kind::TextArea => super::standard::notes(l),
        Kind::NumberInput => super::standard::dimensions(l),
        Kind::Tree => super::standard::tree(s, l),
        Kind::Field => field(l),
        Kind::Toggle => toggles(l),
        Kind::Select => region(l),
        Kind::Slider => slider(l),
        Kind::Chip => chip(s, l),
        Kind::Image => images(s, l),
        Kind::Virtual => collections::demo(l),
        Kind::Menu => patterns::menus(s, false, l),
        Kind::Tooltip => tooltip(l),
        Kind::Dialog => patterns::confirm_demo(s, l),
        Kind::Progress => progress(s, l),
    }
}

fn buttons(s: &Studio, l: Locale) -> Ui {
    let count = state(0u32)?;
    let loading = state(false)?;
    let disabled = state(false)?;
    let model = s.clone();
    let b = Button::default();
    let face = b.primary_view(
        l.tr("Publish revision", "发布修订版本"),
        font(TypeRole::LabelLg),
        move || {
            let _ = count.update(|n| *n += 1);
            model.notify(l.tr("Revision published", "已发布新修订版本"));
        },
    );
    let enabled = state(true)?;
    oxiview::effect(move || {
        enabled.set_if_changed(!disabled.get()?)?;
        Ok(())
    })
    .map_err(err)?;
    let face = b.bind_enabled(b.bind_loading(face, loading), enabled);
    Ok(col(16.)
        .child(
            row(16.)
                .child(face)
                .child(toggle(l.tr("Loading", "加载中"), loading))
                .child(toggle(l.tr("Disabled", "禁用"), disabled)),
        )
        .child(live(move || {
            let n = count.get()?;
            let status = if disabled.get()? {
                l.tr("Disabled", "已禁用")
            } else if loading.get()? {
                l.tr("Loading (spinning)", "加载旋转中")
            } else {
                l.tr("Ready", "就绪")
            };
            Ok(match l {
                Locale::En => format!("Published {n} revisions   /   {status}"),
                Locale::Zh => format!("累计已发布 {n} 次   /   当前状态：{status}"),
            })
        })))
}

pub(crate) fn toggle(name: &str, value: oxiview::Signal<bool>) -> View {
    Toggle::default().bound_view(name, font(TypeRole::LabelLg), ToggleKind::Switch, value)
}

fn icon(l: Locale) -> Ui {
    let mode = state(false)?;
    Ok(col(12.)
        .child(
            row(16.)
                .child(changing(
                    move || mode.get(),
                    |active| {
                        Ok(Icon::new(IconName::Sparkles)
                            .size(24.)
                            .tone(if active {
                                IconTone::Accent
                            } else {
                                IconTone::Secondary
                            })
                            .view())
                    },
                ))
                .child(toggle(l.tr("Accent ink", "强调色笔墨"), mode)),
        )
        .child(live(move || {
            let tone = if mode.get()? {
                l.tr("Accent", "强调色 (Accent)")
            } else {
                l.tr("Secondary", "次级色 (Secondary)")
            };
            Ok(format!("{}: {tone}", l.tr("Tone", "当前着色")))
        })))
}

fn type_demo(l: Locale) -> Ui {
    let initial = l.tr("Precision in motion", "原生渲染，精准灵动");
    let value = state(initial.to_string())?;
    Ok(col(12.)
        .child(TextField::new(initial).bound_view("Specimen text", font(TypeRole::BodyMd), value))
        .child(
            label("", TypeRole::HeadlineLg)
                .bind_text(move || value.get())
                .selectable(true),
        )
        .child(design::inline_sample(l))
        .child(live(move || {
            let chars = value.get()?.chars().count();
            Ok(match l {
                Locale::En => format!("{chars} characters"),
                Locale::Zh => format!("共 {chars} 个字符"),
            })
        })))
}

fn flex(l: Locale) -> Ui {
    let grid = state(false)?;
    let cells = [
        l.tr("Navigator", "导航栏"),
        l.tr("Canvas", "主画布"),
        l.tr("Inspector", "属性检查器"),
    ];
    Ok(col(12.)
        .child(row(0.).child(toggle(
            l.tr("Use grid tracks", "切换为 Grid 网格轨道"),
            grid,
        )))
        .child(changing(
            move || grid.get(),
            move |grid| {
                let container = if grid {
                    row(6.).style_patch(patch(LayoutPatch {
                        display: Some(Display::Grid),
                        grid_template_columns: Some(vec![
                            TrackSize::Fr(1.),
                            TrackSize::Fr(2.),
                            TrackSize::Fr(1.),
                        ]),
                        ..Default::default()
                    }))
                } else {
                    row(6.)
                };
                Ok(container.children(cells.map(|s| {
                    centered_label(s, TypeRole::LabelLg)
                        .pad(10., 16.)
                        .theme_type("code")
                })))
            },
        ))
        .child(live(move || {
            Ok(if grid.get()? {
                l.tr("Grid: 1fr / 2fr / 1fr", "网格轨道：1fr / 2fr / 1fr")
            } else {
                l.tr("Flex: intrinsic widths", "弹性行：按内容自适应宽度")
            }
            .into())
        })))
}

fn split(l: Locale) -> Ui {
    let ratio = state(0.4)?;
    let vertical = state(false)?;
    Ok(col(12.)
        .child(row(0.).child(toggle(l.tr("Vertical split", "垂直上下分割"), vertical)))
        .child(changing(
            move || vertical.get(),
            move |vertical| {
                let a = label(l.tr("Navigator", "左侧导航"), TypeRole::LabelLg)
                    .pad(12., 14.)
                    .theme_type("code");
                let b = note(l.tr("Inspector", "右侧检查面板")).pad(12., 14.);
                let split = if vertical {
                    SplitPane::vertical(ratio, a, b)
                } else {
                    SplitPane::horizontal(ratio, a, b)
                };
                Ok(split
                    .default_ratio(0.4)
                    .min_first(28.)
                    .min_second(28.)
                    .view()
                    .h(118.))
            },
        ))
        .child(live(move || {
            Ok(match l {
                Locale::En => format!("First pane: {:.0}%", ratio.get()? * 100.),
                Locale::Zh => format!("首面板占比：{:.0}%", ratio.get()? * 100.),
            })
        })))
}

fn scroll(l: Locale) -> Ui {
    let offset = state(0usize)?;
    let area = ScrollArea::default();
    let content = col(2.).children((1..=40).map(|i| {
        let line = match l {
            Locale::En => format!("Review note {i:02}"),
            Locale::Zh => format!("评审记录第 {i:02} 条"),
        };
        note(&line).pad(4., 12.)
    }));
    let view = area
        .vertical("Review notes", content)?
        .h(125.)
        .on_setup(move |tree, _| {
            let id = area.viewport_node().ok_or(oxiview::UiError::StaleNode)?;
            tree.add_scroll_listener(id, move |state, _| {
                offset
                    .set_if_changed(state.offset.y() as usize)
                    .map_err(err)?;
                Ok(())
            })
        });
    Ok(col(10.).child(view).child(live(move || {
        Ok(match l {
            Locale::En => format!("Scroll offset: {} pt", offset.get()?),
            Locale::Zh => format!("当前滚动偏移：{} pt", offset.get()?),
        })
    })))
}

fn choices(k: Kind, l: Locale) -> Ui {
    let choice = state(0usize)?;
    let names = [l.tr("Preview", "实时预览"), l.tr("Inspect", "节点检视")];
    let v = if k == Kind::Tabs {
        Tabs::new(
            choice,
            vec![TabItem::new(0, names[0]), TabItem::new(1, names[1])],
        )
        .view("Workspace", font(TypeRole::LabelLg))?
    } else {
        Segmented::new(choice, 0, names[0], 1, names[1])
            .selection_view("Mode", font(TypeRole::LabelLg))?
    };
    Ok(col(12.).child(v.w(240.)).child(live(move || {
        Ok(format!(
            "{}: {}",
            l.tr("Active view", "当前激活"),
            names[choice.get()?]
        ))
    })))
}

fn field(l: Locale) -> Ui {
    let value = state(String::new())?;
    Ok(col(12.)
        .child(
            TextField::default()
                .with_placeholder(l.tr("Name this workspace", "输入工作区名称..."))
                .bound_view("Workspace name", font(TypeRole::BodyMd), value),
        )
        .child(live(move || {
            Ok(format!(
                "{}: {}",
                l.tr("Committed text", "已提交文本"),
                value.get()?
            ))
        })))
}

fn toggles(l: Locale) -> Ui {
    let a = state(true)?;
    let b = state(false)?;
    Ok(col(12.)
        .child(
            row(16.)
                .child(toggle(l.tr("Notifications", "启用通知"), a))
                .child(Toggle::default().bound_view(
                    l.tr("Include archived", "包含已归档项"),
                    font(TypeRole::LabelLg),
                    ToggleKind::Checkbox,
                    b,
                )),
        )
        .child(live(move || {
            Ok(match l {
                Locale::En => format!("Notifications: {}    Archived: {}", a.get()?, b.get()?),
                Locale::Zh => format!("通知开关：{}    包含归档：{}", a.get()?, b.get()?),
            })
        })))
}

fn region(l: Locale) -> Ui {
    let region = state(0usize)?;
    let names = patterns::region_names(l);
    Ok(col(12.)
        .child(patterns::region(region, l))
        .child(live(move || {
            Ok(format!(
                "{}: {}",
                l.tr("Selected region", "所选区域"),
                names[region.get()?]
            ))
        })))
}

fn slider(l: Locale) -> Ui {
    let v = state(42.)?;
    Ok(col(16.)
        .child(Slider::new(v, 0.0..=100.).step(1.).label("Quota").view())
        .child(live(move || {
            Ok(format!("{}: {:.0}%", l.tr("Quota", "存储配额"), v.get()?))
        })))
}

fn chip(s: &Studio, l: Locale) -> Ui {
    let checked = state(true)?;
    let mode = s.appearance;
    let chip_label = l.tr("Errors", "错误筛选");
    let face = changing(
        move || mode.get(),
        move |dark| {
            let p = LinearPalette::for_dark(dark == 1);
            Ok(FilterChip::default().bound_view(
                chip_label,
                Default::default(),
                Some(p.error),
                checked,
            ))
        },
    );
    Ok(col(12.)
        .child(row(10.).child(face).child(keycap("Space")))
        .child(live(move || {
            Ok(format!(
                "{}: {}",
                l.tr("Error filter", "错误筛选已启用"),
                checked.get()?
            ))
        })))
}

fn tooltip(l: Locale) -> Ui {
    let clicks = state(0usize)?;
    Ok(col(12.)
        .child(
            row(0.).child(
                Tooltip::new(
                    button(l.tr("Inspect layer", "检查图层"), move || {
                        let _ = clicks.update(|n| *n += 1);
                    }),
                    l.tr("Inspect the selected layer", "检查当前选中图层的边界盒"),
                )
                .shortcut("Enter")
                .view(),
            ),
        )
        .child(live(move || {
            Ok(format!(
                "{}: {}",
                l.tr("Inspections", "触发次数"),
                clicks.get()?
            ))
        })))
}

fn progress(s: &Studio, l: Locale) -> Ui {
    let v = state(0.25f64)?;
    let model = s.clone();
    Ok(col(14.)
        .child(Progress::determinate(v).view())
        .child(
            row(10.)
                .child(button(l.tr("Advance", "推进 +25%"), move || {
                    let _ = v.update(|x| *x = (*x + 0.25).min(1.));
                    model.notify(l.tr("Progress updated", "任务进度已更新"));
                }))
                .child(button(l.tr("Reset", "重置"), move || {
                    let _ = v.set(0.);
                })),
        )
        .child(live(move || {
            Ok(match l {
                Locale::En => format!("{:.0}% complete", v.get()? * 100.),
                Locale::Zh => format!("已完成 {:.0}%", v.get()? * 100.),
            })
        })))
}

fn images(s: &Studio, l: Locale) -> Ui {
    let cover = state(false)?;
    let mask = state(false)?;
    let mode = s.appearance;
    let view = changing(
        move || Ok((cover.get()?, mask.get()?, mode.get()?)),
        |(cover, mask, dark)| {
            let p = LinearPalette::for_dark(dark == 1);
            let source = crisp_landscape(p, mask)?;
            let img = if mask {
                image_mask(source, p.accent)
            } else {
                image(source)
            };
            Ok(img
                .fit(if cover {
                    ImageFit::Cover
                } else {
                    ImageFit::Contain
                })
                .build()
                .w(168.)
                .h(100.)
                .theme_type("sample"))
        },
    );
    Ok(col(12.)
        .child(
            row(18.)
                .child(view)
                .child(toggle(l.tr("Cover", "裁切铺满 (Cover)"), cover))
                .child(toggle(l.tr("Alpha mask", "Alpha 着色遮罩"), mask)),
        )
        .child(live(move || {
            let fit = if cover.get()? { "Cover" } else { "Contain" };
            Ok(match l {
                Locale::En => format!("Fit: {fit}    Mask: {}", mask.get()?),
                Locale::Zh => format!("适配模式：{fit}    遮罩开启：{}", mask.get()?),
            })
        })))
}

/// Generates a 504×270 (3× Retina supersampled, 16.8:9 aspect) anti-aliased landscape bitmap
/// so Contain vs Cover and Alpha mask modes remain razor-sharp on HiDPI displays.
fn crisp_landscape(p: LinearPalette, mask_mode: bool) -> Result<RgbaImage, oxiview::UiError> {
    const W: u32 = 504;
    const H: u32 = 270;
    let sky_top = p.accent_container.to_srgb();
    let sky_bot = p.elevated.to_srgb();
    let sun_col = p.on_accent.to_srgb();
    let ridge_back = p.accent_hover.to_srgb();
    let ridge_front = p.accent.to_srgb();
    let smooth = |edge0: f32, edge1: f32, x: f32| {
        let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mix = |a: [f32; 4], b: [f32; 4], t: f32| {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            1.0,
        ]
    };
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    for py in 0..H {
        let y = py as f32;
        let v = y / H as f32;
        let base_sky = mix(sky_top, sky_bot, v * 0.65);
        for px_i in 0..W {
            let x = px_i as f32;
            let sun_dist = (x - 366.0).hypot(y - 82.0);
            let sun_cov = 1.0 - smooth(35.0, 37.2, sun_dist);
            let halo = (1.0 - smooth(36.0, 96.0, sun_dist)) * 0.32;

            let back_y =
                148.0 - 44.0 * ((x - 310.0) / 115.0).cos().max(-0.4) + 14.0 * (x / 58.0).sin();
            let back_cov = smooth(back_y - 1.2, back_y + 1.2, y);

            let front_y = 176.0 - 72.0 * (1.0 - ((x - 168.0).abs() / 195.0)).max(0.0).powf(1.25);
            let front_cov = smooth(front_y - 1.2, front_y + 1.2, y);

            if mask_mode {
                let alpha = sun_cov.max(back_cov * 0.55).max(front_cov);
                pixels.extend([255, 255, 255, (alpha * 255.0).round() as u8]);
            } else {
                let mut col = mix(base_sky, sun_col, halo);
                col = mix(col, sun_col, sun_cov);
                col = mix(col, ridge_back, back_cov * 0.68);
                col = mix(col, ridge_front, front_cov);
                pixels.extend([
                    (col[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (col[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                    (col[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                    255,
                ]);
            }
        }
    }
    RgbaImage::new(
        PixelSize {
            width: W,
            height: H,
        },
        pixels,
    )
    .map_err(err)
}
