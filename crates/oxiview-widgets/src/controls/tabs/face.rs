//! Accessible tab faces keep the title's ink synchronized with selection and pointer hover.

use super::TabItem;
use crate::{
    controls::{Handle, choice::focus_policy, label, px, update_semantics},
    icon::icon,
};
use oxiview_core::{
    NodeId, NodeSemantics, PointerEventKind, SemanticRole, TextStyle, UiError, UiTree, View, node,
};
use oxiview_style::{Alignment, Edges, LayoutPatch, StylePatch, linear::TypeRole};

#[derive(Default)]
pub(super) struct TabFace {
    pub(super) face: Handle,
    title: Handle,
}

impl TabFace {
    pub(super) fn node(&self) -> Option<NodeId> {
        self.face.node()
    }

    pub(super) fn contents<T>(
        &self,
        mut body: View,
        item: &TabItem<T>,
        typography: TextStyle,
        selected: bool,
    ) -> View {
        let mut semantics =
            NodeSemantics::new(SemanticRole::Tab, &item.title).with_selected(selected);
        if let Some(name) = item.icon {
            body = body.child(icon(name));
        }
        let mut title = label(
            &item.title,
            typography.clone(),
            TypeRole::LabelLg,
            "tab-label",
        );
        if selected {
            title = title.theme_variant("tab-label", "tab-label-selected");
        }
        body = body.child(self.title.mount(title));
        if let Some(count) = &item.badge {
            body = body.child(badge(count, typography));
            semantics = semantics.with_value(count);
        }
        let text = self.title.clone();
        self.face.mount(
            body.semantics(semantics)
                .on_pointer(move |event, _, queue| {
                    if matches!(
                        event.kind,
                        PointerEventKind::Enter | PointerEventKind::Leave
                    ) && let Some(label) = text.node()
                    {
                        let face = event.current_target;
                        queue.update(face, move |tree| refresh_title(tree, face, label));
                    }
                }),
        )
    }

    pub(super) fn select(
        &self,
        tree: &mut UiTree,
        selected: bool,
        tab_stop: bool,
    ) -> Result<(), UiError> {
        if let (Some(face), Some(title)) = (self.face.node(), self.title.node()) {
            tree.set_focus_policy(face, focus_policy(tab_stop))?;
            update_semantics(tree, face, |sem| sem.selected = Some(selected))?;
            refresh_title(tree, face, title)?;
        }
        Ok(())
    }
}

fn refresh_title(tree: &mut UiTree, face: NodeId, title: NodeId) -> Result<(), UiError> {
    let state = tree.interaction_state(face)?;
    if tree.semantics(face)?.and_then(|sem| sem.selected) == Some(true) {
        tree.set_theme_variant(title, "tab-label", "tab-label-selected")?;
    } else if state.hovered && !state.disabled {
        tree.set_theme_variant(title, "tab-label", "tab-label-hover")?;
    } else {
        tree.set_theme_type(title, "tab-label")?;
    }
    Ok(())
}

fn badge(count: &str, typography: TextStyle) -> View {
    let mut typography = crate::controls::typography(typography, TypeRole::TabularSm);
    typography.tabular_nums = true;
    node()
        .theme_type("tab-badge")
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                align_items: Some(Alignment::Center),
                padding: Some(Edges {
                    left: px(4.),
                    right: px(4.),
                    ..Edges::all(px(0.))
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(label(
            count,
            typography,
            TypeRole::TabularSm,
            "tab-badge-label",
        ))
}
