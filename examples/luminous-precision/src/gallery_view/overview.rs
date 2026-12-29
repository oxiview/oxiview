//! Centered dotted hero and alternating seven/five-column instrument panels.

use super::{
    LuminousPalette, StudioState, chart, column, dot, label, mono, pill, plate, row, segments,
    spacer, to_ui_err,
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

pub(super) fn view(state: &StudioState, p: LuminousPalette) -> Result<View, UiError> {
    let mode = signal(0usize).map_err(to_ui_err)?;
    let telemetry = plate(p, 7., 20., 12.)
        .child(
            row(6.)
                .child(dot(p.iris))
                .child(label(
                    "Luminous Telemetry Preview",
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(mono("SIM · 120 Hz", p.cyan)),
        )
        .child(label(
            "Frame latency with three-ring active lock-on.",
            12.,
            400,
            p.text_secondary,
        ))
        .child(chart::plot(state, p, None)?);
    let spring = plate(p, 5., 20., 12.)
        .child(label(
            "Interruptible Spring & Dual-Speed",
            14.,
            600,
            p.text_primary,
        ))
        .child(label(
            "Pointer spring glide (180 ms) vs. zero-latency keyboard arrow lock.",
            12.,
            400,
            p.text_secondary,
        ))
        .child(segments(
            p,
            "Spring preview",
            mode,
            &["Pointer Glide · 180 ms", "Arrow Lock · 0 ms"],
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
                        .child(mono("Response Curve", p.text_secondary))
                        .child(spacer())
                        .child(mono("", p.iris).bind_text(move || {
                            Ok(if mode.get()? == 0 {
                                "ζ = 0.82 · ω = 24 rad/s"
                            } else {
                                "0 ms · Instant Snap"
                            }
                            .to_owned())
                        })),
                )
                .child(response(p, 104., Some(mode))),
        );
    let details = details(state, p);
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
        .child(hero(state, p))
        .child(duo(
            entrance(telemetry, state, 180),
            entrance(spring, state, 225),
        ))
        .child(details);
    Ok(LuminousScrollArea::new(p).vertical("Showcase stage", stack))
}

fn details(state: &StudioState, p: LuminousPalette) -> View {
    let mut capsules = row(10.).style_patch(oxiview::style::StylePatch {
        layout: oxiview::style::LayoutPatch {
            flex_wrap: Some(oxiview::style::FlexWrap::Wrap),
            row_gap: Some(Length::Points(8.)),
            ..Default::default()
        },
        ..Default::default()
    });
    for (caption, color) in [
        ("VRAM 142 MB", p.cyan),
        ("SYNC 120 Hz", p.iris),
        ("00,482 OPS", p.cyan),
        ("0.4W IDLE", p.emerald),
    ] {
        capsules = capsules.child(
            pill(p)
                .child(dot(color))
                .child(mono(caption, p.text_primary)),
        );
    }
    let status = plate(p, 5., 20., 12.)
        .child(label(
            "Micro-Craft Status Capsules",
            14.,
            600,
            p.text_primary,
        ))
        .child(label(
            "Compact signal gauges and tabular performance readouts.",
            12.,
            400,
            p.text_secondary,
        ))
        .child(spacer())
        .child(capsules)
        .child(spacer())
        .child(
            row(8.)
                .child(mono("Subpixel Aligned", p.text_secondary))
                .child(spacer())
                .child(mono("1.0x / 2.0x Retina", p.text_primary)),
        );
    let dag = SignalPulseDag::new(p, state.dag_query);
    let handle = dag.handle();
    *state.handles.dag.borrow_mut() = Some(handle.clone());
    let graph = plate(p, 7., 20., 12.)
        .child(
            row(8.)
                .child(label(
                    "Reactive Signal Pulse DAG & Optical Loupe",
                    14.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(
                    LuminousButton::new(p, "Emit pulse")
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

fn hero(state: &StudioState, p: LuminousPalette) -> View {
    let mut body = luminous_text_style(LuminousTypeRole::Body, p.text_secondary);
    body.font_size = 16.;
    body.line_height = 1.56;
    body.align = TextAlign::Center;
    let screen = state.gallery_screen;
    let actions = row(12.)
        .child(
            LuminousButton::new(p, "Explore Interactive Primitives")
                .on_click(move || {
                    let _ = screen.set(2);
                })
                .view(),
        )
        .child(
            LuminousButton::new(p, "Inspect WGSL Materials")
                .variant(ButtonVariant::Secondary)
                .on_click(move || {
                    let _ = screen.set(1);
                })
                .view(),
        );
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
        ("0.0 FPS", "Idle target"),
        ("100,000", "Rows @ 120 Hz"),
        ("0.42 ms", "Scene Encode"),
        ("12:1", "Contrast"),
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
    node().style(Style{layout:LayoutStyle{
        flex_direction:FlexDirection::Column,align_items:Alignment::Center,width:Length::Percent(1.),row_gap:Length::Points(24.),
        padding:Edges{top:Length::Points(64.),bottom:Length::Points(36.),..Edges::all(Length::Points(0.))},..Default::default()
    },..Default::default()}).on_layout_change(move |tree,id,r|{
        let (w,h)=(r.size().width(),r.size().height());
        let mut dots=Vec::new();
        for i in 0..(w/24.) as usize{
            for j in 0..(h/24.) as usize{
                let (x,y)=(12.+24.*i as f64,12.+24.*j as f64);
                let strength=(1.-((x/w-0.5)*1.55).powi(2)-((y/h-0.44)*1.7).powi(2)).max(0.);
                dots.push(chart::fill(x,y,1.6,1.6,0.8,with_alpha(p.text_secondary,0.16*strength as f32)));
            }
        }
        tree.set_content(id,dots)
    }).child(pill(p).child(dot(p.iris)).child(mono("Optical Pack v0.1 · Zero-Idle-Frame Native GPU",p.text_secondary)))
        .child(column(14.).child(headline(state,p))
        .child(text("Self-drawn wgpu shaders and subpixel vector primitives engineered for zero-idle-\nframe efficiency. Physical spring micro-interactions that settle cleanly to 0.0 FPS.",body)))
        .child(actions).child(metrics)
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

fn headline(state: &StudioState, p: LuminousPalette) -> View {
    let mut title = luminous_text_style(LuminousTypeRole::HeroDisplay, p.text_primary);
    title.font_size = 48.;
    title.weight = 600;
    title.tracking = -1.2;
    let words = "Native Desktop UI with Optical Precision"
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
