//! Retained flowchart cards and reactive status decorations.
use super::dag_layout::Lineage;
use super::{
    DagLayout, DagNode,
    dag_view::{Activation, Registry},
    surface::{at, full},
};
use crate::{Error, canvas::ui};
use oxiview_core::{Action, FocusPolicy, NodeSemantics, SemanticRole, View, node};
use oxiview_reactive::Signal;
use oxiview_style::linear::TypeRole;
pub(super) struct CardState {
    pub(super) layout: Signal<DagLayout>,
    pub(super) selected: Signal<Option<String>>,
    pub(super) lineage: Signal<Option<Lineage>>,
    pub(super) activate: Option<Activation>,
    pub(super) mounted: Registry,
}
pub(super) fn card(n: DagNode, item: Signal<DagNode>, state: CardState) -> View {
    let id = n.id;
    let key = id.clone();
    let activating = id.clone();
    let position = id.clone();
    let content = node()
        .theme_type("extra-card")
        .focusable(FocusPolicy::Tab)
        .on_mount(move |target| {
            state.mounted.borrow_mut().insert(key, target);
        })
        .bind_semantics(move || {
            Ok(Some(
                NodeSemantics::new(SemanticRole::Button, item.get()?.title)
                    .with_selected(state.selected.get()?.as_ref() == Some(&id)),
            ))
        })
        .activate_with("activate")
        .on_action(Action::new("activate", "Select node"), move |_, _, _| {
            let _ = state.selected.set(Some(activating.clone()));
            if let Some(cb) = &state.activate {
                cb(activating.clone());
            }
        })
        .child(at(
            ui::label("", TypeRole::TitleSm, "extra-text").bind_text(move || Ok(item.get()?.title)),
            8.,
            4.,
            n.size.width() - 16.,
            18.,
        ))
        .child(at(
            ui::label("", TypeRole::CaptionXs, "extra-muted")
                .bind_text(move || Ok(item.get()?.subtitle.unwrap_or_default())),
            8.,
            23.,
            n.size.width() - 16.,
            16.,
        ))
        .child(at(
            node()
                .theme_type(n.status.theme())
                .on_binding(move |id, sender| {
                    oxiview_reactive::effect(move || {
                        sender
                            .set_theme_type(id, item.get()?.status.theme())
                            .map_err(|e| oxiview_reactive::ReactiveError::User(e.to_string()))
                    })
                    .map_err(Error::from)
                    .map_err(Error::into_ui_error)?;
                    Ok(())
                })
                .child(
                    ui::label("", TypeRole::CaptionXs, "extra-text")
                        .bind_text(move || Ok(item.get()?.status.tag().into())),
                ),
            8.,
            42.,
            44.,
            18.,
        ))
        .child(at(
            ui::label("", TypeRole::TabularSm, "extra-muted")
                .bind_text(move || Ok(item.get()?.metric.unwrap_or_default())),
            60.,
            42.,
            n.size.width() - 64.,
            18.,
        ));
    let content = content.style_patch(ui::layout_patch(full()));
    node().child(content).bind_style(move || {
        let rect = state
            .layout
            .with(|l| l.positions.get(&position).copied())?
            .unwrap_or_default();
        let mut s = ui::absolute(rect.origin(), rect.size());
        if state
            .lineage
            .with(|l| l.as_ref().is_some_and(|l| !l.contains(&position)))?
        {
            s.opacity = 0.55;
        }
        Ok(s)
    })
}
