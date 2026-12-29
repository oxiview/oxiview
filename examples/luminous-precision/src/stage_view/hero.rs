//! Layered light field, entrance choreography and responsive metric strip.
use super::*;
use oxiview::{
    rich_text,
    style::{LayoutPatch, StylePatch},
    text::{RichText, TextSpan, TextSpanStyle},
};

pub(super) fn hero_shell(state: &StudioState, p: LuminousPalette) -> Result<View, UiError> {
    let aurora = state.aurora.borrow().mount_on(node().style(fill()));
    let headline = BlurTextHeadline::new(p, "Native Desktop UI with Optical Precision");
    *state.handles.blur_headline.borrow_mut() = Some(headline.handle());
    let mut intro = column(10.);
    intro.layout.max_width = Length::Points(740.);
    intro.layout.width = Length::Percent(1.);
    intro.layout.align_items = Alignment::Start;
    let mut badge_palette = p;
    badge_palette.text_secondary = p.cyan;
    let badge = StatusCapsule::new(
        badge_palette,
        "Optical Pack v0.1 · WGSL OKLCH Shader · 240Hz Spring · Real FLIP Morph",
    )
    .pulsing(false)
    .tone(StatusTone::Verified)
    .view();
    let summary = node()
        .style(intro)
        .child(stagger(badge, state, 0))
        .child(headline.view())
        .child(stagger(summary(p)?, state, 140));
    let mut top = row(14.);
    top.layout.justify_content = ContentAlignment::SpaceBetween;
    top.layout.flex_wrap = FlexWrap::Wrap;
    top.layout.row_gap = Length::Points(14.);
    let mut body = column(20.);
    body.layout.width = Length::Percent(1.);
    body.layout.position = Position::Relative;
    body.layout.padding = Edges {
        top: Length::Points(28.),
        ..Edges::all(Length::Points(26.))
    };
    body.z_index = Some(2);
    let stage = node()
        .style(body)
        .child(
            node()
                .style(top)
                .child(summary)
                .child(stagger(hero_actions(state, p), state, 190)),
        )
        .child(metrics(state, p));
    let id = state.handles.hero.clone();
    Ok(node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Hero stage"))
        .on_mount(move |hero| id.set(Some(hero)))
        .style(Style {
            background: p.base,
            border_color: p.border_hairline,
            border_radii: CornerRadii::uniform(18.),
            overflow: Overflow::Clip,
            box_shadow: soft_shadow(
                p,
                24.,
                64.,
                0.,
                if p.appearance == LuminousAppearance::ObsidianDark {
                    107
                } else {
                    22
                },
            ),
            layout: LayoutStyle {
                position: Position::Relative,
                width: Length::Percent(1.),
                border_width: Edges::all(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(aurora)
        .child(oxiview::luminous::DotGrid::Aurora.view(p))
        .child(stage))
}

fn fill() -> Style {
    Style {
        hit_test: false,
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn summary(p: LuminousPalette) -> Result<View, UiError> {
    let mut copy = String::new();
    let mut spans = Vec::new();
    for (chunk, bold) in [
        ("融合 ", false),
        ("WGSL OKLCH 光学流场", true),
        ("、", false),
        ("240Hz 可打断物理弹簧", true),
        ("、", false),
        ("真几何 FLIP 卡片变形", true),
        ("、", false),
        ("120Hz 流式 10 万点遥测", true),
        (" 与 ", false),
        ("事件驱动脉冲节点图", true),
        (
            "。点击右上角胶囊可随时切换为 0.0 FPS 桌面零帧节能态。",
            false,
        ),
    ] {
        let start = copy.len();
        copy.push_str(chunk);
        if bold {
            spans.push(TextSpan {
                range: start..copy.len(),
                style: TextSpanStyle {
                    weight: Some(700),
                    ..Default::default()
                },
            });
        }
    }
    Ok(rich_text(
        RichText::new(copy, spans).map_err(to_ui_err)?,
        label(LuminousTypeRole::Body, p.text_secondary, 14., 22.4),
    ))
}

fn hero_actions(state: &StudioState, p: LuminousPalette) -> View {
    let commit = state.clone();
    let tour = state.clone();
    let jitter = state.clone();
    let actions = [
        LuminousButton::reactive(p, state.commit_label)
            .variant(ButtonVariant::Primary)
            .on_click(move || commit.trigger_commit()),
        LuminousButton::new(p, "▶ 自动编排巡礼")
            .variant(ButtonVariant::Secondary)
            .on_click(move || tour.start_tour()),
        LuminousButton::new(p, "🎲 波动滚轮数字")
            .variant(ButtonVariant::Secondary)
            .on_click(move || jitter.jitter_odometers()),
    ];
    let mut style = row(10.);
    style.layout.flex_wrap = FlexWrap::Wrap;
    style.layout.row_gap = Length::Points(10.);
    node()
        .style(style)
        .children(actions.into_iter().map(|a| a.prominent().view()))
}

fn metrics(state: &StudioState, p: LuminousPalette) -> View {
    let mut grid = column(12.);
    grid.layout.display = Display::Grid;
    grid.layout.grid_template_columns = tracks(4);
    grid.layout.column_gap = Length::Points(12.);
    let mut strip = node().style(grid).on_layout_change(|tree, id, rect| {
        let n = if rect.size().width() <= 722. { 2 } else { 4 };
        let mut style = tree.style(id)?.clone();
        if style.layout.grid_template_columns.len() != n {
            style.layout.grid_template_columns = tracks(n);
            tree.set_style(id, style)?;
        }
        Ok(())
    });
    for (metric, unit, value, handle, delay) in [
        (
            "FRAME TIME (p95)",
            "ms",
            state.frame_time_text,
            &state.handles.frame_odometer,
            210,
        ),
        (
            "VIRTUAL ROWS @ 120Hz",
            "",
            state.rows_text,
            &state.handles.rows_odometer,
            260,
        ),
        (
            "SCENE ENCODE (µs)",
            "µs",
            state.encode_text,
            &state.handles.encode_odometer,
            310,
        ),
    ] {
        let mut ink = p;
        if unit == "µs" {
            ink.text_primary = p.cyan;
        }
        let mut counter = RollingOdometer::reactive(ink, value).label(metric);
        if !unit.is_empty() {
            counter = counter.unit(unit);
        }
        *handle.borrow_mut() = Some(counter.handle());
        let card = node().style(column(0.)).child(counter.view());
        strip = strip.child(stagger(card, state, delay));
    }
    let hue = state.accent_hue;
    let mut caption = row(5.);
    caption.layout.justify_content = ContentAlignment::SpaceBetween;
    let slider = node()
        .style(Style {
            background: p.plate,
            border_color: p.border_hairline,
            border_radii: CornerRadii::uniform(12.),
            layout: LayoutStyle {
                padding: Edges::symmetric(Length::Points(15.), Length::Points(13.)),
                border_width: Edges::all(1.),
                ..column(4.).layout
            },
            ..Default::default()
        })
        .child(
            node()
                .style(caption)
                .child(text(
                    "OKLCH ACCENT HUE",
                    label(LuminousTypeRole::Body, p.text_muted, 11., 14.),
                ))
                .child(
                    text("", label(LuminousTypeRole::MonoMeta, p.iris, 11., 14.))
                        .bind_text(move || Ok(format!("{:.0}°", hue.get()?))),
                ),
        )
        .child(
            Slider::new(hue, 175.0..=320.0)
                .step(1.)
                .label("OKLCH Accent Hue")
                .view()
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        height: Some(Length::Points(28.)),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    strip.child(stagger(slider, state, 360))
}
