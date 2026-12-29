//! The shared twelve-column stage, controls and inspectable specimen captions.
mod cards;

use super::*;

pub(super) struct Card {
    pub key: &'static str,
    title: &'static str,
    subtitle: &'static str,
    tag: &'static str,
    pub inspect: &'static str,
    pub description: &'static str,
    span: u16,
    group: usize,
}

pub(super) fn cards(lang: LuminousLanguage) -> impl Iterator<Item = Card> {
    cards::bento(lang)
        .into_iter()
        .chain(cards::first_cases(lang))
        .chain(cards::last_cases(lang))
}

fn grid(cards: Vec<(u16, View)>) -> View {
    let (spans, items): (Vec<_>, Vec<_>) = cards.into_iter().unzip();
    let children = items.into_iter().zip(&spans).map(|(item, span)| {
        let mut cell = column(0.);
        cell.layout.min_width = Length::Points(0.);
        cell.layout.grid_column_end = GridPlacement::Span(*span);
        node().style(cell).child(item)
    });
    node()
        .style(Style {
            layout: LayoutStyle {
                display: Display::Grid,
                width: Length::Percent(1.0),
                grid_template_columns: tracks(12),
                column_gap: Length::Points(16.),
                row_gap: Length::Points(16.),
                ..Default::default()
            },
            ..Default::default()
        })
        .children(children)
        .on_layout_change(move |tree, id, bounds| {
            let narrow = bounds.size().width() <= 936.;
            for (child, span) in tree.children(id)?.to_vec().into_iter().zip(&spans) {
                let next = GridPlacement::Span(if narrow { 12 } else { *span });
                let mut style = tree.style(child)?.clone();
                if style.layout.grid_column_end != next {
                    style.layout.grid_column_end = next;
                    tree.set_style(child, style)?;
                }
            }
            Ok(())
        })
}

pub(super) fn primary_bento_row(state: &StudioState, p: LuminousPalette) -> Result<View, UiError> {
    let lang = state.lang();
    let chart = LuminousTelemetryChart::new(p, state.chart_playback.enabled)
        .language(lang)
        .waveform();
    let chart_handle = chart.handle();
    *state.handles.telemetry.borrow_mut() = Some(chart_handle);
    let chart = chart.view();
    let options = [("Live", "实时"), ("Burst", "突发"), ("Calm", "平稳")]
        .map(|(id, zh)| LuminousSegmentOption::new(id, lang.text(id, zh)));
    let modes = DualSpeedSegmented::new(
        p,
        lang.text("Chart mode", "图表模式"),
        state.chart_mode,
        options.into(),
    )
    .map_err(to_ui_err)?
    .compact()
    .view();
    let scope = SpringOscilloscope::with_signals(p, state.profile, state.damping, state.guides)
        .map_err(to_ui_err)?
        .language(lang);
    *state.handles.oscilloscope.borrow_mut() = Some(scope.handle());
    let dag = SignalPulseDag::new(p, state.dag_query).language(lang);
    let fire = dag.handle();
    *state.handles.dag.borrow_mut() = Some(fire.clone());
    let pulse = LuminousButton::new(p, lang.text("⚡ Emit Signal Pulse", "⚡ 发射信号脉冲"))
        .on_activate(move |tree, at| fire.fire_pulse(tree, at))
        .view();
    let items = [
        (state.chart_playback.track(chart), Some(modes), 260),
        (scope.view(), None, 330),
        (dag.view(), Some(pulse), 400),
    ];
    Ok(grid(
        items
            .into_iter()
            .zip(cards::bento(lang))
            .map(|((body, tools, delay), spec)| {
                let tile = card(state, p, &spec, body, tools);
                let mut shell = column(0.);
                shell.layout.flex_grow = 1.;
                (
                    spec.span,
                    stagger(node().style(shell).child(tile), state, delay),
                )
            })
            .collect(),
    ))
}

fn card(
    state: &StudioState,
    p: LuminousPalette,
    spec: &Card,
    body: View,
    tools: Option<View>,
) -> View {
    let mut head = row(10.);
    head.layout.align_items = Alignment::Start;
    head.layout.justify_content = ContentAlignment::SpaceBetween;
    head.layout.padding.right = Length::Points(32.);
    let mut caption = column(4.);
    caption.layout.min_width = Length::Points(0.);
    let mut header = node().style(head).child(
        node()
            .style(caption)
            .child(text(
                spec.title,
                label(LuminousTypeRole::CardTitle, p.text_primary, 14., 18.),
            ))
            .child(text(
                spec.subtitle,
                label(LuminousTypeRole::Body, p.text_secondary, 12., 17.),
            )),
    );
    if let Some(tool) = tools {
        header = header.child(tool);
    } else if !spec.tag.is_empty() {
        let mut tag = row(5.);
        tag.background = oxiview::luminous::with_alpha(p.cyan, 0.08);
        tag.border_color = oxiview::luminous::with_alpha(p.cyan, 0.22);
        tag.border_radii = CornerRadii::uniform(6.);
        tag.layout.padding = Edges::symmetric(Length::Points(8.), Length::Points(4.));
        tag.layout.border_width = Edges::all(1.);
        tag.layout.flex_shrink = 0.;
        header = header.child(node().style(tag).child(text(
            spec.tag,
            label(LuminousTypeRole::Keycap, p.cyan, 10., 11.),
        )));
    }
    let owner = state.clone();
    let open = state.flip_open;
    let source = state.flip_key;
    let key = spec.key;
    ProximityRimCard::new(p, node().style(column(13.)).child(header).child(body))
        .language(state.lang())
        .rim_signal(state.guides)
        .shared_layout_key(key)
        .on_inspect(move || owner.open_flip(key))
        .view()
        .style_patch(oxiview::style::StylePatch {
            layout: oxiview::style::LayoutPatch {
                flex_grow: Some(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::Region, key))
        .on_binding(move |id, sender| {
            oxiview::effect(move || {
                if open.get()? && source.get()? == key {
                    sender
                        .update(id, move |tree| tree.capture_shared_layout(id).map(|_| ()))
                        .map_err(|e| oxiview::ReactiveError::User(e.to_string()))?;
                }
                Ok(())
            })
            .map_err(to_ui_err)?;
            Ok(())
        })
}

fn matrix_heading(p: LuminousPalette, lang: LuminousLanguage, filter: View) -> View {
    let mut head = row(14.);
    head.layout.flex_wrap = FlexWrap::Wrap;
    head.layout.align_items = Alignment::End;
    head.layout.justify_content = ContentAlignment::SpaceBetween;
    head.layout.row_gap = Length::Points(14.);
    head.layout.padding.bottom = Length::Points(14.);
    head.layout.border_width.bottom = 1.;
    head.border_color = p.border_hairline;
    let mut intro = column(7.);
    intro.layout.align_items = Alignment::Start;
    let mut badge = p;
    badge.text_secondary = p.cyan;
    node()
        .style(head)
        .child(
            node()
                .style(intro)
                .child(
                    StatusCapsule::new(
                        badge,
                        lang.text("OPTICS & MOTION · 9 CASES", "光学与动效 · 9 个示例"),
                    )
                    .tone(StatusTone::Telemetry)
                    .pulsing(false)
                    .view(),
                )
                .child(text(
                    lang.text(
                        "Luminous Precision · Interactive primitives",
                        "Luminous Precision · 进阶光学与动效原语",
                    ),
                    luminous_text_style(LuminousTypeRole::SectionTitle, p.text_primary),
                ))
                .child(text(
                    lang.text(
                        "Explore each effect, or open a card to see how it works.",
                        "在卡片内体验效果，点击右上角展开查看实现原理。",
                    ),
                    label(LuminousTypeRole::Body, p.text_secondary, 13., 18.),
                )),
        )
        .child(filter)
}

pub(super) fn primitives_matrix_section(
    state: &StudioState,
    p: LuminousPalette,
) -> Result<View, UiError> {
    let lang = state.lang();
    let options = [
        ("all", lang.text("All (9)", "全部 (9)")),
        ("rim", lang.text("Light & Edges", "光学边框 & 聚光")),
        ("morph", lang.text("Motion & Blur", "灵动形态 & 模糊")),
        ("beam", lang.text("Beams & Text", "拓扑光束 & 字符")),
    ];
    let filter = DualSpeedSegmented::new(
        p,
        lang.text("Primitive category filter", "原语分类筛选"),
        state.matrix_filter,
        options
            .map(|(id, title)| LuminousSegmentOption::new(id, title))
            .into(),
    )
    .map_err(to_ui_err)?
    .view();
    let heading = matrix_heading(p, lang, filter);
    let signal = state.matrix_filter;
    let owner = state.clone();
    let section = state.handles.matrix.clone();
    let mut style = column(16.);
    style.layout.margin.top = Length::Points(10.);
    Ok(node()
        .style(style)
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            lang.text("Optical primitive matrix", "光学原语矩阵"),
        ))
        .on_mount(move |id| section.set(Some(id)))
        .child(heading)
        .child(reactive_col(
            false,
            move || signal.get(),
            move |category| {
                let mut tiles = Vec::with_capacity(9);
                for spec in cards(lang)
                    .skip(3)
                    .filter(|c| category == 0 || category == c.group)
                {
                    tiles.push((
                        spec.span,
                        card(&owner, p, &spec, specimen(&owner, p, spec.key)?, None),
                    ));
                }
                if category == 0 {
                    let studio = super::glass(&owner, p, 560.)?;
                    let body = node()
                        .style(column(14.))
                        .child(text(
                            lang.text("09 · Clear Glass Studio", "09 · 玻璃工作台"),
                            luminous_text_style(LuminousTypeRole::CardTitle, p.text_primary),
                        ))
                        .child(studio.view().surface_boundary());
                    tiles.push((12, ProximityRimCard::new(p, body).language(lang).view()));
                }
                Ok(grid(tiles))
            },
        )))
}

pub(super) fn specimen(
    state: &StudioState,
    p: LuminousPalette,
    key: &str,
) -> Result<View, UiError> {
    let h = &state.handles;
    let lang = state.lang();
    Ok(match key {
        "primitive-01" => {
            let lab = BorderTrailLab::new(p)
                .map_err(to_ui_err)?
                .language(lang)
                .live_stream(state.border_playback.enabled);
            *h.border_lab.borrow_mut() = Some(lab.handle());
            state.border_playback.track(lab.view())
        }
        "primitive-02" => CursorGlowingGrid::new(p).language(lang).view(),
        "primitive-03" => {
            let island = DynamicStatusIsland::new(p).language(lang);
            *h.island.borrow_mut() = Some(island.handle());
            island.view()
        }
        "primitive-04" => {
            let blur = ProgressiveBlurScroll::new(p).language(lang);
            *h.progressive_blur.borrow_mut() = Some(blur.handle());
            blur.view()
        }
        "primitive-05" => {
            let lamp = PrismLampHeader::new(p).language(lang);
            *h.prism_lamp.borrow_mut() = Some(lamp.handle());
            lamp.view()
        }
        "primitive-06" => {
            let beam = AnimatedBeamHub::new(p, state.beam_playback.enabled).language(lang);
            *h.beam_hub.borrow_mut() = Some(beam.handle());
            state.beam_playback.track(beam.view())
        }
        "primitive-07" => {
            let scramble = TextScrambleLab::new(p).language(lang);
            *h.scramble_lab.borrow_mut() = Some(scramble.handle());
            scramble.view()
        }
        "primitive-08" => motion_samples(p, lang),
        _ => return Err(UiError::View("Unknown optical specimen".into())),
    })
}
