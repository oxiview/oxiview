//! Retained toggle behavior and two-way reactive state bindings.

use super::theme::ensure_theme;
use super::{
    Handle, activating, face, label, px, reactive_ui_error, ui_reactive_error, update_semantics,
};
use oxiview_base::Affine;
use oxiview_core::{
    CheckedState, FocusPolicy, NodeId, NodeSemantics, SemanticRole, TextStyle, UiError, UiTree,
    View, node,
};
use oxiview_reactive::{Signal, effect, untrack};
use oxiview_style::{
    Edges, LayoutPatch, Length, Position, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use std::{cell::Cell, rc::Rc};

const SWITCH_WIDTH: f64 = 28.;
const SWITCH_HEIGHT: f64 = 16.;
const KNOB_SIZE: f64 = 10.;
const KNOB_INSET: f64 = 3.;
const KNOB_TRAVEL: f64 = SWITCH_WIDTH - KNOB_SIZE - 2. * KNOB_INSET;

/// Shape and semantic role of a two-state control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind {
    /// A discrete checkbox.
    Checkbox,
    /// A switch with an on and off position.
    Switch,
}

impl ToggleKind {
    fn face_type(self) -> &'static str {
        match self {
            Self::Checkbox => "checkbox",
            Self::Switch => "switch",
        }
    }

    fn semantic_role(self) -> SemanticRole {
        match self {
            Self::Checkbox => SemanticRole::Checkbox,
            Self::Switch => SemanticRole::Switch,
        }
    }

    fn mark(self, checked: bool) -> &'static str {
        match (self, checked) {
            (Self::Checkbox, false) => "checkbox-mark",
            (Self::Checkbox, true) => "checkbox-mark-selected",
            (Self::Switch, false) => "switch-track",
            (Self::Switch, true) => "switch-track-selected",
        }
    }
}

/// Window-thread handle for a checkbox or switch.
#[derive(Clone, Default)]
pub struct Toggle {
    face: Handle,
    mark: Handle,
    detail: Handle,
    checked: Rc<Cell<bool>>,
}

impl Toggle {
    /// Returns the identity recorded during mount.
    pub fn node(&self) -> Option<NodeId> {
        self.face.node()
    }

    /// Builds a controlled toggle. The callback receives the proposed new value.
    pub fn view(
        &self,
        name: &str,
        typography: TextStyle,
        kind: ToggleKind,
        checked: bool,
        mut callback: impl FnMut(bool) + 'static,
    ) -> View {
        self.checked.set(checked);
        let current = self.checked.clone();
        let setup_current = self.checked.clone();
        let (width, height, detail) = match kind {
            ToggleKind::Checkbox => (
                LinearMetrics::ICON_SM,
                LinearMetrics::ICON_SM,
                check(checked),
            ),
            ToggleKind::Switch => (SWITCH_WIDTH, SWITCH_HEIGHT, knob(checked)),
        };
        let label = label(name, typography, TypeRole::LabelLg, "toggle-label");
        let label = match kind {
            ToggleKind::Checkbox => label.center_single_line_ink(),
            ToggleKind::Switch => label,
        };
        ensure_theme(
            self.face.mount(
                activating(
                    face(
                        kind.face_type(),
                        FocusPolicy::Tab,
                        LinearMetrics::COMPACT_ROW_MIN,
                        LinearMetrics::SPACE_2,
                        0.,
                    ),
                    name,
                    move || callback(!current.get()),
                )
                .semantics(
                    NodeSemantics::new(kind.semantic_role(), name)
                        .with_checked(CheckedState::from(checked)),
                )
                .child(
                    self.mark.mount(
                        node()
                            .theme_type(kind.mark(checked))
                            .style_patch(StylePatch {
                                hit_test: Some(false),
                                layout: LayoutPatch {
                                    position: Some(Position::Relative),
                                    width: Some(px(width)),
                                    height: Some(px(height)),
                                    border_width: Some(LinearMetrics::BORDER_WIDTH),
                                    flex_shrink: Some(0.),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .child(self.detail.mount(detail)),
                    ),
                )
                .child(label)
                .on_setup(move |_, _| {
                    setup_current.set(checked);
                    Ok(())
                }),
            ),
        )
    }

    /// Builds a two-way reactive toggle synchronized with `checked`.
    pub fn bound_view(
        &self,
        name: &str,
        typography: TextStyle,
        kind: ToggleKind,
        checked: Signal<bool>,
    ) -> View {
        let initial = untrack(|| checked.get()).unwrap_or(false);
        let toggle = self.clone();
        self.view(name, typography, kind, initial, move |_| {
            if let Ok(cur) = untrack(|| checked.get()) {
                let _ = checked.set_if_changed(!cur);
            }
        })
        .on_binding(move |id, sender| {
            effect(move || {
                let next = checked.get()?;
                let toggle = toggle.clone();
                sender
                    .update(id, move |tree| toggle.set_checked(tree, kind, next))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Binds availability to a reactive signal within the mounted node's scope.
    pub fn bind_enabled(&self, view: View, enabled: Signal<bool>) -> View {
        let toggle = self.clone();
        view.on_binding(move |id, sender| {
            effect(move || {
                let is_enabled = enabled.get()?;
                let toggle = toggle.clone();
                sender
                    .update(id, move |tree| toggle.set_enabled(tree, is_enabled))
                    .map_err(reactive_ui_error)
            })
            .map(|_| ())
            .map_err(ui_reactive_error)
        })
    }

    /// Updates the value, mark and semantic checked state without replacing the View.
    pub fn set_checked(
        &self,
        tree: &mut UiTree,
        kind: ToggleKind,
        checked: bool,
    ) -> Result<(), UiError> {
        if self.checked.get() == checked {
            return Ok(());
        }
        if let (Some(face), Some(mark), Some(detail)) =
            (self.node(), self.mark.node(), self.detail.node())
        {
            tree.set_theme_type(mark, kind.mark(checked))?;
            match kind {
                ToggleKind::Checkbox => {
                    tree.set_composite(detail, Affine::IDENTITY, f64::from(checked))?;
                }
                ToggleKind::Switch => {
                    tree.set_theme_type(detail, knob_type(checked))?;
                    tree.set_composite(detail, knob_transform(checked), 1.)?;
                }
            }
            update_semantics(tree, face, |sem| {
                sem.checked = Some(CheckedState::from(checked));
            })?;
        }
        self.checked.set(checked);
        Ok(())
    }

    /// Updates availability and lets the tree recover focus if needed.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }
}

fn check(checked: bool) -> View {
    // The mark's padding box starts one point inside its outline.
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            opacity: Some(f64::from(checked)),
            layout: LayoutPatch {
                position: Some(Position::Relative),
                width: Some(Length::Percent(1.)),
                height: Some(Length::Percent(1.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(check_stroke(2., 5.7, 3.6, 45_f64.to_radians()))
        .child(check_stroke(3.6, 8.2, 7.0, -45_f64.to_radians()))
}

fn check_stroke(x: f64, y: f64, length: f64, angle: f64) -> View {
    let (sin, cos) = angle.sin_cos();
    node().theme_type("checkbox-check").style_patch(StylePatch {
        hit_test: Some(false),
        transform: Some(Affine::new([cos, sin, -sin, cos, 0., 0.])),
        layout: decoration(x, y, length, LinearMetrics::ICON_STROKE),
        ..Default::default()
    })
}

fn knob_type(checked: bool) -> &'static str {
    if checked {
        "switch-knob-selected"
    } else {
        "switch-knob"
    }
}

fn knob_transform(checked: bool) -> Affine {
    Affine::new([1., 0., 0., 1., if checked { KNOB_TRAVEL } else { 0. }, 0.])
}

fn knob(checked: bool) -> View {
    let inset = KNOB_INSET - LinearMetrics::BORDER_WIDTH;
    node()
        .theme_type(knob_type(checked))
        .style_patch(StylePatch {
            hit_test: Some(false),
            transform: Some(knob_transform(checked)),
            layout: decoration(inset, inset, KNOB_SIZE, KNOB_SIZE),
            ..Default::default()
        })
}

fn decoration(left: f64, top: f64, width: f64, height: f64) -> LayoutPatch {
    LayoutPatch {
        position: Some(Position::Absolute),
        width: Some(px(width)),
        height: Some(px(height)),
        inset: Some(Edges {
            left: px(left),
            top: px(top),
            ..Edges::all(Length::Auto)
        }),
        ..Default::default()
    }
}
