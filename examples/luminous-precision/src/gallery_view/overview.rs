//! Centered dotted hero and alternating seven/five-column instrument panels.

use super::{
    LuminousLanguage, LuminousPalette, StudioState, chart, column, dot, label, mono, pill, plate,
    row, segments, spacer, to_ui_err,
};
use oxiview::luminous::{
    ButtonVariant, LuminousButton, LuminousScrollArea, LuminousTypeRole, SignalPulseDag,
    luminous_text_style, with_alpha,
};
use oxiview::style::{
    Alignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position, Style,
};
use oxiview::text::TextAlign;
use oxiview::window::PathCommand;
use oxiview::{CornerRadii, Point, Signal, UiError, View, node, signal, text};

pub(super) fn view(
    state: &StudioState,
    p: LuminousPalette,
    lang: LuminousLanguage,
) -> Result<View, UiError> {
    let telemetry = plate(p, 7., 20., 12.)
        .child(
            row(6.)
                .child(dot(p.iris))
                .child(label(
                    lang.text("Luminous Telemetry Preview", "Luminous 遥测预览"),
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(mono(lang.text("SIM · 120 Hz", "模拟 · 120 Hz"), p.cyan)),
        )
        .child(label(
            lang.text(
                "Frame latency with three-ring active lock-on.",
                "三重圆环跟随光标，显示对应帧的延迟。",
            ),
            12.,
            400,
            p.text_secondary,
        ))
        .child(chart::plot(state, p, None, lang)?);
    let spring = spring_preview(p, lang)?;
    let details = details(state, p, lang);
    let stack = node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                width: Length::Percent(1.),
                padding: Edges::symmetric(Length::Points(24.), Length::Points(0.)),
                row_gap: Length::Points(20.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(hero(state, p, lang))
        .child(duo(
            entrance(telemetry, state, 180),
            entrance(spring, state, 225),
        ))
        .child(details);
    Ok(LuminousScrollArea::new(p).vertical(lang.text("Showcase stage", "演示舞台"), stack))
}

fn spring_preview(p: LuminousPalette, lang: LuminousLanguage) -> Result<View, UiError> {
    let mode = signal(0usize).map_err(to_ui_err)?;
    Ok(plate(p, 5., 20., 12.)
        .child(label(
            lang.text("Interruptible Spring & Dual-Speed", "可中断弹簧与双速切换"),
            14.,
            600,
            p.text_primary,
        ))
        .child(label(
            lang.text(
                "Pointer spring glide (180 ms) vs. zero-latency keyboard arrow lock.",
                "鼠标点击时弹簧滑动 180 ms，方向键切换时立即定位。",
            ),
            12.,
            400,
            p.text_secondary,
        ))
        .child(segments(
            p,
            lang.text("Spring preview", "弹簧效果预览"),
            mode,
            &[
                lang.text("Pointer Glide · 180 ms", "鼠标滑动 · 180 ms"),
                lang.text("Arrow Lock · 0 ms", "方向键定位 · 0 ms"),
            ],
        )?)
        .child(
            node()
                .style(Style {
                    background: p.well,
                    border_radii: CornerRadii::uniform(8.),
                    layout: LayoutStyle {
                        flex_direction: FlexDirection::Column,
                        padding: Edges::all(Length::Points(12.)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(
                    row(6.)
                        .child(mono(
                            lang.text("Response Curve", "响应曲线"),
                            p.text_secondary,
                        ))
                        .child(spacer())
                        .child(mono("", p.iris).bind_text(move || {
                            Ok(if mode.get()? == 0 {
                                "ζ = 0.82 · ω = 24 rad/s"
                            } else {
                                lang.text("0 ms · Instant Snap", "0 ms · 即时吸附")
                            }
                            .to_owned())
                        })),
                )
                .child(response(p, 104., Some(mode))),
        ))
}

fn details(state: &StudioState, p: LuminousPalette, lang: LuminousLanguage) -> View {
    let mut capsules = row(10.).style_patch(oxiview::style::StylePatch {
        layout: oxiview::style::LayoutPatch {
            flex_wrap: Some(oxiview::style::FlexWrap::Wrap),
            row_gap: Some(Length::Points(8.)),
            ..Default::default()
        },
        ..Default::default()
    });
    for (caption, color) in [
        (lang.text("VRAM 142 MB", "显存 142 MB"), p.cyan),
        (lang.text("SYNC 120 Hz", "同步 120 Hz"), p.iris),
        (lang.text("00,482 OPS", "482 次操作"), p.cyan),
        (lang.text("0.4W IDLE", "空闲 0.4 W"), p.emerald),
    ] {
        capsules = capsules.child(
            pill(p)
                .child(dot(color))
                .child(mono(caption, p.text_primary)),
        );
    }
    let status = plate(p, 5., 20., 12.)
        .child(label(
            lang.text("Micro-Craft Status Capsules", "微型状态胶囊"),
            14.,
            600,
            p.text_primary,
        ))
        .child(label(
            lang.text(
                "Compact signal gauges and tabular performance readouts.",
                "用紧凑的信号指示器和等宽数字显示性能指标。",
            ),
            12.,
            400,
            p.text_secondary,
        ))
        .child(spacer())
        .child(capsules)
        .child(spacer())
        .child(
            row(8.)
                .child(mono(
                    lang.text("Subpixel Aligned", "亚像素对齐"),
                    p.text_secondary,
                ))
                .child(spacer())
                .child(mono("1.0x / 2.0x Retina", p.text_primary)),
        );
    let dag = SignalPulseDag::new(p, state.dag_query).language(lang);
    let handle = dag.handle();
    *state.handles.dag.borrow_mut() = Some(handle.clone());
    let graph = plate(p, 7., 20., 12.)
        .child(
            row(8.)
                .child(label(
                    lang.text(
                        "Reactive Signal Pulse DAG & Optical Loupe",
                        "响应式信号脉冲图与光学放大镜",
                    ),
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(
                    LuminousButton::new(p, lang.text("Emit pulse", "发送脉冲"))
                        .variant(ButtonVariant::Secondary)
                        .on_activate(move |tree, at| handle.fire_pulse(tree, at))
                        .view(),
                ),
        )
        .child(dag.view());
    duo(entrance(status, state, 270), entrance(graph, state, 315))
}
fn duo(first: View, second: View) -> View {
    node()
        .style(Style {
            layout: LayoutStyle {
                column_gap: Length::Points(20.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(first)
        .child(second)
}

fn hero(state: &StudioState, p: LuminousPalette, lang: LuminousLanguage) -> View {
    let mut body = luminous_text_style(LuminousTypeRole::Body, p.text_secondary);
    body.font_size = 16.;
    body.line_height = 1.56;
    body.align = TextAlign::Center;
    let screen = state.gallery_screen;
    let actions = row(12.)
        .child(
            LuminousButton::new(
                p,
                lang.text("Explore Interactive Primitives", "体验交互原语"),
            )
            .on_click(move || {
                let _ = screen.set(2);
            })
            .view(),
        )
        .child(
            LuminousButton::new(p, lang.text("Inspect WGSL Materials", "查看 WGSL 材质"))
                .variant(ButtonVariant::Secondary)
                .on_click(move || {
                    let _ = screen.set(1);
                })
                .view(),
        );
    let tag = lang.text(
        "Optical Pack v0.1 · Zero-Idle-Frame Native GPU",
        "光学组件包 v0.1 · 原生 GPU 空闲零帧",
    );
    let description = lang.text(
        "Custom wgpu shaders draw vector graphics with subpixel precision.\nSpring animations settle smoothly and return to 0.0 FPS at idle.",
        "自定义 wgpu 着色器以亚像素精度绘制矢量图形。\n弹簧动画平稳收尾，空闲帧率降至 0.0 FPS。",
    );
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                align_items: Alignment::Center,
                width: Length::Percent(1.),
                row_gap: Length::Points(24.),
                padding: Edges {
                    top: Length::Points(64.),
                    bottom: Length::Points(36.),
                    ..Edges::all(Length::Points(0.))
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .on_layout_change(move |tree, id, r| {
            let (w, h) = (r.size().width(), r.size().height());
            let mut dots = Vec::new();
            for i in 0..(w / 24.) as usize {
                for j in 0..(h / 24.) as usize {
                    let (x, y) = (12. + 24. * i as f64, 12. + 24. * j as f64);
                    let strength =
                        (1. - ((x / w - 0.5) * 1.55).powi(2) - ((y / h - 0.44) * 1.7).powi(2))
                            .max(0.);
                    dots.push(chart::fill(
                        x,
                        y,
                        1.6,
                        1.6,
                        0.8,
                        with_alpha(p.text_secondary, 0.16 * strength as f32),
                    ));
                }
            }
            tree.set_content(id, dots)
        })
        .child(
            pill(p)
                .child(dot(p.iris))
                .child(mono(tag, p.text_secondary)),
        )
        .child(
            column(14.)
                .child(headline(state, p, lang))
                .child(text(description, body)),
        )
        .child(actions)
        .child(hero_metrics(state, p, lang))
}

fn hero_metrics(state: &StudioState, p: LuminousPalette, lang: LuminousLanguage) -> View {
    let mut metrics = node().style(Style {
        layout: LayoutStyle {
            width: Length::Percent(1.),
            max_width: Length::Points(896.),
            column_gap: Length::Points(12.),
            margin: Edges {
                top: Length::Points(22.),
                ..Edges::all(Length::Points(0.))
            },
            ..Default::default()
        },
        ..Default::default()
    });
    for (idx, (value, caption)) in [
        ("0.0 FPS", lang.text("Idle target", "空闲目标")),
        ("100,000", lang.text("Rows @ 120 Hz", "行数据 · 120 Hz")),
        ("0.42 ms", lang.text("Scene Encode", "场景编码")),
        ("12:1", lang.text("Contrast", "对比度")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut style = luminous_text_style(
            LuminousTypeRole::OdometerDigit,
            if value == "0.42 ms" {
                p.cyan
            } else {
                p.text_primary
            },
        );
        style.font_size = 18.;
        metrics = metrics.child(entrance(
            plate(p, 1., 14., 4.).child(text(value, style)).child(label(
                caption,
                11.,
                400,
                p.text_secondary,
            )),
            state,
            45 * idx as u64,
        ));
    }
    metrics
}

pub(super) fn response(p: LuminousPalette, height: f64, mode: Option<Signal<usize>>) -> View {
    node()
        .style(Style {
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                height: Length::Points(height),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_layout_change(move |tree, id, r| {
            let width = r.size().width();
            tree.set_content(
                id,
                response_path(
                    p,
                    width,
                    height,
                    mode.is_some_and(|s| s.get().ok() == Some(1)),
                ),
            )
        })
        .on_binding(move |id, sender| {
            if let Some(signal) = mode {
                oxiview::effect(move || {
                    let snap = signal.get()? == 1;
                    sender
                        .update(id, move |tree| {
                            tree.set_content(
                                id,
                                response_path(p, tree.bounds(id)?.size().width(), height, snap),
                            )
                        })
                        .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
                })
                .map_err(to_ui_err)?;
            }
            Ok(())
        })
}

fn response_path(
    p: LuminousPalette,
    w: f64,
    h: f64,
    snap: bool,
) -> Vec<oxiview::window::Primitive> {
    let mut out = vec![chart::fill(
        0.,
        h * 0.24,
        w,
        1.,
        0.,
        with_alpha(p.text_secondary, 0.16),
    )];
    let step = vec![
        PathCommand::MoveTo(Point::new(0., h * 0.8)),
        PathCommand::LineTo(Point::new(w * 0.1, h * 0.8)),
        PathCommand::LineTo(Point::new(w * 0.1, h * 0.24)),
        PathCommand::LineTo(Point::new(w, h * 0.24)),
    ];
    chart::stroke(
        &mut out,
        step,
        if snap { p.iris } else { p.cyan },
        if snap { 2.5 } else { 1. },
    );
    if !snap {
        let curve = (0..=100)
            .map(|i| {
                let t = f64::from(i) / 100.;
                let y =
                    0.24 + 0.56 * (-10. * t).exp() * ((14. * t).cos() + 0.715 * (14. * t).sin());
                let at = Point::new(w * t, h * y);
                if i == 0 {
                    PathCommand::MoveTo(at)
                } else {
                    PathCommand::LineTo(at)
                }
            })
            .collect();
        chart::stroke(&mut out, curve, p.iris, 2.);
    }
    out
}

fn headline(state: &StudioState, p: LuminousPalette, lang: LuminousLanguage) -> View {
    let mut title = luminous_text_style(LuminousTypeRole::HeroDisplay, p.text_primary);
    title.font_size = 48.;
    title.weight = 600;
    title.tracking = -1.2;
    let words = lang
        .text(
            "Native Desktop UI with Optical Precision",
            "光学级精度的原生桌面界面",
        )
        .split_whitespace()
        .enumerate()
        .map(|(index, word)| entrance(text(word, title.clone()), state, 38 * index as u64));
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_wrap: oxiview::style::FlexWrap::Wrap,
                justify_content: oxiview::style::ContentAlignment::Center,
                column_gap: Length::Points(11.),
                ..Default::default()
            },
            ..Default::default()
        })
        .children(words)
}

// Composite at the measured node so staggered entrances never disturb the
// surrounding layout. Pausing the demo immediately finishes any active leg.
pub(super) fn entrance(view: View, state: &StudioState, delay: u64) -> View {
    use oxiview::{Affine, AnimationStatus, ReactiveError, effect};
    use std::time::Duration;
    let replay = state.replay_nonce;
    let live = state.live_stream;
    let mut previous = None;
    let mut origin = Duration::ZERO;
    view.on_binding(move |id, sender| {
        effect(move || {
            replay.get()?;
            sender
                .wake_animation_driver(id)
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(to_ui_err)
    })
    .on_animation_frame(move |tree, id, at| {
        let nonce = replay.get().map_err(to_ui_err)?;
        if previous != Some(nonce) {
            origin = at.saturating_add(Duration::from_millis(delay));
            previous = Some(nonce);
        }
        let t = at.saturating_sub(origin).as_secs_f64() / 0.48;
        if t >= 1. || tree.reduced_motion() || !live.get().map_err(to_ui_err)? {
            tree.clear_composite(id)?;
            return Ok(AnimationStatus::Settled);
        }
        let remaining = (1. - t).powi(4);
        tree.set_composite(
            id,
            Affine::new([1., 0., 0., 1., 0., 14. * remaining]),
            1. - remaining,
        )?;
        Ok(AnimationStatus::Active)
    })
}
