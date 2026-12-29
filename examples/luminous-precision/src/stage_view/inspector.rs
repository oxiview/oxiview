//! The active source hands off its presented geometry to one modal surface.
use super::*;

pub(super) fn stage_overlays(
    state: &StudioState,
    palette: LuminousPalette,
) -> Result<View, UiError> {
    let flip_title = state
        .flip_title
        .get()
        .unwrap_or_else(|_| "Optical Inspector".into());
    let flip_key = state
        .flip_key
        .get()
        .unwrap_or_else(|_| "bento-telemetry".into());

    let model = state.clone();
    let selected = flip_key.clone();
    let dialog = FlipMorphDialog::new(palette, state.flip_open, flip_title, move || {
        inspector_body(&model, palette, &selected)
    })
    .shared_layout_key(flip_key)
    .width(640.)
    .overline("TRUE GEOMETRIC FLIP · 240Hz SPRING HANDOFF")
    .close_button("关闭  ESC")
    .view();

    let dock = bottom_optical_dock(state, palette);
    let palette_modal = command_palette_modal(state, palette)?;

    Ok(node()
        .style(Style {
            hit_test: false,
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges::all(Length::Points(0.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(dock)
        .child(dialog)
        .child(palette_modal))
}

fn inspector_body(model: &StudioState, p: LuminousPalette, key: &str) -> Result<View, UiError> {
    let spec = grid::CARDS
        .iter()
        .find(|card| card.key == key)
        .ok_or_else(|| UiError::View("Unknown inspector".into()))?;
    let preview = oxiview::signal(false).map_err(to_ui_err)?;
    let state = model.clone();
    let content = reactive_col(
        false,
        move || preview.get(),
        move |expanded| {
            if expanded {
                return live_preview(&state, p, spec.key);
            }
            let mut panel = column(0.);
            panel.background = p.well;
            panel.border_color = p.border_hairline;
            panel.border_radii = CornerRadii::uniform(10.);
            panel.layout.padding = Edges::symmetric(Length::Points(14.), Length::Points(12.));
            panel.layout.border_width = Edges::all(1.);
            panel.cursor = Some(oxiview::PointerCursor::Hand);
            let source = format!(
                "// oxiview-core · 原生共享元素变形      ▶ 点击查看交互演示\n\
             view.shared_layout(\"{}\",\n    MotionSpec::Spring(LuminousSprings::CARD_MORPH))",
                spec.key,
            );
            Ok(node()
                .style(panel)
                .semantics(NodeSemantics::new(
                    SemanticRole::Button,
                    "Show interactive example",
                ))
                .focusable(oxiview::input::FocusPolicy::Tab)
                .on_action(
                    oxiview::input::Action::new("studio.preview", "Show interactive example"),
                    move |_, _, _| {
                        let _ = preview.set(true);
                    },
                )
                .activate_with("studio.preview")
                .child(text(
                    source,
                    label(LuminousTypeRole::MonoMeta, p.text_primary, 12., 20.4),
                )))
        },
    );
    Ok(node()
        .style(column(16.))
        .child(text(
            spec.description,
            label(LuminousTypeRole::Body, p.text_secondary, 13., 22.),
        ))
        .child(content))
}

fn live_preview(model: &StudioState, p: LuminousPalette, key: &str) -> Result<View, UiError> {
    let live = match key {
        "bento-dag" => {
            let dag = SignalPulseDag::new(p, model.dag_query);
            *model.handles.inspector_dag.borrow_mut() = Some(dag.handle());
            dag.view()
        }
        "bento-oscilloscope" => {
            SpringOscilloscope::with_signals(p, model.profile, model.damping, model.guides)
                .map_err(to_ui_err)?
                .view()
        }
        "bento-telemetry" => {
            let chart = LuminousTelemetryChart::new(p, model.live_stream).waveform();
            let inspector = chart.handle();
            let source = model.handles.telemetry.borrow().clone();
            chart.view().on_setup(move |tree, _| {
                if let Some(chart) = source {
                    let (start, width) = chart.window();
                    inspector.set_mode(tree, chart.mode(), std::time::Duration::ZERO)?;
                    inspector.set_window(tree, start, width)?;
                }
                Ok(())
            })
        }
        _ => {
            // Do not replace the stage's viewport registrations with modal descendants.
            let playback = || crate::retained::Playback::new().map_err(to_ui_err);
            let modal = StudioState {
                handles: Default::default(),
                border_playback: playback()?,
                beam_playback: playback()?,
                ..model.clone()
            };
            let playing = model.live_stream.get().map_err(to_ui_err)?;
            modal
                .border_playback
                .enabled
                .set(playing)
                .map_err(to_ui_err)?;
            modal
                .beam_playback
                .enabled
                .set(playing)
                .map_err(to_ui_err)?;
            grid::specimen(&modal, p, key)?
        }
    };
    Ok(live)
}
