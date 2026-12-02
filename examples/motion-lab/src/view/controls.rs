//! Action faces and passive keyboard hints on the retained motion stage.

use super::{Control, MUTED, REDUCE_CENTER, RUN_CENTER, placed, typeface};
use crate::app_error;
use oxiview_base::Point;
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiTree, View, node, text};
use oxiview_style::{
    Alignment, Edges, LayoutPatch, LayoutStyle, Length, Position, Style, StylePatch,
    linear::{LinearMetrics, TypeRole},
    motion::MotionSpec,
};
use oxiview_widgets::controls::{Button, keycap};
use oxiview_window::Error;
use std::{cell::Cell, rc::Rc};

pub(crate) struct LabControls {
    action: Rc<Cell<Option<Control>>>,
    playback_tint: NodeId,
    policy_tint: NodeId,
    policy_button: NodeId,
    policy_label: NodeId,
}

impl LabControls {
    pub(super) fn mount(tree: &mut UiTree, stage: NodeId) -> Result<Self, Error> {
        let action = Rc::new(Cell::new(None));
        let activate = |control| {
            let action = Rc::clone(&action);
            move || action.set(Some(control))
        };
        let label = typeface(TypeRole::LabelLg);
        let run =
            Button::default().primary_view("Run demos", label.clone(), activate(Control::Run));
        let policy =
            Button::default().view("Motion follows system", label, activate(Control::Reduce));
        let run_button = tree
            .mount(stage, run.style_patch(position(RUN_CENTER, 124.)))
            .map_err(app_error)?;
        let policy_button = tree
            .mount(stage, policy.style_patch(position(REDUCE_CENTER, 172.)))
            .map_err(app_error)?;
        let policy_label = *tree
            .children(policy_button)
            .map_err(app_error)?
            .first()
            .ok_or_else(|| app_error("Motion policy button has no label"))?;
        let playback_tint = tree
            .mount(run_button, tint("lab-playback-tint"))
            .map_err(app_error)?;
        let policy_tint = tree
            .mount(policy_button, tint("lab-policy-tint"))
            .map_err(app_error)?;
        Ok(Self {
            action,
            playback_tint,
            policy_tint,
            policy_button,
            policy_label,
        })
    }

    pub(crate) fn take_action(&self) -> Option<Control> {
        self.action.take()
    }

    pub(crate) fn tint_playback(
        &self,
        tree: &mut UiTree,
        alternate: bool,
        spec: MotionSpec,
    ) -> Result<(), Error> {
        tree.transition_style(
            self.playback_tint,
            tint_style(if alternate { 0.32 } else { 0. }),
            spec,
        )
        .map_err(app_error)?;
        Ok(())
    }

    pub(crate) fn tint_policy(
        &self,
        tree: &mut UiTree,
        explicit: bool,
        spec: MotionSpec,
    ) -> Result<(), Error> {
        tree.transition_style(
            self.policy_tint,
            tint_style(if explicit { 0.65 } else { 0. }),
            spec,
        )
        .map_err(app_error)?;
        Ok(())
    }

    pub(crate) fn label_policy(
        &self,
        tree: &mut UiTree,
        explicit: bool,
        reduced: bool,
    ) -> Result<(), Error> {
        let label = match (explicit, reduced) {
            (true, _) => "Reduce motion is on",
            (_, true) => "System reduces motion",
            _ => "Motion follows system",
        };
        tree.set_text(self.policy_label, label).map_err(app_error)?;
        tree.set_semantics(
            self.policy_button,
            Some(NodeSemantics::new(SemanticRole::Button, "Reduce motion").with_value(label)),
        )
        .map_err(app_error)
    }
}

fn position(center: Point, width: f64) -> StylePatch {
    let height = LinearMetrics::COMFORTABLE_CONTROL_MAX;
    StylePatch {
        // Keep the negative-z tint above this face and below its label.
        z_index: Some(Some(0)),
        layout: LayoutPatch {
            position: Some(Position::Absolute),
            inset: Some(Edges {
                left: Length::Points(center.x() - width / 2.),
                top: Length::Points(center.y() - height / 2.),
                ..Edges::all(Length::Auto)
            }),
            width: Some(Length::Points(width)),
            height: Some(Length::Points(height)),
            ..Default::default()
        },
        ..Default::default()
    }
}

// Animate opacity behind the label so the button keeps its themed press and focus states.
fn tint_style(opacity: f64) -> Style {
    Style {
        opacity,
        hit_test: false,
        z_index: Some(-1),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.)),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn tint(role: &str) -> View {
    node()
        .style(tint_style(0.))
        .child(node().theme_type(role).style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                flex_grow: Some(1.),
                ..Default::default()
            },
            ..Default::default()
        }))
}

pub(super) fn shortcuts() -> View {
    let mut layout = placed(0., 606., 900., 34.).layout;
    layout.align_items = Alignment::Center;
    layout.column_gap = Length::Points(24.);
    layout.padding.left = Length::Points(30.);
    layout.border_width.top = 1.;
    node()
        .theme_type("lab-footer")
        .style_patch(StylePatch {
            layout: layout.into(),
            hit_test: Some(false),
            ..Default::default()
        })
        .children([
            shortcut([keycap("Space")], "Run demos"),
            shortcut([keycap("←"), keycap("→")], "Retarget spring"),
            shortcut([keycap("R")], "Change motion setting"),
            shortcut([keycap("Esc")], "Close"),
        ])
}

fn shortcut(keys: impl IntoIterator<Item = View>, label: &str) -> View {
    node()
        .style(Style {
            hit_test: false,
            layout: LayoutStyle {
                align_items: Alignment::Center,
                column_gap: Length::Points(4.),
                ..Default::default()
            },
            ..Default::default()
        })
        .children(keys)
        .child(
            text(label, typeface(TypeRole::CaptionXs))
                .theme_type(MUTED)
                .style(Style {
                    hit_test: false,
                    ..Default::default()
                }),
        )
}
