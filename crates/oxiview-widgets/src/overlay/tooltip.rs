//! Passive anchored hints that leave the target's pointer and focus handlers intact.

use crate::{keycap, theme::ensure_theme};
use oxiview_core::{
    AnchorPlacement, NodeId, NodeSemantics, OverlayOptions, PointerEventKind, SemanticRole,
    UiError, UiTree, View, node, text,
};
use oxiview_reactive::{ReactiveError, effect};
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, GridPlacement, LayoutPatch,
    Length::{self, Points},
    Position, StylePatch,
    linear::TypeRole,
};
use std::{cell::Cell, rc::Rc};

/// A hover and keyboard-focus hint for a target view in the owning window.
#[must_use]
pub struct Tooltip {
    target: View,
    text: String,
    shortcut: Option<String>,
    placement: AnchorPlacement,
}

impl Tooltip {
    /// Creates a hint centered above its target, with viewport collision handling.
    pub fn new(target: View, text: impl Into<String>) -> Self {
        Self {
            target,
            text: text.into(),
            shortcut: None,
            placement: AnchorPlacement::Top,
        }
    }

    /// Displays the supplied shortcut as a passive inline keycap.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Chooses the preferred side and alignment in window coordinates.
    pub fn placement(mut self, placement: AnchorPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Builds the target and its initially hidden, non-focusable hint.
    pub fn view(self) -> View {
        // Sharing an intrinsic grid cell gives the solver a passive anchor. A press
        // on the target is consequently outside the hint even if the target stops bubbling.
        let cell = LayoutPatch {
            grid_column_start: Some(GridPlacement::Line(1)),
            grid_row_start: Some(GridPlacement::Line(1)),
            ..Default::default()
        };
        let target = self.target.style_patch(StylePatch {
            layout: cell.clone(),
            ..Default::default()
        });
        let marker = node()
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: cell,
                ..Default::default()
            })
            .child(bubble(&self.text, self.shortcut.as_deref()));
        ensure_theme(
            node()
                .style_patch(StylePatch {
                    hit_test: Some(false),
                    layout: LayoutPatch {
                        display: Some(Display::Grid),
                        justify_content: Some(ContentAlignment::Start),
                        align_content: Some(ContentAlignment::Start),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .children([target, marker])
                .on_setup(move |tree, wrapper| install(tree, wrapper, self.placement)),
        )
    }
}

fn bubble(message: &str, shortcut: Option<&str>) -> View {
    let typography = super::typography(TypeRole::LabelSm);
    let label = text(message, typography)
        .theme_type("overlay-label")
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..Default::default()
        });
    let panel = node()
        .theme_type("overlay-panel")
        .semantics(NodeSemantics::new(SemanticRole::Tooltip, message))
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                align_items: Some(Alignment::Center),
                column_gap: Some(Points(6.)),
                padding: Some(Edges {
                    top: Points(4.),
                    bottom: Points(4.),
                    left: Points(8.),
                    right: Points(8.),
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(label);
    match shortcut {
        Some(shortcut) => panel.child(keycap(shortcut)),
        None => panel,
    }
}

fn install(tree: &mut UiTree, wrapper: NodeId, placement: AnchorPlacement) -> Result<(), UiError> {
    let &[target, marker, ..] = tree.children(wrapper)? else {
        return Err(UiError::View(
            "tooltip requires a target, marker and panel".into(),
        ));
    };
    let Some(&panel) = tree.children(marker)?.first() else {
        return Err(UiError::View("missing tooltip panel".into()));
    };
    tree.set_visible(marker, false)?;
    let options = OverlayOptions::tooltip(marker, placement)
        .dismiss_on_escape(true)
        .dismiss_on_outside_press(true);
    tree.set_overlay(panel, Some(options))?;
    tree.set_dismiss_handler(panel, move |_, _, commands| {
        commands.set_visible(marker, false);
    })?;
    // Pointer leave also runs during ancestor teardown. A scoped sender cancels
    // pending visibility changes when the same removal disposes the hint.
    let sender = tree.scoped_command_sender(panel)?;
    tree.set_pointer_handler(wrapper, move |event, _, _| match event.kind {
        PointerEventKind::Enter if event.buttons == 0 => {
            let _ = sender.update(panel, move |tree| {
                if focus_site(tree, target, tree.focused_node())? != FocusSite::Popup {
                    show(tree, target, marker)?;
                }
                Ok(())
            });
        }
        PointerEventKind::Leave | PointerEventKind::Cancel => {
            let _ = sender.set_visible(marker, false);
        }
        _ => {}
    })?;
    super::remove_with_target(tree, target, marker)?;
    observe_focus(tree, target, marker, panel)
}

// The target measures the grid track before the marker becomes visible.
// Absolute targets contribute no track size, so their intrinsic dimensions
// come from their committed border box when the hint opens.
fn show(tree: &mut UiTree, target: NodeId, marker: NodeId) -> Result<(), UiError> {
    if !tree.contains(target) {
        return Ok(());
    }
    let target_layout = &tree.style(target)?.layout;
    let mut style = tree.style(marker)?.clone();
    style.layout = target_layout.clone();
    if target_layout.position == Position::Absolute {
        let size = tree.bounds(target)?.size();
        if target_layout.width == Length::Auto {
            style.layout.width = Points(size.width());
        }
        if target_layout.height == Length::Auto {
            style.layout.height = Points(size.height());
        }
    }
    tree.set_style(marker, style)?;
    tree.set_visible(marker, true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusSite {
    Outside,
    Target,
    Popup,
}

fn observe_focus(
    tree: &UiTree,
    target: NodeId,
    marker: NodeId,
    panel: NodeId,
) -> Result<(), UiError> {
    let focused = tree.focused_signal()?;
    let sender = tree.scoped_command_sender(panel)?;
    let last = Rc::new(Cell::new(FocusSite::Outside));
    effect(move || {
        let next = focused.get()?;
        let last = Rc::clone(&last);
        sender
            .update(panel, move |tree| {
                let site = focus_site(tree, target, next)?;
                let previous = last.replace(site);
                if site == FocusSite::Popup || previous != site {
                    if site == FocusSite::Target && previous != FocusSite::Popup {
                        show(tree, target, marker)?;
                    } else {
                        tree.set_visible(marker, false)?;
                    }
                }
                Ok(())
            })
            .map_err(|error| ReactiveError::User(error.to_string()))
    })
    .map(|_| ())
    .map_err(|error| UiError::Reactive(error.to_string()))
}

fn focus_site(
    tree: &UiTree,
    target: NodeId,
    focused: Option<NodeId>,
) -> Result<FocusSite, UiError> {
    let Some(focused) = focused.filter(|id| tree.contains(*id)) else {
        return Ok(FocusSite::Outside);
    };
    let mut current = Some(focused);
    let mut popup = false;
    while let Some(id) = current {
        if id == target {
            return Ok(if popup {
                FocusSite::Popup
            } else if tree.interaction_state(focused)?.focused {
                FocusSite::Target
            } else {
                FocusSite::Outside
            });
        }
        popup |= tree.overlay(id)?.is_some();
        current = tree.parent(id)?;
    }
    Ok(FocusSite::Outside)
}
