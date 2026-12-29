//! Native shader graph. Node boxes and Bézier ports share the same layout model.

use super::{Inspector, icon, label, mono, plate, row, spacer};
use crate::app::to_ui_err;
use crate::gallery_view::chart::{fill, stroke};
use oxiview::input::{Action, FocusPolicy, NodeSemantics, SemanticRole};
use oxiview::luminous::{LuminousPalette, with_alpha};
use oxiview::style::{
    Edges, FlexDirection, LayoutPatch, LayoutStyle, Length, Overflow, Position, Style, StylePatch,
};
use oxiview::window::{PathCommand, Primitive};
use oxiview::{
    AnimationStatus, CornerRadii, IconName, Point, Size, UiError, View, effect, node, signal,
};

pub(super) const NAMES: [&str; 4] = ["PointerField", "SpringSolver", "OpticalGlass", "VelloScene"];
fn ports(lang: super::LuminousLanguage) -> [(&'static str, &'static str); 4] {
    [
        ("vec2<f32>", lang.text("out: xy", "输出 xy")),
        (
            lang.text("in: target", "目标输入"),
            lang.text("out: state", "状态输出"),
        ),
        (lang.text("in: blur", "输入模糊值"), "wgsl"),
        (
            lang.text("in: layer", "输入图层"),
            lang.text("swapchain", "交换链"),
        ),
    ]
}
const HEIGHT: f64 = 66.;

fn nodes(s: Size) -> [(f64, f64, f64); 4] {
    let w = s.width();
    let width = (w * 0.276).clamp(115., 176.);
    let bottom = (s.height() - HEIGHT - 22.).max(0.);
    if w < 560. {
        let width = ((w - 68.) * 0.5).clamp(80., 176.);
        let right = (w - 16. - width).max(0.);
        return [
            (16., 24., width),
            (right, 24., width),
            (16., bottom, width),
            (right, bottom, width),
        ];
    }
    [
        (16., 24., width),
        ((w - width) * 0.5, 114., width),
        (w - width - 58., 24., width),
        (w - width - 20., bottom, width),
    ]
}

pub(super) fn view(p: LuminousPalette, model: Inspector) -> Result<View, UiError> {
    let lang = model.lang;
    let size = signal(Size::new(0., 0.)).map_err(to_ui_err)?;
    let phase = signal(1.).map_err(to_ui_err)?;
    let mut last = 0;
    let mut start = None;
    let mut board = node()
        .style(Style {
            background: p.well,
            border_radii: CornerRadii::uniform(9.),
            overflow: Overflow::Clip,
            layout: LayoutStyle {
                position: Position::Relative,
                flex_grow: 1.,
                min_height: Length::Points(270.),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_layout_change(move |_, _, rect| {
            size.set_if_changed(rect.size())
                .map(|_| ())
                .map_err(to_ui_err)
        })
        .on_binding(move |id, sender| {
            effect(move || {
                let _ = model.pulse.get()?;
                sender
                    .wake_animation_driver(id)
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(to_ui_err)
        })
        .on_animation_frame(move |tree, _, at| {
            let next = model.pulse.get().map_err(to_ui_err)?;
            if next != last {
                start = Some(at);
                last = next;
            }
            let t = if tree.reduced_motion() {
                1.
            } else {
                start.map_or(1., |time| {
                    (at.saturating_sub(time).as_secs_f64() / 0.85).min(1.)
                })
            };
            phase.set_if_changed(t).map_err(to_ui_err)?;
            Ok(if t < 1. {
                AnimationStatus::Active
            } else {
                AnimationStatus::Settled
            })
        })
        .bind_content(move || Ok(wires(p, size.get()?, phase.get()?, model.tint()?)));
    for (idx, name) in NAMES.into_iter().enumerate() {
        let card = graph_node(p, model, size, idx, name);
        board = board.child(card);
    }
    Ok(plate(p, 2., 16., 14.)
        .style_patch(StylePatch {
            layout: LayoutPatch {
                min_width: Some(Length::Points(400.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            row(6.)
                .child(icon(IconName::Sparkles, p.iris))
                .child(label(
                    lang.text(
                        "Reactive Signal & Shader Node Graph",
                        "响应式信号与着色器节点图",
                    ),
                    12.,
                    600,
                    p.text_primary,
                ))
                .child(spacer())
                .child(mono(
                    lang.text("4 nodes · 3 active edges", "4 个节点 · 3 条活动连线"),
                    p.text_secondary,
                )),
        )
        .child(board))
}

fn wires(p: LuminousPalette, size: Size, phase: f64, tint: oxiview::Color) -> Vec<Primitive> {
    let mut out = Vec::new();
    for i in 0..(size.width() / 20.) as usize {
        for j in 0..(size.height() / 20.) as usize {
            out.push(fill(
                10. + 20. * i as f64,
                10. + 20. * j as f64,
                1.6,
                1.6,
                0.8,
                p.grid_dot,
            ));
        }
    }
    let cards = nodes(size);
    for (i, (pair, color)) in cards
        .windows(2)
        .zip([tint, p.cyan, p.text_secondary])
        .enumerate()
    {
        let (x, y, w) = pair[0];
        let (b, c, d) = pair[1];
        let (start, end, ctrl1, ctrl2) = if b >= x + w {
            let gap = (b - x - w) * 0.5;
            let y0 = y + HEIGHT * 0.5;
            let y1 = c + HEIGHT * 0.5;
            (
                Point::new(x + w, y0),
                Point::new(b, y1),
                Point::new(b - gap, y0),
                Point::new(b - gap, y1),
            )
        } else {
            let mid = (y + HEIGHT + c) * 0.5;
            (
                Point::new(x + w * 0.5, y + HEIGHT),
                Point::new(b + d * 0.5, c),
                Point::new(x + w * 0.5, mid),
                Point::new(b + d * 0.5, mid),
            )
        };
        let path = vec![
            PathCommand::MoveTo(start),
            PathCommand::CubicTo(ctrl1, ctrl2, end),
        ];
        stroke(&mut out, path.clone(), with_alpha(color, 0.68), 1.6);
        let head = phase * 3.4 - i as f64;
        if head > 0.
            && head < 1.4
            && let Ok(line) = oxiview::window::BezierPath::new(path)
        {
            out.push(Primitive::StrokePath(
                line,
                oxiview::window::StrokeStyle::round(3.)
                    .with_trim((head - 0.4).max(0.), head.min(1.)),
                oxiview::window::Brush::Solid(color),
            ));
        }
    }
    out
}

fn graph_node(
    p: LuminousPalette,
    model: Inspector,
    size: oxiview::Signal<Size>,
    idx: usize,
    name: &str,
) -> View {
    let (input, output) = ports(model.lang)[idx];
    node()
        .bind_style(move || {
            let (x, y, w) = nodes(size.get()?)[idx];
            let active = model.selected.get()? == idx;
            Ok(Style {
                background: p.plate,
                border_color: if active {
                    model.tint()?
                } else {
                    p.border_strong
                },
                border_radii: CornerRadii::uniform(9.),
                cursor: Some(oxiview::PointerCursor::Hand),
                layout: LayoutStyle {
                    position: Position::Absolute,
                    flex_direction: FlexDirection::Column,
                    width: Length::Points(w),
                    height: Length::Points(HEIGHT),
                    row_gap: Length::Points(10.),
                    padding: Edges::all(Length::Points(10.)),
                    border_width: Edges::all(1.),
                    inset: Edges {
                        left: Length::Points(x),
                        top: Length::Points(y),
                        right: Length::Auto,
                        bottom: Length::Auto,
                    },
                    ..Default::default()
                },
                ..Default::default()
            })
        })
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, name))
        .on_action(Action::new("gallery.inspect", name), move |_, _, _| {
            let _ = model.selected.set_if_changed(idx);
            model.emit();
        })
        .activate_with("gallery.inspect")
        .child(
            row(5.)
                .child(label(name, 12., 600, p.text_primary))
                .child(spacer())
                .child(super::dot(if idx == 0 { p.iris } else { p.cyan })),
        )
        .child(
            row(4.)
                .child(mono(input, p.text_secondary))
                .child(spacer())
                .child(mono(output, p.cyan)),
        )
}
