//! Sampling and lifetime management for repeating node motion.

use super::{Duration, NodeId, UiError, UiTree};
use crate::ui::{UiCommandSender, UiCommands, commands::Command};
use oxiview_base::{Affine, Point};
use std::f64::consts::TAU;

pub(super) struct RepeatingRotation {
    center: Point,
    period: Duration,
    active: bool,
    origin: Option<Duration>,
}

impl RepeatingRotation {
    fn sample(&mut self, at: Duration) -> Affine {
        let origin = *self.origin.get_or_insert(at);
        let period = self.period.as_nanos();
        // Reduce the integer duration before converting to a floating-point phase.
        let phase = at.saturating_sub(origin).as_nanos() % period;
        if phase == 0 {
            return Affine::IDENTITY;
        }
        let (sin, cos) = (TAU * (phase as f64 / period as f64)).sin_cos();
        let x = self.center.x();
        let y = self.center.y();
        Affine::new([
            cos,
            sin,
            -sin,
            cos,
            (1.0 - cos) * x + sin * y,
            (1.0 - cos) * y - sin * x,
        ])
    }
}

impl UiTree {
    /// Registers one full presentation rotation per period around a node-local logical center.
    ///
    /// The center must be finite and the period nonzero. The rotation composes in local space
    /// before the node's other transform. It starts at angle zero on the next predicted frame
    /// and resets to that angle while suppressed, hidden, or under reduced motion.
    /// Returns whether the registration changed.
    pub fn set_repeating_rotation(
        &mut self,
        id: NodeId,
        center: oxiview_base::Point,
        period: Duration,
    ) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        if !center.x().is_finite() || !center.y().is_finite() || period.is_zero() {
            return Err(UiError::Style(
                "repeating rotation requires a finite center and a nonzero period".into(),
            ));
        }
        if self
            .visual
            .style_motion
            .repeating
            .get(&id)
            .is_some_and(|rotation| rotation.center == center && rotation.period == period)
        {
            return Ok(false);
        }
        let active = self.repeating_rotations_allowed() && !self.suppressed(id)?;
        self.set_repeating_transform(id, active.then_some(Affine::IDENTITY))?;
        self.visual.style_motion.repeating.insert(
            id,
            RepeatingRotation {
                center,
                period,
                active,
                origin: None,
            },
        );
        self.publish_style_demand();
        Ok(true)
    }

    /// Clears this node's repeating rotation and returns whether one was registered.
    pub fn clear_repeating_rotation(&mut self, id: NodeId) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        let registered = self.visual.style_motion.repeating.remove(&id).is_some();
        if registered {
            self.set_repeating_transform(id, None)?;
            self.publish_style_demand();
        }
        Ok(registered)
    }

    pub(super) fn repeating_rotation_active(&self) -> bool {
        self.visual
            .style_motion
            .repeating
            .values()
            .any(|rotation| rotation.active)
    }

    fn repeating_rotations_allowed(&self) -> bool {
        !self.arena.closing && self.interaction.state.visible && !self.reduced_motion()
    }

    pub(in crate::ui) fn refresh_repeating_rotations(&mut self) -> Result<bool, UiError> {
        if self.visual.style_motion.repeating.is_empty() {
            return Ok(false);
        }
        let allowed = self.repeating_rotations_allowed();
        let mut rotations = std::mem::take(&mut self.visual.style_motion.repeating);
        let result = rotations
            .iter_mut()
            .try_fold(false, |changed, (&id, rotation)| {
                let active = allowed && !self.suppressed(id)?;
                if rotation.active == active {
                    return Ok(changed);
                }
                let updated =
                    self.set_repeating_transform(id, active.then_some(Affine::IDENTITY))?;
                rotation.active = active;
                rotation.origin = None;
                Ok(changed || updated)
            });
        self.visual.style_motion.repeating = rotations;
        self.publish_style_demand();
        result
    }

    pub(super) fn advance_repeating_rotations(&mut self, at: Duration) -> Result<bool, UiError> {
        if !self.repeating_rotation_active() {
            return Ok(false);
        }
        let already_sampled = self.visual.style_motion.prediction == Some(at);
        let mut rotations = std::mem::take(&mut self.visual.style_motion.repeating);
        let result = rotations
            .iter_mut()
            .try_fold(false, |changed, (&id, rotation)| {
                if !rotation.active || (already_sampled && rotation.origin.is_some()) {
                    return Ok(changed);
                }
                Ok(self.set_repeating_transform(id, Some(rotation.sample(at)))? || changed)
            });
        self.visual.style_motion.repeating = rotations;
        result
    }

    pub(in crate::ui) fn forget_repeating_rotation(&mut self, id: NodeId) {
        if self.visual.style_motion.repeating.remove(&id).is_some() {
            self.publish_style_demand();
        }
    }

    pub(in crate::ui) fn forget_repeating_rotations(&mut self) {
        self.visual.style_motion.repeating.clear();
        self.publish_style_demand();
    }
}

impl UiCommands {
    /// Queues registration of a repeating presentation rotation around `center`.
    pub fn set_repeating_rotation(&mut self, id: NodeId, center: Point, period: Duration) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_repeating_rotation(id, center, period).map(|_| ())),
        ));
    }

    /// Queues clearing of a repeating presentation rotation.
    pub fn clear_repeating_rotation(&mut self, id: NodeId) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.clear_repeating_rotation(id).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues registration of a repeating presentation rotation around `center`.
    pub fn set_repeating_rotation(
        &self,
        node: NodeId,
        center: Point,
        period: Duration,
    ) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| {
                tree.set_repeating_rotation(node, center, period)
                    .map(|_| ())
            }),
        )
    }

    /// Queues clearing of a repeating presentation rotation.
    pub fn clear_repeating_rotation(&self, node: NodeId) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.clear_repeating_rotation(node).map(|_| ())),
        )
    }
}
