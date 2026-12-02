//! Lifetime, invocation, and focus shared by anchored and point-positioned menus.

mod navigation;
mod rows;

pub(super) use rows::Row;

use crate::theme::ensure_theme;
use oxiview_base::Point;
use oxiview_core::{
    Action, AnchorPlacement, AnchoredPlacement, FocusEventKind, FocusPolicy, NodeId, NodeSemantics,
    OverlayOptions, OverlayPlacement, ScrollAxes, SemanticRole, UiError, UiTree, View, node,
};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_style::{Edges, FlexDirection, LayoutPatch, Length, Overflow, StylePatch};
use std::{cell::Cell, rc::Rc};

const OPEN: &str = "oxiview.menu.open";
const CHOOSE: &str = "oxiview.menu.choose";
const CANCEL: &str = "oxiview.menu.cancel";

struct Model {
    rows: Vec<Row>,
    selected: Option<Box<dyn Fn() -> Option<usize>>>,
    choose: Box<dyn Fn(usize) -> Result<(), UiError>>,
}

#[derive(Clone)]
pub(super) struct Menu {
    model: Rc<Model>,
    panel: Rc<Cell<Option<NodeId>>>,
}

impl Menu {
    pub(super) fn actions(rows: Vec<Row>, choose: impl Fn(usize) + 'static) -> Self {
        Self::new(rows, None, move |index| {
            choose(index);
            Ok(())
        })
    }

    pub(super) fn selection(
        rows: Vec<Row>,
        selected: impl Fn() -> Option<usize> + 'static,
        choose: impl Fn(usize) -> Result<(), UiError> + 'static,
    ) -> Self {
        Self::new(rows, Some(Box::new(selected)), choose)
    }

    fn new(
        rows: Vec<Row>,
        selected: Option<Box<dyn Fn() -> Option<usize>>>,
        choose: impl Fn(usize) -> Result<(), UiError> + 'static,
    ) -> Self {
        Self {
            model: Rc::new(Model {
                rows,
                selected,
                choose: Box::new(choose),
            }),
            panel: Rc::default(),
        }
    }

    pub(super) fn anchored(self, trigger: View) -> View {
        let wrap_trigger = self.model.selected.is_none();
        let view = trigger
            .focusable(FocusPolicy::Tab)
            .on_setup(|tree, id| set_expanded(tree, id, false))
            .on_action(Action::new(OPEN, "Open menu"), move |event, _, commands| {
                let menu = self.clone();
                let owner = event.target;
                commands.update(owner, move |tree| {
                    if menu.panel.get().is_some_and(|id| tree.contains(id)) {
                        return menu.close(tree, owner);
                    }
                    let placement = AnchoredPlacement::new(owner, AnchorPlacement::BottomStart)
                        .match_anchor_width(menu.model.selected.is_some());
                    let options = OverlayOptions::popover(owner, AnchorPlacement::BottomStart)
                        .placement(OverlayPlacement::Anchored(placement));
                    let parent = if wrap_trigger {
                        tree.parent(owner)?.ok_or(UiError::StaleNode)?
                    } else {
                        owner
                    };
                    menu.open(tree, owner, parent, options)
                });
            })
            .activate_with(OPEN);
        let view = ensure_theme(navigation::bind_trigger(view, OPEN));
        if wrap_trigger {
            // A supplied trigger may be a measured leaf. The popup shares its host
            // without becoming a layout child that would disable leaf measurement.
            node()
                .style_patch(StylePatch {
                    hit_test: Some(false),
                    ..Default::default()
                })
                .focusable(FocusPolicy::Programmatic)
                .on_focus(|event, tree, commands| {
                    if event.kind == FocusEventKind::Focus
                        && let Ok([trigger, ..]) = tree.children(event.target)
                        && tree
                            .interaction_state(*trigger)
                            .is_ok_and(|state| !state.disabled)
                    {
                        commands.focus(*trigger);
                    }
                })
                .child(view)
        } else {
            view
        }
    }

    pub(super) fn open_at(
        &self,
        tree: &mut UiTree,
        owner: NodeId,
        point: Point,
    ) -> Result<(), UiError> {
        self.close(tree, owner)?;
        self.open(
            tree,
            owner,
            owner,
            OverlayOptions::context_menu(point).auto_focus(false),
        )
    }

    fn open(
        &self,
        tree: &mut UiTree,
        owner: NodeId,
        parent: NodeId,
        options: OverlayOptions,
    ) -> Result<(), UiError> {
        let anchored = matches!(options.placement, OverlayPlacement::Anchored(_));
        let selection = self.model.selected.as_ref().and_then(|read| read());
        let name = tree.semantics(owner)?.map_or("Menu", |s| s.label.as_str());
        let role = if self.model.selected.is_some() {
            SemanticRole::ListBox
        } else {
            SemanticRole::Menu
        };
        let dismiss = self.clone();
        let cancel = self.clone();
        let watch = self.clone();
        let mut view = panel_view()
            .semantics(NodeSemantics::new(role, name))
            .overlay(options)
            .on_setup(move |tree, panel| watch.dismiss_on_focus_exit(tree, panel, owner))
            // With focus on the panel itself, confirmation must stay inside this menu.
            .on_action(Action::new(CHOOSE, "Choose focused item"), |_, _, _| {})
            .on_action(
                Action::new(CANCEL, "Dismiss menu"),
                move |_, _, commands| {
                    let menu = cancel.clone();
                    commands.update(owner, move |tree| menu.close(tree, owner));
                },
            )
            .on_dismiss(move |_, _, commands| {
                let menu = dismiss.clone();
                commands.update(owner, move |tree| menu.close(tree, owner));
            });
        if anchored {
            view = view.focus_return_target(owner);
        }
        for (index, row) in self.model.rows.iter().enumerate() {
            view = view.child(self.row_view(row, index, selection, owner));
        }
        let panel = tree.mount(parent, navigation::bind(view, &self.model.rows)?)?;
        if parent != owner {
            super::remove_with_target(tree, owner, panel)?;
        }
        self.panel.set(Some(panel));
        if anchored {
            set_expanded(tree, owner, true)?;
        }
        let initial = selection
            .filter(|&i| self.model.rows.get(i).is_some_and(Row::enabled))
            .or_else(|| self.model.rows.iter().position(Row::enabled));
        let children = tree.children(panel)?;
        let target = initial
            .and_then(|index| children.get(index).copied())
            .unwrap_or(panel);
        tree.focus(target)
    }

    fn dismiss_on_focus_exit(
        self,
        tree: &UiTree,
        panel: NodeId,
        owner: NodeId,
    ) -> Result<(), UiError> {
        let focus = tree.focused_signal()?;
        let sender = tree.scoped_command_sender(panel)?;
        effect(move || {
            let next = focus.get()?;
            let menu = self.clone();
            sender
                .update(panel, move |tree| {
                    if menu.panel.get() != Some(panel) || tree.focused_node() != next {
                        return Ok(());
                    }
                    // A primary press focuses the anchor before its release toggles the popup.
                    if next == Some(owner) && !tree.interaction_state(owner)?.focused {
                        return Ok(());
                    }
                    let mut ancestor = next;
                    while let Some(node) = ancestor {
                        if node == panel {
                            return Ok(());
                        }
                        ancestor = tree.parent(node)?;
                    }
                    menu.close(tree, owner)
                })
                .map_err(|error| ReactiveError::User(error.to_string()))
        })
        .map(|_| ())
        .map_err(|error| UiError::Reactive(error.to_string()))
    }

    fn row_view(&self, row: &Row, index: usize, selected: Option<usize>, owner: NodeId) -> View {
        let selection = self
            .model
            .selected
            .as_ref()
            .map(|_| selected == Some(index));
        let face = row.view(selection);
        if !row.enabled() {
            return face;
        }
        let menu = self.clone();
        face.focusable(FocusPolicy::Programmatic)
            .on_action(Action::new(CHOOSE, "Choose item"), move |_, _, commands| {
                let menu = menu.clone();
                commands.update(owner, move |tree| {
                    menu.close(tree, owner)?;
                    (menu.model.choose)(index)
                });
            })
            .activate_with(CHOOSE)
    }

    fn close(&self, tree: &mut UiTree, owner: NodeId) -> Result<(), UiError> {
        if let Some(panel) = self.panel.get().filter(|id| tree.contains(*id)) {
            let anchored = tree
                .overlay(panel)?
                .is_some_and(|options| matches!(options.placement, OverlayPlacement::Anchored(_)));
            tree.remove(panel)?;
            self.panel.set(None);
            if anchored {
                set_expanded(tree, owner, false)?;
            }
        }
        Ok(())
    }

    pub(super) fn sync_selection(
        &self,
        tree: &mut UiTree,
        selected: Option<usize>,
    ) -> Result<(), UiError> {
        if let Some(panel) = self.panel.get().filter(|id| tree.contains(*id)) {
            for (index, row) in tree.children(panel)?.to_vec().into_iter().enumerate() {
                rows::set_selected(tree, row, Some(index) == selected)?;
            }
        }
        Ok(())
    }
}

fn set_expanded(tree: &mut UiTree, owner: NodeId, expanded: bool) -> Result<(), UiError> {
    let mut semantics = tree.semantics(owner)?.cloned().unwrap_or_default();
    if semantics.role == SemanticRole::Generic {
        semantics.role = SemanticRole::Button;
    }
    if semantics.label.is_empty() {
        semantics.label = tree
            .text_source(owner)
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Menu".to_owned());
    }
    semantics.expanded = Some(expanded);
    tree.set_semantics(owner, Some(semantics))
}

fn panel_view() -> View {
    node()
        .theme_type("overlay-panel")
        .focusable(FocusPolicy::Programmatic)
        .auto_scroll(ScrollAxes::VERTICAL)
        .style_patch(StylePatch {
            overflow: Some(Overflow::Clip),
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                max_width: Some(Length::Percent(1.)),
                max_height: Some(Length::Percent(1.)),
                padding: Some(Edges::all(Length::Points(4.))),
                ..Default::default()
            },
            ..Default::default()
        })
}
