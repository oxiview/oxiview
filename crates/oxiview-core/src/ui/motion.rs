use super::{
    NodeId, UiError, UiTree, composition::Composite, editable::EditorAppearance,
    text::TextAppearance, theme::PositionedFocusRing,
};
use oxiview_base::{Affine, Color, CornerRadii};
use oxiview_platform::WindowEvent;
use oxiview_style::{
    Edges, FocusRing, Length, Style, TrackBreadth, TrackSize,
    linear::LinearMetrics,
    motion::{Easing, Motion, MotionSpec},
};
use oxiview_window::FrameDemand;
use std::{collections::HashMap, time::Duration};

mod repeating;

const LIMIT: f64 = f32::MAX as f64;
const POSITIVE: f64 = f32::from_bits(1) as f64;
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
    fn composite(&self) -> Composite {
        Composite {
            transform: self.style.transform,
            opacity: self.style.opacity,
        }
    }

    fn matches_non_composite(&self, other: &Self) -> bool {
        let Style {
            layout,
            background,
            border_color,
            border_radii,
            transform: _,
            opacity: _,
            z_index,
            overflow,
            hit_test,
            stationary_hover_updates,
        } = &self.style;
        let style = &other.style;
        *layout == style.layout
            && *background == style.background
            && *border_color == style.border_color
            && *border_radii == style.border_radii
            && *z_index == style.z_index
            && *overflow == style.overflow
            && *hit_test == style.hit_test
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
    StateVariant,
    LinearStateVariant,
    Explicit(MotionSpec),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Property(&'static str, usize, usize);

impl Property {
    fn is_composite(&self) -> bool {
        matches!(self.0, "transform" | "opacity")
    }
}

#[derive(Clone)]
struct Channel {
    motion: Motion,
    origin: Option<Duration>,
    target: f64,
}

impl Channel {
    fn elapsed(&self, at: Duration) -> Duration {
        self.origin
            .map_or(Duration::ZERO, |origin| at.saturating_sub(origin))
    }
}

enum TransitionKind {
    Composite { current: Composite },
    Mixed { from: Box<StyleTarget> },
}

struct Transition {
    kind: TransitionKind,
    target: StyleTarget,
    channels: HashMap<Property, Channel>,
    state_variant: bool,
    step_layout: bool,
}

impl Transition {
    fn advance(&mut self, tree: &mut UiTree, id: NodeId, at: Duration) -> Result<bool, UiError> {
        let channels = &self.channels;
        let mut settled = Vec::new();
        let channel = |key, _, to| {
            if let Some(channel) = channels.get(&key) {
                let sample = channel.motion.sample(channel.elapsed(at));
                if sample.active {
                    return sample.value;
                }
                settled.push(key);
            }
            to
        };
        let changed = match &mut self.kind {
            TransitionKind::Composite { current } => {
                let next = Mixer { channel }.composite(*current, self.target.composite());
                if settled.len() == channels.len() {
                    tree.set_style_composite_sample(id, None)?
                } else if *current != next {
                    let changed = tree.set_style_composite_sample(id, Some(next))?;
                    *current = next;
                    changed
                } else {
                    false
                }
            }
            TransitionKind::Mixed { from } => {
                let sample = interpolate(from, &self.target, self.step_layout, channel);
                tree.apply_style_target(id, sample)?
            }
        };
        self.commit_sample(at, settled);
        Ok(changed)
    }

    fn finish(&self, tree: &mut UiTree, id: NodeId) -> Result<bool, UiError> {
        match self.kind {
            TransitionKind::Composite { .. } => tree.set_style_composite_sample(id, None),
            TransitionKind::Mixed { .. } => tree.apply_style_target(id, self.target.clone()),
        }
    }

    fn commit_sample(&mut self, at: Duration, settled: Vec<Property>) {
        for key in settled {
            self.channels.remove(&key);
        }
        for channel in self.channels.values_mut() {
            channel.origin.get_or_insert(at);
        }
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

    /// Whether automatic interaction-state transitions are enabled for the whole tree.
    pub fn state_transitions_enabled(&self) -> bool {
        !self.visual.style_motion.state_transitions_disabled
    }

    /// Enables or disables automatic interaction-state transitions for the whole tree.
    /// Disabling them immediately commits active state-variant targets.
    pub fn set_state_transitions_enabled(&mut self, enabled: bool) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.visual.style_motion.state_transitions_disabled = !enabled;
        if enabled {
            Ok(false)
        } else {
            self.finish_style_transitions(|_, _, transition| Ok(transition.state_variant))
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

    /// Samples style transitions and repeating rotations at a predicted presentation time.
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
        self.visual.style_motion.prediction = Some(at);
        Ok(transitioned || rotated)
    }

    fn sample_style_transitions(&mut self, at: Duration) -> Result<bool, UiError> {
        let mut transitions = std::mem::take(&mut self.visual.style_motion.transitions);
        let mut changed = false;
        let result = (|| {
            for (&id, transition) in &mut transitions {
                if self.suppressed(id)? {
                    changed |= transition.finish(self, id)?;
                    transition.channels.clear();
                } else {
                    changed |= transition.advance(self, id, at)?;
                }
            }
            Ok(changed)
        })();
        transitions.retain(|_, transition| !transition.channels.is_empty());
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
        self.publish_style_demand();
    }

    fn publish_style_demand(&self) {
        self.visual
            .frame_clock
            .update(|demand| demand.style_animation = self.style_animation_active());
    }

    fn style_animation_active(&self) -> bool {
        !self.visual.style_motion.transitions.is_empty() || self.repeating_rotation_active()
    }

    pub(super) fn finish_invisible_style_transitions(&mut self) -> Result<bool, UiError> {
        self.finish_style_transitions(|tree, id, _| {
            Ok(!tree.interaction.state.visible || tree.suppressed(id)?)
        })
    }

    pub(super) fn apply_reduced_motion(&mut self) -> Result<bool, UiError> {
        let reduced = self.reduced_motion();
        self.set_scroll_reduced_motion(reduced);
        let rotation_changed = self.refresh_repeating_rotations()?;
        let transition_changed = reduced && self.finish_style_transitions(|_, _, _| Ok(true))?;
        Ok(rotation_changed || transition_changed)
    }

    pub(super) fn change_style_target(
        &mut self,
        id: NodeId,
        target: StyleTarget,
        change: StyleChange,
    ) -> Result<bool, UiError> {
        let old = self.visual.style_motion.transitions.get(&id);
        // A Linear state change must settle layout channels even when their targets match.
        if !matches!(change, StyleChange::Immediate)
            && old.is_some_and(|transition| {
                transition.target == target
                    && (transition.step_layout
                        || !matches!(change, StyleChange::LinearStateVariant))
            })
        {
            return Ok(false);
        }

        let spec = match change {
            StyleChange::StateVariant if self.state_transitions_enabled() => Some(STATE_TRANSITION),
            StyleChange::LinearStateVariant if self.state_transitions_enabled() => {
                Some(LINEAR_STATE_TRANSITION)
            }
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
                from.style.opacity = current.opacity;
            }
            if old.is_none() && from == target {
                return Ok(false);
            }
            let (initial, transition) = self.prepare_transition(from, target, spec, old, change)?;
            let active = !transition.channels.is_empty();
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

    fn prepare_transition(
        &self,
        from: StyleTarget,
        target: StyleTarget,
        spec: MotionSpec,
        previous: Option<&Transition>,
        change: StyleChange,
    ) -> Result<(StyleTarget, Transition), UiError> {
        let start = self.visual.style_motion.event_time.map(|at| {
            self.visual
                .style_motion
                .prediction
                .map_or(at, |prediction| at.max(prediction))
        });
        let mut channels = HashMap::new();
        let mut error = None;
        let step_layout = matches!(change, StyleChange::LinearStateVariant);
        let initial = interpolate(&from, &target, step_layout, |key, from, to| {
            if error.is_some() {
                return to;
            }
            match prepare_channel(
                from,
                to,
                spec,
                previous.and_then(|transition| transition.channels.get(&key)),
                start,
                self.visual.style_motion.prediction,
            ) {
                Ok(Some((value, channel))) => {
                    channels.insert(key, channel);
                    value
                }
                Ok(None) => to,
                Err(failure) => {
                    error = Some(failure);
                    to
                }
            }
        });
        if let Some(error) = error {
            return Err(error);
        }
        let kind =
            if from.matches_non_composite(&target) && channels.keys().all(Property::is_composite) {
                TransitionKind::Composite {
                    current: initial.composite(),
                }
            } else {
                TransitionKind::Mixed {
                    from: Box::new(from),
                }
            };
        Ok((
            initial,
            Transition {
                kind,
                target,
                channels,
                state_variant: matches!(
                    change,
                    StyleChange::StateVariant | StyleChange::LinearStateVariant
                ),
                step_layout,
            },
        ))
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

    fn set_style_composite_sample(
        &mut self,
        id: NodeId,
        sample: Option<Composite>,
    ) -> Result<bool, UiError> {
        let before = {
            let node = self.node(id)?;
            self.composite(node)
        };
        self.set_animated_composite(id, sample.map(|sample| (sample.transform, sample.opacity)))?;
        let after = {
            let node = self.node(id)?;
            self.composite(node)
        };
        Ok(before != after)
    }

    fn ensure_motion_open(&self) -> Result<(), UiError> {
        if self.arena.closed || self.arena.closing {
            return Err(UiError::Closed);
        }
        Ok(())
    }
}

pub(super) fn validate_transition_spec(spec: MotionSpec) -> Result<(), UiError> {
    let mut probe = Motion::new(0.0).map_err(motion_error)?;
    probe
        .retarget(1.0, spec, Duration::ZERO)
        .map_err(motion_error)
}

fn motion_error(error: impl std::fmt::Display) -> UiError {
    UiError::Style(error.to_string())
}

fn prepare_channel(
    from: f64,
    to: f64,
    spec: MotionSpec,
    previous: Option<&Channel>,
    start: Option<Duration>,
    prediction: Option<Duration>,
) -> Result<Option<(f64, Channel)>, UiError> {
    if let Some(previous) = previous {
        let mut channel = previous.clone();
        // Retarget existing motion at the latest known time so the solver keeps its velocity.
        channel.origin = channel.origin.or(start);
        let elapsed = prediction.map_or(Duration::ZERO, |at| channel.elapsed(at));
        if channel.target != to {
            channel
                .motion
                .retarget(to, spec, elapsed)
                .map_err(motion_error)?;
            channel.target = to;
        }
        let sample = channel.motion.sample(elapsed);
        return Ok(sample.active.then_some((sample.value, channel)));
    }
    if from == to {
        return Ok(None);
    }
    let mut motion = Motion::new(from).map_err(motion_error)?;
    motion
        .retarget(to, spec, Duration::ZERO)
        .map_err(motion_error)?;
    let sample = motion.sample(Duration::ZERO);
    Ok(sample.active.then_some((
        sample.value,
        Channel {
            motion,
            origin: start,
            target: to,
        },
    )))
}

fn interpolate(
    from: &StyleTarget,
    to: &StyleTarget,
    step_layout: bool,
    channel: impl FnMut(Property, f64, f64) -> f64,
) -> StyleTarget {
    let mut mix = Mixer { channel };
    let mut result = to.clone();
    if !step_layout {
        let a = &from.style.layout;
        let b = &to.style.layout;
        let layout = &mut result.style.layout;

        macro_rules! lengths {
            ($($field:ident),+ $(,)?) => {$(
                layout.$field = mix.length(Property(stringify!($field), 0, 0), a.$field, b.$field, 0.0);
            )+};
        }
        lengths!(
            width, height, min_width, min_height, max_width, max_height, flex_basis, row_gap,
            column_gap
        );
        if let (Some(a), Some(b)) = (a.aspect_ratio, b.aspect_ratio) {
            layout.aspect_ratio =
                Some(mix.number(Property("aspect_ratio", 0, 0), a, b, POSITIVE, LIMIT));
        }
        layout.inset = mix.edges("inset", a.inset, b.inset, -LIMIT);
        layout.margin = mix.edges("margin", a.margin, b.margin, -LIMIT);
        layout.padding = mix.edges("padding", a.padding, b.padding, 0.0);
        layout.border_width = mix.number(
            Property("border_width", 0, 0),
            a.border_width,
            b.border_width,
            0.0,
            LIMIT,
        );
        layout.flex_grow = mix.number(
            Property("flex_grow", 0, 0),
            a.flex_grow,
            b.flex_grow,
            0.0,
            LIMIT,
        );
        layout.flex_shrink = mix.number(
            Property("flex_shrink", 0, 0),
            a.flex_shrink,
            b.flex_shrink,
            0.0,
            LIMIT,
        );

        macro_rules! tracks {
            ($($field:ident),+ $(,)?) => {$(
                if a.$field.len() == b.$field.len() {
                    for (index, ((item, &a), &b)) in layout.$field.iter_mut().zip(&a.$field).zip(&b.$field).enumerate() {
                        *item = mix.track(stringify!($field), index, a, b);
                    }
                }
            )+};
        }
        tracks!(
            grid_template_columns,
            grid_template_rows,
            grid_auto_columns,
            grid_auto_rows
        );
    }

    let a = &from.style;
    let b = &to.style;
    result.style.background = mix.color("background", a.background, b.background);
    result.style.border_color = mix.color("border_color", a.border_color, b.border_color);
    let a_radii = a.border_radii.values();
    let b_radii = b.border_radii.values();
    let [tl, tr, br, bl] = std::array::from_fn(|index| {
        mix.number(
            Property("border_radii", 0, index),
            a_radii[index],
            b_radii[index],
            0.0,
            LIMIT,
        )
    });
    result.style.border_radii = CornerRadii::new(tl, tr, br, bl);
    let composite = mix.composite(from.composite(), to.composite());
    result.style.transform = composite.transform;
    result.style.opacity = composite.opacity;

    if let (Some(a), Some(b)) = (from.ring, to.ring) {
        result.ring = Some(PositionedFocusRing {
            ring: FocusRing {
                color: mix.color("focus_ring_color", a.ring.color, b.ring.color),
                width: mix.number(
                    Property("focus_ring_width", 0, 0),
                    a.ring.width,
                    b.ring.width,
                    0.0,
                    LIMIT,
                ),
            },
            offset: b.offset,
        });
    }
    if let (Some(a), Some(b)) = (from.text, to.text) {
        result.text = Some(TextAppearance {
            color: mix.color("text_color", a.color, b.color),
            font_size: if step_layout {
                b.font_size
            } else {
                mix.number(
                    Property("font_size", 0, 0),
                    a.font_size,
                    b.font_size,
                    POSITIVE,
                    1024.0,
                )
            },
            scale: b.scale,
        });
    }
    result
}

struct Mixer<F> {
    channel: F,
}

impl<F: FnMut(Property, f64, f64) -> f64> Mixer<F> {
    fn number(&mut self, key: Property, from: f64, to: f64, min: f64, max: f64) -> f64 {
        let sample = (self.channel)(key, from, to);
        if sample == to || !sample.is_finite() {
            return to;
        }
        sample.clamp(min, max)
    }

    fn composite(&mut self, from: Composite, to: Composite) -> Composite {
        let a = from.transform.coefficients();
        let b = to.transform.coefficients();
        Composite {
            transform: Affine::new(std::array::from_fn(|index| {
                self.number(
                    Property("transform", 0, index),
                    a[index],
                    b[index],
                    f64::MIN,
                    f64::MAX,
                )
            })),
            opacity: self.number(
                Property("opacity", 0, 0),
                from.opacity,
                to.opacity,
                0.0,
                1.0,
            ),
        }
    }

    fn length(&mut self, key: Property, from: Length, to: Length, min: f64) -> Length {
        match (from, to) {
            (Length::Points(a), Length::Points(b)) => {
                Length::Points(self.number(key, a, b, min, LIMIT))
            }
            (Length::Percent(a), Length::Percent(b)) => {
                Length::Percent(self.number(key, a, b, min, LIMIT))
            }
            _ => to,
        }
    }

    fn edges(
        &mut self,
        field: &'static str,
        from: Edges<Length>,
        to: Edges<Length>,
        min: f64,
    ) -> Edges<Length> {
        let a = from.values();
        let b = to.values();
        let [left, right, top, bottom] = std::array::from_fn(|index| {
            self.length(Property(field, 0, index), a[index], b[index], min)
        });
        Edges {
            left,
            right,
            top,
            bottom,
        }
    }

    fn color(&mut self, field: &'static str, from: Color, to: Color) -> Color {
        let mut a = from.to_srgb();
        let mut b = to.to_srgb();
        // A fully transparent endpoint has no visible RGB. Carry the visible
        // endpoint's RGB through the fade so transparency does not darken it.
        if a[3] == 0.0 {
            if b[3] == 0.0 {
                return to;
            }
            a[..3].copy_from_slice(&b[..3]);
        } else if b[3] == 0.0 {
            b[..3].copy_from_slice(&a[..3]);
        }
        let sample = std::array::from_fn(|index| {
            let (min, max) = if index == 3 {
                (0.0, 1.0)
            } else {
                (-LIMIT, LIMIT)
            };
            self.number(
                Property(field, 0, index),
                f64::from(a[index]),
                f64::from(b[index]),
                min,
                max,
            ) as f32
        });
        if sample == b {
            to
        } else if sample == a {
            from
        } else {
            Color::from_srgb(sample)
        }
    }

    fn track(
        &mut self,
        field: &'static str,
        index: usize,
        from: TrackSize,
        to: TrackSize,
    ) -> TrackSize {
        let key = Property(field, index, 0);
        match (from, to) {
            (TrackSize::Points(a), TrackSize::Points(b)) => {
                TrackSize::Points(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::Percent(a), TrackSize::Percent(b)) => {
                TrackSize::Percent(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::Fr(a), TrackSize::Fr(b)) => {
                TrackSize::Fr(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::MinMax(a_min, a_max), TrackSize::MinMax(b_min, b_max)) => {
                TrackSize::MinMax(
                    self.breadth(Property(field, index, 1), a_min, b_min),
                    self.breadth(Property(field, index, 2), a_max, b_max),
                )
            }
            _ => to,
        }
    }

    fn breadth(&mut self, key: Property, from: TrackBreadth, to: TrackBreadth) -> TrackBreadth {
        match (from, to) {
            (TrackBreadth::Points(a), TrackBreadth::Points(b)) => {
                TrackBreadth::Points(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackBreadth::Percent(a), TrackBreadth::Percent(b)) => {
                TrackBreadth::Percent(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackBreadth::Fr(a), TrackBreadth::Fr(b)) => {
                TrackBreadth::Fr(self.number(key, a, b, 0.0, LIMIT))
            }
            _ => to,
        }
    }
}
