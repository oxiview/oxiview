//! Prepares interruption-safe style transitions and samples their active channels.

use super::{
    StyleChange, StyleTarget,
    interpolation::{Property, interpolate, interpolate_composite},
};
use crate::ui::{NodeId, UiError, UiTree, composition::CompositeStyle};
use oxiview_style::motion::{Motion, MotionSpec};
use std::{collections::HashMap, time::Duration};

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

pub(super) enum TransitionKind {
    Composite { current: CompositeStyle },
    Mixed { from: Box<StyleTarget> },
}

pub(super) struct Transition {
    pub(super) kind: TransitionKind,
    pub(super) target: StyleTarget,
    channels: HashMap<Property, Channel>,
    pub(super) change: StyleChange,
    prepared_at: Option<Duration>,
}

impl Transition {
    pub(super) fn has_channels(&self) -> bool {
        !self.channels.is_empty()
    }

    pub(super) fn advance(
        &mut self,
        tree: &mut UiTree,
        id: NodeId,
        at: Duration,
    ) -> Result<bool, UiError> {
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
                let next = interpolate_composite(*current, self.target.composite(), channel);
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
                let sample = interpolate(from, &self.target, self.change, channel);
                tree.apply_style_target(id, sample)?
            }
        };
        self.commit_sample(at, settled);
        Ok(changed)
    }

    pub(super) fn finish(&self, tree: &mut UiTree, id: NodeId) -> Result<bool, UiError> {
        match self.kind {
            TransitionKind::Composite { .. } => tree.set_style_composite_sample(id, None),
            TransitionKind::Mixed { .. } => tree.apply_style_target(id, self.target.clone()),
        }
    }

    pub(super) fn settle(&mut self, tree: &mut UiTree, id: NodeId) -> Result<bool, UiError> {
        let changed = self.finish(tree, id)?;
        self.channels.clear();
        Ok(changed)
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
    pub(super) fn prepare_transition(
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
        let retime = previous.is_some_and(|old| change.retimes(old.change));
        let sample_at = if change.declared_spec().is_some() || retime {
            start.or(self.visual.style_motion.prediction)
        } else {
            self.visual.style_motion.prediction
        };
        // Untimed updates may follow a newer input event before its first presentation.
        let sample_at = sample_at.max(previous.and_then(|old| old.prepared_at));
        let timing = ChannelTiming {
            start,
            sample_at,
            retime,
        };
        let initial = interpolate(&from, &target, change, |key, from, to| {
            if error.is_some() {
                return to;
            }
            match prepare_channel(
                from,
                to,
                spec,
                previous.and_then(|transition| transition.channels.get(&key)),
                timing,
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
                change,
                prepared_at: sample_at,
            },
        ))
    }
}

pub(in crate::ui) fn validate_transition_spec(spec: MotionSpec) -> Result<(), UiError> {
    let mut probe = Motion::new(0.0).map_err(motion_error)?;
    probe
        .retarget(1.0, spec, Duration::ZERO)
        .map_err(motion_error)
}

fn motion_error(error: impl std::fmt::Display) -> UiError {
    UiError::Style(error.to_string())
}

#[derive(Clone, Copy)]
struct ChannelTiming {
    start: Option<Duration>,
    sample_at: Option<Duration>,
    retime: bool,
}

fn prepare_channel(
    from: f64,
    to: f64,
    spec: MotionSpec,
    previous: Option<&Channel>,
    timing: ChannelTiming,
) -> Result<Option<(f64, Channel)>, UiError> {
    if let Some(previous) = previous {
        let mut channel = previous.clone();
        // Retarget existing motion at the latest known time so the solver keeps its velocity.
        channel.origin = channel.origin.or(timing.start);
        let elapsed = timing
            .sample_at
            .map_or(Duration::ZERO, |at| channel.elapsed(at));
        if channel.target != to || timing.retime {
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
            origin: timing.start,
            target: to,
        },
    )))
}
