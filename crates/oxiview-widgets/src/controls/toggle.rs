//! Retained toggle behavior and two-way reactive state bindings.

use super::checked::{CheckedControl, bind_checked, flip_signal};
use super::theme::ensure_theme;
use super::{Handle, face, label, px, reactive_ui_error, ui_reactive_error};
use oxiview_base::{Affine, BezierPath, PathCommand, Point};
use oxiview_core::{
    CheckedState, FocusPolicy, NodeId, SemanticRole, TextStyle, UiError, UiTree, View, node,
};
use oxiview_reactive::{Signal, effect};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    Edges, LayoutPatch, Length, Position, Style, StylePatch,
    linear::{LinearMetrics, TypeRole},
    motion::{Easing, MotionSpec},
};
use std::time::Duration;

const SWITCH_WIDTH: f64 = 30.;
const SWITCH_HEIGHT: f64 = 18.;
const KNOB_SIZE: f64 = 12.;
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
    control: CheckedControl,
    mark: Handle,
    detail: Handle,
    knob: Handle,
}

impl Toggle {
    /// Returns the identity recorded during mount.
    #[must_use]
    pub fn node(&self) -> Option<NodeId> {
        self.control.node()
    }

    /// Builds a controlled toggle. The callback receives the proposed new value.
    #[must_use = "mount the returned view to install the control"]
    pub fn view(
        &self,
        name: &str,
        typography: TextStyle,
        kind: ToggleKind,
        checked: bool,
        callback: impl FnMut(bool) + 'static,
    ) -> View {
        self.build(name, typography, kind, checked.into(), callback)
    }

    /// Builds a controlled tri-state checkbox. Activating a mixed mark proposes checked.
    #[must_use = "mount the returned view"]
    pub fn mixed_view(
        &self,
        name: &str,
        typography: TextStyle,
        state: CheckedState,
        mut callback: impl FnMut(CheckedState) + 'static,
    ) -> View {
        self.build(name, typography, ToggleKind::Checkbox, state, move |next| {
            callback(next.into());
        })
    }

    /// Binds a tri-state checkbox to a window-thread signal.
    #[must_use = "mount the returned view"]
    pub fn bound_mixed_view(
        &self,
        name: &str,
        typography: TextStyle,
        state: Signal<CheckedState>,
    ) -> View {
        let initial = oxiview_reactive::untrack(|| state.get()).unwrap_or(CheckedState::Unchecked);
        let view = self.mixed_view(name, typography, initial, move |_| {
            if let Ok(old) = oxiview_reactive::untrack(|| state.get()) {
                let _ = state.set_if_changed((!old.is_checked()).into());
            }
        });
        let toggle = self.clone();
        super::choice::bind_selection(view, state, move |tree, next| {
            toggle.set_checked_state(tree, next).map(|_| ())
        })
    }

    /// Updates a mounted checkbox, returning whether its checked state changed.
    ///
    /// # Errors
    /// Returns an error for a switch, a stale node, or an unavailable paint target.
    pub fn set_checked_state(
        &self,
        tree: &mut UiTree,
        state: CheckedState,
    ) -> Result<bool, UiError> {
        let Some(id) = self.node() else {
            return Ok(false);
        };
        let semantics = tree.semantics(id)?;
        if semantics.is_some_and(|sem| sem.role == SemanticRole::Switch) {
            return Err(UiError::View(
                "tri-state checkbox operation on a switch".into(),
            ));
        }
        if semantics.is_some_and(|sem| sem.checked == Some(state)) {
            return Ok(false);
        }
        self.set_checked(tree, ToggleKind::Checkbox, state)?;
        Ok(true)
    }

    fn build(
        &self,
        name: &str,
        typography: TextStyle,
        kind: ToggleKind,
        state: CheckedState,
        callback: impl FnMut(bool) + 'static,
    ) -> View {
        let checked = state != CheckedState::Unchecked;
        let (width, height, detail) = match kind {
            ToggleKind::Checkbox => (LinearMetrics::ICON_MD, LinearMetrics::ICON_MD, check(state)),
            ToggleKind::Switch => (SWITCH_WIDTH, SWITCH_HEIGHT, knob(checked, &self.knob)),
        };
        let label = label(name, typography, TypeRole::LabelLg, "toggle-label");
        let label = match kind {
            ToggleKind::Checkbox => label.center_single_line_ink(),
            ToggleKind::Switch => label,
        };
        let mark = self.mark.mount(
            node()
                .theme_type(kind.mark(checked))
                .style_patch(StylePatch {
                    hit_test: Some(false),
                    layout: LayoutPatch {
                        position: Some(Position::Relative),
                        width: Some(px(width)),
                        height: Some(px(height)),
                        border_width: Some(Edges::all(LinearMetrics::BORDER_WIDTH)),
                        flex_shrink: Some(0.),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(self.detail.mount(detail)),
        );
        let face = face(
            kind.face_type(),
            FocusPolicy::Tab,
            LinearMetrics::COMPACT_ROW_MIN,
            LinearMetrics::SPACE_2,
            0.,
        )
        .child(mark)
        .child(label);
        ensure_theme(
            self.control
                .mount(face, kind.semantic_role(), name, state, callback),
        )
    }

    /// Builds a two-way reactive toggle synchronized with `checked`.
    #[must_use = "mount the returned view to install the control"]
    pub fn bound_view(
        &self,
        name: &str,
        typography: TextStyle,
        kind: ToggleKind,
        checked: Signal<bool>,
    ) -> View {
        let toggle = self.clone();
        bind_checked(
            checked,
            |initial| self.view(name, typography, kind, initial, flip_signal(checked)),
            move |tree, next| toggle.set_checked(tree, kind, next),
        )
    }

    /// Binds availability to a reactive signal within the mounted node's scope.
    #[must_use = "mount the returned view to install the control"]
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
    /// A mixed checkbox draws a horizontal mark and proposes `true` on activation.
    ///
    /// # Errors
    /// Returns an error for a mixed switch or if a mounted node cannot be updated.
    pub fn set_checked(
        &self,
        tree: &mut UiTree,
        kind: ToggleKind,
        checked: impl Into<CheckedState>,
    ) -> Result<(), UiError> {
        let state = checked.into();
        if kind == ToggleKind::Switch && state == CheckedState::Mixed {
            return Err(UiError::View(
                "a switch requires a binary checked state".into(),
            ));
        }
        self.control.set_checked(tree, state, |tree, _| {
            if let (Some(mark), Some(detail)) = (self.mark.node(), self.detail.node()) {
                let active = state != CheckedState::Unchecked;
                tree.set_theme_type(mark, kind.mark(active))?;
                match kind {
                    ToggleKind::Checkbox => {
                        paint_check(tree, detail, state)?;
                        tree.set_composite(detail, Affine::IDENTITY, f64::from(active))?;
                    }
                    ToggleKind::Switch => {
                        if let Some(knob) = self.knob.node() {
                            tree.set_theme_type(knob, knob_type(active))?;
                        }
                        move_knob(tree, detail, active)?;
                    }
                }
            }
            Ok(())
        })
    }

    /// Updates availability and lets the tree recover focus if needed.
    ///
    /// # Errors
    /// Returns the tree error if the mounted control cannot be updated.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        self.control.set_enabled(tree, enabled)
    }
}

fn check(state: CheckedState) -> View {
    node()
        .style_patch(StylePatch {
            hit_test: Some(false),
            opacity: Some(f64::from(state != CheckedState::Unchecked)),
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                height: Some(Length::Percent(1.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_setup(move |tree, id| paint_check(tree, id, state))
}

fn paint_check(tree: &mut UiTree, id: NodeId, state: CheckedState) -> Result<(), UiError> {
    let path = if state == CheckedState::Mixed {
        BezierPath::new(vec![
            PathCommand::MoveTo(Point::new(3., 7.)),
            PathCommand::LineTo(Point::new(11., 7.)),
        ])
    } else {
        check_path()
    }
    .map_err(|err| UiError::View(err.to_string()))?;
    let ink = tree.linear_palette().on_accent;
    tree.set_content(
        id,
        vec![Primitive::StrokePath(
            path,
            StrokeStyle::round(1.65),
            Brush::Solid(ink),
        )],
    )
}

fn check_path() -> Result<BezierPath, oxiview_base::Error> {
    use PathCommand::{LineTo, MoveTo};
    // The design coordinates use a 16-unit viewBox inside the 14-point content box.
    let p = |x, y| Point::new(x * 14. / 16., y * 14. / 16.);
    BezierPath::new(vec![
        MoveTo(p(3.3, 8.4)),
        LineTo(p(6.5, 11.5)),
        LineTo(p(12.7, 4.6)),
    ])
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

fn move_knob(tree: &mut UiTree, id: NodeId, checked: bool) -> Result<(), UiError> {
    let mut target = tree.style(id)?.clone();
    target.transform = knob_transform(checked);
    if !tree.reduced_motion() {
        tree.transition_style(
            id,
            target,
            MotionSpec::Timed {
                duration: Duration::from_millis(180),
                easing: Easing::EaseOut,
            },
        )?;
    } else {
        tree.set_style(id, target)?;
    }
    Ok(())
}

fn knob(checked: bool, paint: &Handle) -> View {
    let inset = KNOB_INSET - LinearMetrics::BORDER_WIDTH;
    // The moving node owns only geometry so a local transition never pins the themed paint.
    node()
        .style(Style {
            transform: knob_transform(checked),
            hit_test: false,
            ..Default::default()
        })
        .style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(KNOB_SIZE)),
                height: Some(px(KNOB_SIZE)),
                inset: Some(Edges {
                    left: px(inset),
                    top: px(inset),
                    ..Edges::all(Length::Auto)
                }),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            paint.mount(
                node()
                    .theme_type(knob_type(checked))
                    .style_patch(StylePatch {
                        hit_test: Some(false),
                        layout: LayoutPatch {
                            width: Some(Length::Percent(1.)),
                            height: Some(Length::Percent(1.)),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            ),
        )
}
