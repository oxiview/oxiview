//! Window-thread layout-motion registrations, frame sampling and shared element handoffs.

use super::{
    MotionSpec, NodeId, STATE_TRANSITION, StyleMotion, UiError, UiTree,
    flip_sample::{FlipFlight, FlipSource},
    validate_transition_spec,
};
use crate::ui::{UiCommands, View};
use oxiview_base::Rect;
use std::{collections::HashMap, sync::Arc, time::Duration};

#[derive(Default)]
pub(super) struct LayoutMotion {
    epoch: u64,
    nodes: HashMap<NodeId, Registration>,
    shared: HashMap<Arc<str>, Handoff>,
    // Parent-before-child order lets each child compensate for its sampled parent.
    playing: Vec<(usize, NodeId)>,
}

#[derive(Default)]
struct Registration {
    spec: Option<MotionSpec>,
    key: Option<Arc<str>>,
    previous: Option<LayoutSnapshot>,
    flight: Option<FlipFlight>,
    reparented: bool,
}

#[derive(Clone, Copy)]
struct LayoutSnapshot {
    target: Rect,
    presented: Rect,
}

struct Handoff {
    source: FlipSource,
    crossed_frame: bool,
    missed_layout: bool,
}

impl Handoff {
    fn new(source: FlipSource) -> Self {
        Self {
            source,
            crossed_frame: false,
            missed_layout: false,
        }
    }
}

impl View {
    /// Animates changes to this node's border box in logical window points.
    /// Its first layout establishes the starting geometry.
    pub fn animate_layout(self, spec: MotionSpec) -> Self {
        self.on_setup(move |tree, id| tree.set_layout_transition(id, Some(spec)).map(|_| ()))
    }

    /// Shares the last visual border box under this window-local key. A replacement
    /// can inherit it in the same or next frame using the default state-transition timing.
    pub fn layout_id(self, key: impl Into<Arc<str>>) -> Self {
        let key = key.into();
        self.on_setup(move |tree, id| tree.set_shared_layout_id(id, Some(key)).map(|_| ()))
    }

    /// Uses `spec` for both shared-element handoffs and this node's own layout changes.
    pub fn shared_layout(self, key: impl Into<Arc<str>>, spec: MotionSpec) -> Self {
        self.layout_id(key).animate_layout(spec)
    }
}

impl UiCommands {
    /// Saves this visible node's window-space border box for the next owner of its layout key.
    pub fn capture_shared_layout(&mut self, id: NodeId) {
        self.update(id, move |tree| tree.capture_shared_layout(id).map(|_| ()));
    }
}

impl UiTree {
    /// Shares the displayed border box in logical window points while leaving the
    /// source mounted and visible. A newly laid out owner of the same key can
    /// consume this snapshot once, in the same or next frame.
    ///
    /// Returns false if the source has no shared key or visible layout, or motion is disabled.
    ///
    /// # Errors
    /// Returns an error for an invalid node, a closed tree or unavailable layout geometry.
    pub fn capture_shared_layout(&mut self, id: NodeId) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        if !self.layout_motion_allowed() || self.suppressed(id)? {
            return Ok(false);
        }
        let layout = &self.visual.style_motion.layout;
        let Some(key) = layout
            .nodes
            .get(&id)
            .filter(|entry| entry.previous.is_some())
            .and_then(|entry| entry.key.clone())
        else {
            return Ok(false);
        };
        let source = FlipSource::resting(self.layout_motion_bounds(id, true)?);
        self.visual
            .style_motion
            .layout
            .shared
            .insert(key, Handoff::new(source));
        Ok(true)
    }

    /// Animates changes to a live node's layout border box in logical window points.
    /// Clearing the spec settles its current motion. Returns whether registration changed.
    ///
    /// # Errors
    /// Returns an error for a closed tree, an invalid node or an invalid motion spec.
    pub fn set_layout_transition(
        &mut self,
        id: NodeId,
        spec: Option<MotionSpec>,
    ) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        if let Some(spec) = spec {
            validate_transition_spec(spec)?;
        }
        let nodes = &self.visual.style_motion.layout.nodes;
        if nodes.get(&id).and_then(|entry| entry.spec) == spec {
            return Ok(false);
        }
        self.layout_registration(id)?.spec = spec;
        if spec.is_none() {
            self.cancel_layout_flight(id)?;
            self.prune_layout_registration(id);
        }
        Ok(true)
    }

    /// Sets the window-local key for handing off a departing node's visual border box.
    /// A new visible owner consumes the snapshot once, in the same or next frame.
    /// A key alone uses the default state-transition timing for handoffs.
    ///
    /// # Errors
    /// Returns an error for a closed tree or an invalid node.
    pub fn set_shared_layout_id(
        &mut self,
        id: NodeId,
        key: Option<impl Into<Arc<str>>>,
    ) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        let key = key.map(Into::into);
        let nodes = &self.visual.style_motion.layout.nodes;
        if nodes.get(&id).and_then(|entry| entry.key.as_ref()) == key.as_ref() {
            return Ok(false);
        }
        let entry = self.layout_registration(id)?;
        entry.key = key;
        if entry.spec.is_none() && entry.key.is_none() {
            self.cancel_layout_flight(id)?;
            self.prune_layout_registration(id);
        }
        Ok(true)
    }

    fn layout_registration(&mut self, id: NodeId) -> Result<&mut Registration, UiError> {
        let layout = &self.visual.style_motion.layout;
        let previous = if !layout.nodes.contains_key(&id)
            && self.node(id)?.mounted_at_layout != layout.epoch
            && !self.suppressed(id)?
        {
            Some(LayoutSnapshot::capture(self, id)?)
        } else {
            None
        };
        Ok(self
            .visual
            .style_motion
            .layout
            .nodes
            .entry(id)
            .or_insert_with(|| Registration {
                previous,
                ..Registration::default()
            }))
    }

    fn prune_layout_registration(&mut self, id: NodeId) {
        let nodes = &mut self.visual.style_motion.layout.nodes;
        if nodes
            .get(&id)
            .is_some_and(|entry| entry.key.is_none() && entry.spec.is_none())
        {
            nodes.remove(&id);
        }
    }

    fn cancel_layout_flight(&mut self, id: NodeId) -> Result<(), UiError> {
        let layout = &mut self.visual.style_motion.layout;
        if let Some(entry) = layout.nodes.get_mut(&id)
            && entry.flight.take().is_some()
        {
            layout.playing.retain(|&(_, owner)| owner != id);
            self.set_layout_presentation(id, None)?;
            if self.visual.style_motion.layout.active() {
                let at = self.layout_motion_time();
                self.with_layout_motion(|motion, tree| motion.present(tree, at, false))?;
            }
            self.publish_style_demand();
        }
        Ok(())
    }

    fn layout_motion_allowed(&self) -> bool {
        self.interaction.state.visible && self.state_transitions_enabled() && !self.reduced_motion()
    }

    fn layout_motion_time(&self) -> Option<Duration> {
        let motion = &self.visual.style_motion;
        motion.event_time.max(motion.prediction)
    }

    fn with_layout_motion<T>(
        &mut self,
        operation: impl FnOnce(&mut LayoutMotion, &mut Self) -> Result<T, UiError>,
    ) -> Result<T, UiError> {
        let mut motion = std::mem::take(&mut self.visual.style_motion.layout);
        let was_active = motion.active();
        let result = operation(&mut motion, self);
        let demand_changed = motion.active() != was_active;
        self.visual.style_motion.layout = motion;
        if demand_changed {
            self.publish_style_demand();
        }
        result
    }

    pub(in crate::ui) fn forget_layout_motion(&mut self, id: NodeId) -> Result<(), UiError> {
        if let Some(mut entry) = self.visual.style_motion.layout.nodes.remove(&id) {
            let was_playing = entry.flight.is_some();
            if entry.key.is_some() && self.layout_motion_allowed() {
                entry.capture_presentation(self, id)?;
                if let Some((key, source)) = entry.depart(self) {
                    self.visual
                        .style_motion
                        .layout
                        .shared
                        .insert(key, Handoff::new(source));
                }
            }
            if was_playing {
                self.visual
                    .style_motion
                    .layout
                    .playing
                    .retain(|&(_, owner)| owner != id);
                self.publish_style_demand();
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn prepare_layout_motion(&mut self) -> Result<(), UiError> {
        if self.visual.style_motion.layout.nodes.is_empty() {
            return Ok(());
        }
        self.with_layout_motion(|motion, tree| {
            for (&id, entry) in &mut motion.nodes {
                entry.capture_presentation(tree, id)?;
            }
            Ok(())
        })
    }

    pub(in crate::ui) fn prepare_layout_reparent(&mut self, root: NodeId) -> Result<(), UiError> {
        if self.visual.style_motion.layout.nodes.is_empty() {
            return Ok(());
        }
        self.with_layout_motion(|motion, tree| {
            // Once detached, even an unchanged logical origin can project into a different window box.
            for (&id, entry) in &mut motion.nodes {
                if entry.previous.is_some() && tree.descendant(id, root)? {
                    entry.capture_presentation(tree, id)?;
                    entry.reparented = true;
                }
            }
            Ok(())
        })
    }

    pub(in crate::ui) fn commit_layout_motion(&mut self) -> Result<(), UiError> {
        let motion = &mut self.visual.style_motion.layout;
        motion.epoch = motion.epoch.wrapping_add(1);
        if motion.nodes.is_empty() && motion.shared.is_empty() {
            return Ok(());
        }
        self.with_layout_motion(LayoutMotion::commit)
    }

    pub(super) fn advance_layout_motion(&mut self, at: Duration) -> Result<bool, UiError> {
        let style = &mut self.visual.style_motion;
        if style.prediction != Some(at) {
            style
                .layout
                .shared
                .retain(|_, handoff| !std::mem::replace(&mut handoff.crossed_frame, true));
        }
        if !style.layout.active() {
            return Ok(false);
        }
        self.with_layout_motion(|motion, tree| motion.present(tree, Some(at), true))
    }

    pub(super) fn settle_layout_motion(&mut self) -> Result<bool, UiError> {
        let motion = &mut self.visual.style_motion.layout;
        motion.shared.clear();
        if !motion.active() {
            return Ok(false);
        }
        self.with_layout_motion(|motion, tree| {
            let mut changed = false;
            for (_, id) in motion.playing.drain(..) {
                if let Some(entry) = motion.nodes.get_mut(&id) {
                    entry.flight = None;
                }
                changed |= tree.set_layout_presentation(id, None)?;
            }
            Ok(changed)
        })
    }

    pub(in crate::ui) fn capture_hidden_layout_motion(&mut self) -> Result<bool, UiError> {
        if self.visual.style_motion.layout.nodes.is_empty() {
            return Ok(false);
        }
        self.with_layout_motion(|motion, tree| motion.release_hidden(tree))
    }
}

impl StyleMotion {
    pub(in crate::ui) fn layout_epoch(&self) -> u64 {
        self.layout.epoch
    }
}

impl LayoutMotion {
    pub(super) fn active(&self) -> bool {
        !self.playing.is_empty()
    }

    fn release_hidden(&mut self, tree: &mut UiTree) -> Result<bool, UiError> {
        let allowed = tree.layout_motion_allowed();
        let mut changed = false;
        for (&id, entry) in &mut self.nodes {
            if entry.previous.is_none() || !tree.suppressed(id)? {
                continue;
            }
            let was_playing = entry.flight.is_some();
            if let Some((key, source)) = entry.depart(tree)
                && allowed
            {
                self.shared.insert(key, Handoff::new(source));
            }
            if was_playing {
                changed |= tree.set_layout_presentation(id, None)?;
            }
        }
        self.playing
            .retain(|&(_, id)| self.nodes.get(&id).is_some_and(|r| r.flight.is_some()));
        Ok(changed)
    }

    fn commit(&mut self, tree: &mut UiTree) -> Result<(), UiError> {
        // Resolve departures first, so a show/hide swap is independent of mounting order.
        self.release_hidden(tree)?;
        let allowed = tree.layout_motion_allowed();
        let at = tree.layout_motion_time();
        self.playing.clear();
        for (&id, entry) in &mut self.nodes {
            if tree.suppressed(id)? {
                continue;
            }
            entry.reparented = false;
            let target = tree.layout_motion_bounds(id, false)?;
            let previous = entry.previous.replace(LayoutSnapshot {
                target,
                presented: target,
            });
            if allowed {
                let source = match previous {
                    None => entry
                        .key
                        .as_ref()
                        .and_then(|key| self.shared.remove(key))
                        .map(|h| h.source),
                    Some(first) if entry.spec.is_some() && target != first.target => {
                        Some(entry.source(first, tree))
                    }
                    _ => None,
                };
                if let Some(source) = source {
                    entry.play(tree, id, source, target)?;
                }
            }
            if entry.flight.is_some() {
                self.playing.push((tree.depth(id)?, id));
            }
        }
        self.playing.sort_unstable_by_key(|&(depth, _)| depth);
        // Standalone layouts without a supplied frame clock still bound snapshot storage.
        if tree.visual.style_motion.prediction.is_none() {
            self.shared
                .retain(|_, handoff| !std::mem::replace(&mut handoff.missed_layout, true));
        }
        self.present(tree, at, false)?;
        Ok(())
    }

    fn present(
        &mut self,
        tree: &mut UiTree,
        at: Option<Duration>,
        frame: bool,
    ) -> Result<bool, UiError> {
        let mut changed = false;
        for &(_, id) in &self.playing {
            let Some(entry) = self.nodes.get_mut(&id) else {
                continue;
            };
            if entry.reparented {
                continue;
            }
            let Some(flight) = &mut entry.flight else {
                continue;
            };
            if frame && let Some(at) = at {
                flight.anchor(at);
            }
            let target = tree.layout_motion_bounds(id, false)?;
            let (rect, running) = flight.sample(at, target);
            let keep = running || tree.has_layout_motion_ancestor(id)?;
            changed |= tree.set_layout_presentation(id, keep.then_some(rect))?;
            if let Some(previous) = &mut entry.previous {
                previous.target = target;
                previous.presented = rect;
            }
            if !keep {
                entry.flight = None;
            }
        }
        self.playing
            .retain(|&(_, id)| self.nodes.get(&id).is_some_and(|r| r.flight.is_some()));
        Ok(changed)
    }
}

impl Registration {
    fn capture_presentation(&mut self, tree: &UiTree, id: NodeId) -> Result<(), UiError> {
        if let Some(previous) = &mut self.previous
            && !self.reparented
        {
            previous.target = tree.layout_motion_bounds(id, false)?;
            previous.presented = tree.layout_motion_bounds(id, true)?;
        }
        Ok(())
    }

    fn play(
        &mut self,
        tree: &mut UiTree,
        id: NodeId,
        source: FlipSource,
        target: Rect,
    ) -> Result<(), UiError> {
        // Outside timed input or window paint a fresh leg anchors on the next prediction.
        // A live splice already has a clock, even in a standalone tree.
        let at = if source.moving() || tree.visual.style_motion.event_time.is_some() {
            tree.layout_motion_time()
        } else {
            tree.visual
                .frame_clock
                .paint_frame()
                .map(|(_, frame)| frame.predicted_presentation_timestamp)
        };
        match source.play(target, self.spec.unwrap_or(STATE_TRANSITION), at) {
            Ok(flight) => self.flight = Some(flight),
            Err(error) => {
                // Extreme finite bounds can exceed the scalar solver's numeric range.
                // The committed layout is still drawable at its destination.
                tracing::warn!(%error, "layout motion settled at unrepresentable bounds");
                self.flight = None;
                tree.set_layout_presentation(id, None)?;
            }
        }
        Ok(())
    }

    fn source(&mut self, first: LayoutSnapshot, tree: &UiTree) -> FlipSource {
        let at = tree.layout_motion_time();
        self.flight.take().map_or_else(
            || FlipSource::resting(first.presented),
            |flight| {
                let displayed =
                    (at == tree.visual.style_motion.prediction).then_some(first.presented);
                flight.capture(at, first.target, displayed)
            },
        )
    }

    fn depart(&mut self, tree: &UiTree) -> Option<(Arc<str>, FlipSource)> {
        let previous = self.previous.take()?;
        if let Some(key) = self.key.clone() {
            Some((key, self.source(previous, tree)))
        } else {
            self.flight = None;
            None
        }
    }
}

impl LayoutSnapshot {
    fn capture(tree: &UiTree, id: NodeId) -> Result<Self, UiError> {
        Ok(Self {
            target: tree.layout_motion_bounds(id, false)?,
            presented: tree.layout_motion_bounds(id, true)?,
        })
    }
}
