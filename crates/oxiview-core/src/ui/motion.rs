//! Window-thread motion sampling and application to retained nodes.

mod driver;
mod flip;
mod flip_sample;
mod interpolation;
mod repeating;
mod transition;

pub use driver::AnimationStatus;
pub(super) use flip_sample::inverse_box;
pub(super) use transition::validate_transition_spec;
use transition::{Transition, TransitionKind};

use super::{
    NodeId, UiError, UiTree, composition::CompositeStyle, editable::EditorAppearance,
    text::TextAppearance, theme::PositionedFocusRing,
};
use oxiview_platform::WindowEvent;
use oxiview_style::{
    Style,
    linear::LinearMetrics,
    motion::{Easing, MotionSpec},
};
use oxiview_window::FrameDemand;
use std::{collections::HashMap, time::Duration};

const STATE_TRANSITION: MotionSpec = MotionSpec::Timed {
    duration: Duration::from_millis(160),
    easing: Easing::EaseOut,
};
const LINEAR_STATE_TRANSITION: MotionSpec = MotionSpec::Timed {
    duration: LinearMetrics::STATE_CHANGE,
    easing: Easing::EaseOut,
};

/// Selects how a retained window handles reduced motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReducedMotionPolicy {
    /// Follow the current platform preference. An unavailable preference allows motion.
    #[default]
    System,
    /// Reduce motion regardless of the platform preference.
    Always,
}

#[derive(Default)]
pub(super) struct StyleMotion {
    policy: ReducedMotionPolicy,
    state_transitions_disabled: bool,
    prediction: Option<Duration>,
    event_time: Option<Duration>,
    transitions: HashMap<NodeId, Transition>,
    repeating: HashMap<NodeId, repeating::RepeatingRotation>,
    drivers: HashMap<NodeId, driver::AnimationDriver>,
    layout: flip::LayoutMotion,
}

impl StyleMotion {
    pub(super) fn new(state_transitions_enabled: bool) -> Self {
        Self {
            state_transitions_disabled: !state_transitions_enabled,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct StyleTarget {
    pub(super) style: Style,
    pub(super) text: Option<TextAppearance>,
    pub(super) editor: Option<EditorAppearance>,
    pub(super) ring: Option<PositionedFocusRing>,
}

impl StyleTarget {
    fn composite(&self) -> CompositeStyle {
        CompositeStyle::from(&self.style)
    }

    fn matches_non_composite(&self, other: &Self) -> bool {
        let Style {
            layout,
            background,
            background_gradient,
            blur,
            backdrop_blur,
            backdrop_quality,
            blend_mode,
            box_shadow,
            border_color,
            border_gradient,
            border_radii,
            transform: _,
            scale: _,
            transform_origin,
            opacity: _,
            z_index,
            overflow,
            hit_test,
            cursor,
            stationary_hover_updates,
        } = &self.style;
        let style = &other.style;
        *layout == style.layout
            && *background == style.background
            && *background_gradient == style.background_gradient
            && *blur == style.blur
            && *backdrop_blur == style.backdrop_blur
            && *backdrop_quality == style.backdrop_quality
            && *blend_mode == style.blend_mode
            && *box_shadow == style.box_shadow
            && *border_color == style.border_color
            && *border_gradient == style.border_gradient
            && *border_radii == style.border_radii
            && *transform_origin == style.transform_origin
            && *z_index == style.z_index
            && *overflow == style.overflow
            && *hit_test == style.hit_test
            && *cursor == style.cursor
            && *stationary_hover_updates == style.stationary_hover_updates
            && self.text == other.text
            && self.editor == other.editor
            && self.ring == other.ring
    }
}

#[derive(Clone, Copy)]
pub(super) enum StyleChange {
    Immediate,
    ThemeRevision,
    StateVariant(Option<MotionSpec>),
    LinearStateVariant(Option<MotionSpec>),
    Explicit(MotionSpec),
}

impl StyleChange {
    pub(super) fn for_state(declaration: Option<Option<MotionSpec>>, linear: bool) -> Self {
        match declaration {
            Some(None) => Self::Immediate,
            _ if linear => Self::LinearStateVariant(declaration.flatten()),
            _ => Self::StateVariant(declaration.flatten()),
        }
    }

    fn steps_layout(self) -> bool {
        matches!(self, Self::LinearStateVariant(_))
    }

    fn declared_spec(self) -> Option<MotionSpec> {
        match self {
            Self::StateVariant(spec) | Self::LinearStateVariant(spec) => spec,
            _ => None,
        }
    }

    fn is_state_variant(self) -> bool {
        matches!(self, Self::StateVariant(_) | Self::LinearStateVariant(_))
    }

    fn retimes(self, previous: Self) -> bool {
        self.is_state_variant() && self.declared_spec() != previous.declared_spec()
    }
}

impl UiTree {
    /// Returns the policy used for framework motion in this tree.
    pub fn reduced_motion_policy(&self) -> ReducedMotionPolicy {
        self.visual.style_motion.policy
    }

    /// Whether framework motion is currently reduced in this window.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion_policy() == ReducedMotionPolicy::Always
            || self.visual.theme.system_reduced_motion()
    }

    /// Changes this window's policy. Enabling reduced motion commits active targets immediately.
    pub fn set_reduced_motion_policy(
        &mut self,
        policy: ReducedMotionPolicy,
    ) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.visual.style_motion.policy = policy;
        self.apply_reduced_motion()
    }

    /// Whether automatic interaction-state and layout transitions are enabled for the whole tree.
    pub fn state_transitions_enabled(&self) -> bool {
        !self.visual.style_motion.state_transitions_disabled
    }

    /// Enables or disables automatic interaction-state and layout transitions for the whole tree.
    /// Disabling them immediately commits their active targets.
    pub fn set_state_transitions_enabled(&mut self, enabled: bool) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.visual.style_motion.state_transitions_disabled = !enabled;
        if enabled {
            Ok(false)
        } else {
            let layout_changed = self.settle_layout_motion()?;
            Ok(self.finish_style_transitions(|_, _, transition| {
                Ok(transition.change.is_state_variant())
            })? || layout_changed)
        }
    }

    /// Transitions to a complete local style, keeping the usual theme and variant precedence.
    /// Compatible properties animate independently. Discrete properties take effect immediately.
    /// When only transform or opacity changes, the compositor samples those properties while
    /// `style` reads the resolved target.
    /// A new transition outside timed input starts at the next predicted presentation.
    /// Returns whether drawing changed or a transition was started.
    pub fn transition_style(
        &mut self,
        id: NodeId,
        style: Style,
        spec: MotionSpec,
    ) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        let mut handler = |_: &super::UiPointerEvent, _: &Self, _: &mut super::UiCommands| {};
        let mut work = super::commands::Work::default();
        let changed = self.transition_local_style(id, style, spec, &mut handler, &mut work)?;
        self.settle_interaction_styles(&mut handler, &mut work)?;
        self.publish_pointer_cursor();
        Ok(changed)
    }

    /// Returns the current paint and frame-clock demand to publish to the scheduler.
    pub fn frame_demand(&self) -> FrameDemand {
        if self.arena.closed || self.arena.closing {
            return FrameDemand::default();
        }
        FrameDemand {
            needs_paint: self.visual.paint_dirty,
            style_animation: self.style_animation_active(),
            scroll_animation: self.scroll_animation_active(),
        }
    }

    /// Samples style transitions, layout motion and repeating rotations at a predicted presentation time.
    /// Frame and nonzero resize dispatch and window-scoped paint sample automatically.
    /// Standalone frame paths can call this before layout and paint. Older predictions are ignored.
    pub fn advance_style_transitions(&mut self, at: Duration) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        if self
            .visual
            .style_motion
            .prediction
            .is_some_and(|previous| at < previous)
        {
            return Ok(false);
        }
        let transitioned = self.visual.style_motion.prediction != Some(at)
            && !self.visual.style_motion.transitions.is_empty()
            && self.sample_style_transitions(at)?;
        let rotated = self.advance_repeating_rotations(at)?;
        let layout_changed = self.advance_layout_motion(at)?;
        let driven = self.advance_animation_drivers(at)?;
        self.visual.style_motion.prediction = Some(at);
        Ok(transitioned || rotated || layout_changed || driven)
    }

    fn sample_style_transitions(&mut self, at: Duration) -> Result<bool, UiError> {
        let mut transitions = std::mem::take(&mut self.visual.style_motion.transitions);
        let mut changed = false;
        let result = (|| {
            for (&id, transition) in &mut transitions {
                if self.suppressed(id)? {
                    changed |= transition.settle(self, id)?;
                } else {
                    changed |= transition.advance(self, id, at)?;
                }
            }
            Ok(changed)
        })();
        transitions.retain(|_, transition| transition.has_channels());
        self.visual.style_motion.transitions = transitions;
        self.publish_style_demand();
        result
    }

    pub(super) fn observe_style_event(&mut self, event: &WindowEvent) -> Result<(), UiError> {
        self.visual.style_motion.event_time = match event {
            WindowEvent::PointerMoved { timestamp, .. }
            | WindowEvent::PointerButton { timestamp, .. }
            | WindowEvent::PointerLeft { timestamp }
            | WindowEvent::Wheel { timestamp, .. }
            | WindowEvent::Scroll { timestamp, .. }
            | WindowEvent::ActivationChanged { timestamp, .. }
            | WindowEvent::VisibilityChanged { timestamp, .. }
            | WindowEvent::PointerInterrupted { timestamp }
            | WindowEvent::Key { timestamp, .. } => Some(*timestamp),
            WindowEvent::TextInput(input) => Some(input.timestamp),
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => {
                self.advance_style_transitions(*predicted_presentation_timestamp)?;
                Some(*predicted_presentation_timestamp)
            }
            WindowEvent::Resized {
                physical_size,
                predicted_presentation_timestamp,
                ..
            } if physical_size.width > 0 && physical_size.height > 0 => {
                self.advance_style_transitions(*predicted_presentation_timestamp)?;
                Some(*predicted_presentation_timestamp)
            }
            _ => None,
        };
        Ok(())
    }

    pub(super) fn clear_style_event(&mut self) {
        self.visual.style_motion.event_time = None;
    }

    pub(super) fn style_transition_target(&self, id: NodeId) -> Option<&Style> {
        self.visual
            .style_motion
            .transitions
            .get(&id)
            .map(|transition| &transition.target.style)
    }

    #[inline]
    pub(super) fn cancel_style_transition(&mut self, id: NodeId) -> Result<bool, UiError> {
        if self.visual.style_motion.transitions.is_empty() {
            return Ok(false);
        }
        self.cancel_active_style_transition(id)
    }

    #[inline(never)]
    fn cancel_active_style_transition(&mut self, id: NodeId) -> Result<bool, UiError> {
        let Some(transition) = self.visual.style_motion.transitions.remove(&id) else {
            return Ok(false);
        };
        self.publish_style_demand();
        if matches!(transition.kind, TransitionKind::Composite { .. }) {
            return self.set_style_composite_sample(id, None);
        }
        Ok(false)
    }

    pub(super) fn clear_style_transitions(&mut self) {
        self.visual.style_motion.transitions.clear();
        self.visual.style_motion.layout = flip::LayoutMotion::default();
        self.publish_style_demand();
    }

    fn publish_style_demand(&self) {
        self.visual
            .frame_clock
            .update(|demand| demand.style_animation = self.style_animation_active());
    }

    pub(super) fn has_active_style_transition(&self, id: NodeId) -> bool {
        self.visual.style_motion.transitions.contains_key(&id)
    }

    fn style_animation_active(&self) -> bool {
        !self.visual.style_motion.transitions.is_empty()
            || self.visual.style_motion.layout.active()
            || self.repeating_rotation_active()
            || self.animation_driver_active()
    }

    pub(super) fn finish_invisible_style_transitions(&mut self) -> Result<bool, UiError> {
        let changed = if self.interaction.state.visible {
            self.prepare_layout_motion()?;
            self.capture_hidden_layout_motion()?
        } else {
            self.settle_layout_motion()?
        };
        Ok(self.finish_style_transitions(|tree, id, _| {
            Ok(!tree.interaction.state.visible || tree.suppressed(id)?)
        })? || changed)
    }

    pub(super) fn apply_reduced_motion(&mut self) -> Result<bool, UiError> {
        let reduced = self.reduced_motion();
        self.set_scroll_reduced_motion(reduced);
        let rotation_changed = self.refresh_repeating_rotations()?;
        let transition_changed = reduced && self.finish_style_transitions(|_, _, _| Ok(true))?;
        let layout_changed = reduced && self.settle_layout_motion()?;
        Ok(rotation_changed || transition_changed || layout_changed)
    }

    pub(super) fn change_style_target(
        &mut self,
        id: NodeId,
        target: StyleTarget,
        change: StyleChange,
    ) -> Result<bool, UiError> {
        let change = if change.is_state_variant() && !self.state_transitions_enabled() {
            StyleChange::Immediate
        } else {
            change
        };
        let old = self.visual.style_motion.transitions.get(&id);
        // A Linear state change must settle layout channels even when their targets match.
        if !matches!(change, StyleChange::Immediate)
            && old.is_some_and(|transition| {
                transition.target == target
                    && (transition.change.steps_layout() || !change.steps_layout())
                    && !change.retimes(transition.change)
            })
        {
            return Ok(false);
        }

        let spec = match change {
            StyleChange::StateVariant(spec) => Some(spec.unwrap_or(STATE_TRANSITION)),
            StyleChange::LinearStateVariant(spec) => Some(spec.unwrap_or(LINEAR_STATE_TRANSITION)),
            StyleChange::Explicit(spec) => Some(spec),
            _ => None,
        };
        if let Some(spec) =
            spec.filter(|_| !self.reduced_motion() && self.interaction.state.visible)
            && target.style.layout.display != oxiview_style::Display::None
            && !self.suppressed(id)?
        {
            let mut from = self.current_style_target(id)?;
            if let Some(Transition {
                kind: TransitionKind::Composite { current },
                ..
            }) = old
            {
                from.style.transform = current.transform;
                from.style.scale = current.scale;
                from.style.opacity = current.opacity;
            }
            if old.is_none() && from == target {
                return Ok(false);
            }
            let (initial, transition) = self.prepare_transition(from, target, spec, old, change)?;
            let active = transition.has_channels();
            let changed = if let TransitionKind::Composite { current } = transition.kind
                && active
            {
                // Keep the initial sample effective while storing the resolved target.
                let changed = self.set_style_composite_sample(id, Some(current))?;
                self.apply_style(id, transition.target.style.clone())? || changed
            } else {
                let changed = self.apply_style_target(id, initial)?;
                self.cancel_style_transition(id)? || changed
            };
            if active {
                self.visual.style_motion.transitions.insert(id, transition);
                self.publish_style_demand();
            }
            return Ok(changed || active);
        }
        let changed = self.apply_style_target(id, target)?;
        Ok(self.cancel_style_transition(id)? || changed)
    }

    fn finish_style_transitions(
        &mut self,
        finish: impl Fn(&Self, NodeId, &Transition) -> Result<bool, UiError>,
    ) -> Result<bool, UiError> {
        let mut changed = false;
        let mut transitions = std::mem::take(&mut self.visual.style_motion.transitions);
        let result = (|| {
            let mut finished = Vec::new();
            for (&id, transition) in &transitions {
                if finish(self, id, transition)? {
                    finished.push(id);
                }
            }
            for id in finished {
                if let Some(transition) = transitions.get(&id) {
                    changed |= transition.finish(self, id)?;
                    transitions.remove(&id);
                }
            }
            Ok(changed)
        })();
        self.visual.style_motion.transitions = transitions;
        self.publish_style_demand();
        result
    }

    fn ensure_motion_open(&self) -> Result<(), UiError> {
        if self.arena.closed || self.arena.closing {
            return Err(UiError::Closed);
        }
        Ok(())
    }
}
