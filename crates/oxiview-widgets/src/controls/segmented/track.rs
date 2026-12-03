//! Equal-width option slots, retained selection semantics, and thumb placement.

use super::{SegmentOption, layout::TrackLayout};
use crate::controls::{
    Handle,
    choice::{Axis, Navigation, focus_policy},
    indicator::Indicator,
    label, reactive_ui_error,
    theme::ensure_theme,
    ui_reactive_error, update_semantics,
};
use oxiview_core::{
    CheckedState, NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree, View,
};
use oxiview_reactive::effect;
use oxiview_style::linear::TypeRole;
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
pub(super) struct Track {
    group: Handle,
    indicator: Indicator,
    layout: TrackLayout,
    segments: Rc<[Segment]>,
    selected: Rc<Cell<Option<usize>>>,
    first_enabled: Option<usize>,
}

#[derive(Clone, Default)]
struct Segment {
    face: Handle,
    label: Handle,
    disabled: bool,
}

impl Track {
    pub(super) fn new(disabled: impl IntoIterator<Item = bool>, layout: TrackLayout) -> Self {
        let segments: Rc<[_]> = disabled
            .into_iter()
            .map(|disabled| Segment {
                disabled,
                ..Default::default()
            })
            .collect();
        let first_enabled = segments.iter().position(|segment| !segment.disabled);
        Self {
            group: Handle::default(),
            indicator: Indicator::default(),
            layout,
            segments,
            selected: Rc::new(Cell::new(Some(0))),
            first_enabled,
        }
    }

    pub(super) fn node(&self, index: usize) -> Option<NodeId> {
        self.segments.get(index)?.face.node()
    }

    pub(super) fn len(&self) -> usize {
        self.segments.len()
    }

    pub(super) fn selected(&self) -> Option<usize> {
        self.selected.get()
    }

    fn tab_stop(&self, selected: Option<usize>) -> Option<usize> {
        selected
            .filter(|&index| self.segments.get(index).is_some_and(|item| !item.disabled))
            .or(self.first_enabled)
    }

    pub(super) fn view<T>(
        &self,
        name: &str,
        options: &[SegmentOption<T>],
        typography: TextStyle,
        selected: Option<usize>,
        choose: Rc<dyn Fn(usize)>,
    ) -> Result<View, UiError> {
        if options.len() < 2 || options.len() != self.len() {
            return Err(UiError::View(
                "segmented choice requires at least two matching slots".into(),
            ));
        }
        let navigation = Navigation::new(
            Axis::Both,
            self.segments
                .iter()
                .map(|segment| (segment.face.clone(), segment.disabled)),
        )?;
        let tab_stop = self.tab_stop(selected);
        let thumb = self
            .indicator
            .view(self.layout.axis(), selected, self.layout.surface());
        let mut group = self.layout.track(name, thumb);
        for (index, (option, segment)) in options.iter().zip(&*self.segments).enumerate() {
            let body = self
                .layout
                .face(index, focus_policy(Some(index) == tab_stop))?;
            let face = segment.view(
                body,
                option,
                typography.clone(),
                self.layout,
                Some(index) == selected,
            );
            let item = navigation.item(face, index, &option.label, choose.clone());
            group = group.child(segment.face.mount(item));
        }
        let initial = self.selected.clone();
        Ok(ensure_theme(self.group.mount(group.on_setup(
            move |_, _| {
                initial.set(selected);
                Ok(())
            },
        ))))
    }

    pub(super) fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.group.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }

    pub(super) fn select(&self, tree: &mut UiTree, next: Option<usize>) -> Result<(), UiError> {
        let previous = self.selected.get();
        if previous == next {
            return Ok(());
        }
        let transfer = tree
            .focused_node()
            .map(|id| tree.parent(id))
            .transpose()?
            .flatten()
            .is_some_and(|id| Some(id) == self.group.node());
        self.indicator.move_to(
            tree,
            previous.and_then(|index| self.node(index)),
            next.and_then(|index| Some((index, self.node(index)?))),
            self.layout.axis(),
        )?;
        for (index, active) in [(previous, false), (next, true)] {
            if let Some(segment) = index.and_then(|i| self.segments.get(i)) {
                segment.set_selected(tree, active)?;
            }
        }
        let stop = self.tab_stop(next);
        for index in [self.tab_stop(previous), stop].into_iter().flatten() {
            if let Some(id) = self.node(index) {
                tree.set_focus_policy(id, focus_policy(Some(index) == stop))?;
            }
        }
        if transfer && let Some(id) = stop.and_then(|i| self.node(i)) {
            tree.focus(id)?;
        }
        self.selected.set(next);
        Ok(())
    }
}

impl Segment {
    fn view<T>(
        &self,
        mut view: View,
        option: &SegmentOption<T>,
        typography: TextStyle,
        layout: TrackLayout,
        selected: bool,
    ) -> View {
        let mut label = label(
            &option.label,
            typography,
            TypeRole::LabelLg,
            "segment-label",
        )
        .ellipsis();
        if selected {
            view = view.theme_variant("segment", "segment-selected");
            label = label.theme_variant("segment-label", "segment-label-selected");
        }
        if self.disabled {
            view = view
                .theme_variant("segment", "segment-unavailable")
                .on_setup(bind_unavailable);
        }
        let view = view.semantics(
            NodeSemantics::new(SemanticRole::Radio, &option.label)
                .with_checked(CheckedState::from(selected))
                .with_selected(selected),
        );
        layout.contents(view, self.label.mount(label), option.icon)
    }

    fn set_selected(&self, tree: &mut UiTree, selected: bool) -> Result<(), UiError> {
        let Some(id) = self.face.node() else {
            return Ok(());
        };
        let selectable_face = (!self.disabled).then_some(id);
        for (node, base, variant) in [
            (selectable_face, "segment", "segment-selected"),
            (self.label.node(), "segment-label", "segment-label-selected"),
        ] {
            if let Some(node) = node {
                if selected {
                    tree.set_theme_variant(node, base, variant)?;
                } else {
                    tree.set_theme_type(node, base)?;
                }
            }
        }
        update_semantics(tree, id, |sem| {
            sem.checked = Some(CheckedState::from(selected));
            sem.selected = Some(selected);
        })
    }
}

// Dim a disabled option exactly once. Its track already dims the entire subtree
// when disabled directly or through an ancestor.
fn bind_unavailable(tree: &mut UiTree, id: NodeId) -> Result<(), UiError> {
    let Some(group) = tree.parent(id)? else {
        return Ok(());
    };
    let state = tree.interaction_signal(group)?;
    let sender = tree.scoped_command_sender(id)?;
    let mut group_dimmed = false;
    effect(move || {
        let disabled = state.get()?.disabled;
        if disabled != group_dimmed {
            group_dimmed = disabled;
            if disabled {
                sender.set_theme_type(id, "segment")
            } else {
                sender.set_theme_variant(id, "segment", "segment-unavailable")
            }
            .map_err(reactive_ui_error)?;
        }
        Ok(())
    })
    .map(|_| ())
    .map_err(ui_reactive_error)
}
