//! Logical viewport geometry and time-based scroll motion.

use super::{NodeId, UiError, UiTree};
use oxiview_base::{Point, Rect, Size};
use oxiview_layout::LayoutBox;
use oxiview_platform::{ScrollMomentum, ScrollPhase};
use oxiview_style::{Edges, Overflow};
use std::time::Duration;

mod state;
pub(super) use state::SharedScrollListener;
pub use state::{ScrollAxes, ScrollState};

const DECAY_PER_SECOND: f64 = 8.0;
const MIN_SPEED: f64 = 8.0;
const MAX_SPEED: f64 = 4_000.0;
const RELEASE_TIMEOUT: Duration = Duration::from_millis(80);

pub(super) struct Viewport {
    id: NodeId,
    extent: Size,
    explicit_extent: Option<Size>,
    pub(super) offset: Point,
    auto_axes: ScrollAxes,
    last_notified: Option<ScrollState>,
}

impl Viewport {
    pub(super) fn is_auto(&self) -> bool {
        self.auto_axes.any()
    }

    fn max_offset(&self, size: Size, border_width: Edges<f64>) -> Point {
        let viewport = padding_size(size, border_width);
        Point::new(
            (self.extent.width() - viewport.width()).max(0.0),
            (self.extent.height() - viewport.height()).max(0.0),
        )
    }
}

impl UiTree {
    pub(super) fn clips_descendants(&self, id: NodeId) -> Result<bool, UiError> {
        let clips = self.node(id)?.style.overflow == Overflow::Clip;
        Ok(clips || self.spatial.viewports.contains(id.slot))
    }
}

#[derive(Default)]
pub(super) struct ScrollInput {
    motion: Motion,
    reduced_motion: bool,
    pub(super) viewports: usize,
    pub(super) auto_viewports: usize,
    pub(super) hover_pending: bool,
}

#[derive(Default)]
enum Motion {
    #[default]
    Idle,
    Direct(Direct),
    AwaitingNative(Vec<NodeId>),
    Native(Vec<NodeId>),
    Inertia(Inertia),
}

struct Direct {
    path: Vec<NodeId>,
    producer: ScrollMomentum,
    started: Duration,
    last_motion: Option<Duration>,
    velocity: Point,
}

impl Direct {
    fn sample(&mut self, delta: Point, timestamp: Duration) {
        if self.producer != ScrollMomentum::Framework || delta == Point::default() {
            return;
        }
        let last = self.last_motion.unwrap_or(self.started);
        let Some(elapsed) = timestamp.checked_sub(last) else {
            return;
        };
        if !elapsed.is_zero() {
            let seconds = elapsed.as_secs_f64();
            let hi = MAX_SPEED.max(-MAX_SPEED);
            self.velocity = Point::new(
                (delta.x() / seconds).clamp(-MAX_SPEED, hi),
                (delta.y() / seconds).clamp(-MAX_SPEED, hi),
            );
        }
        self.last_motion = Some(timestamp);
    }
}

struct Inertia {
    path: Vec<NodeId>,
    timestamp: Duration,
    velocity: Point,
}

impl UiTree {
    /// Configures a retained node as a viewport and sets its logical content
    /// width and height. Descendants scroll within its padding-box clip. The
    /// node's own drawing stays fixed. An extent may describe unmounted content.
    ///
    /// Returns whether the extent changed. Shrinking it clamps the offset.
    pub fn set_scroll_content_extent(&mut self, id: NodeId, extent: Size) -> Result<bool, UiError> {
        if ![extent.width(), extent.height()]
            .into_iter()
            .all(|length| length.is_finite() && length >= 0.0)
        {
            return Err(UiError::InvalidScrollGeometry);
        }
        let (size, border) = {
            let node = self.node(id)?;
            (node.layout.size, node.style.layout.border_width)
        };
        if self.spatial.viewports.contains(id.slot) {
            let mut changed_offset = false;
            if let Some(viewport) = self.spatial.viewports.get_mut(id.slot) {
                viewport.explicit_extent = Some(extent);
                if viewport.extent == extent {
                    return Ok(false);
                }
                viewport.extent = extent;
                let max = viewport.max_offset(size, border);
                let clamped = clamp(viewport.offset, max);
                if viewport.offset != clamped {
                    viewport.offset = clamped;
                    changed_offset = true;
                }
            }
            if changed_offset {
                self.scroll_geometry_changed();
            }
        } else {
            self.spatial.viewports.insert(
                id.slot,
                Viewport {
                    id,
                    extent,
                    explicit_extent: Some(extent),
                    offset: Point::default(),
                    auto_axes: ScrollAxes::NONE,
                    last_notified: None,
                },
            );
            self.node_mut(id)?.painting = None;
            self.spatial.scroll_input.viewports += 1;
            self.scroll_geometry_changed();
        }
        if self.has_scroll_observers(id.slot) {
            if !self.spatial.layout_dirty {
                self.notify_scroll_viewport(id)?;
            } else {
                self.publish_scroll_signal_only(id)?;
            }
        }
        Ok(true)
    }

    /// Returns the viewport's current logical offset from its content origin.
    pub fn scroll_offset(&self, id: NodeId) -> Result<Point, UiError> {
        self.node(id)?;
        Ok(self
            .spatial
            .viewports
            .get(id.slot)
            .ok_or(UiError::ScrollUnavailable)?
            .offset)
    }

    /// Returns the maximum logical offset for each axis at the committed size.
    pub fn scroll_max_offset(&self, id: NodeId) -> Result<Point, UiError> {
        let (size, border) = {
            let node = self.node(id)?;
            (node.layout.size, node.style.layout.border_width)
        };
        Ok(self
            .spatial
            .viewports
            .get(id.slot)
            .ok_or(UiError::ScrollUnavailable)?
            .max_offset(size, border))
    }

    /// Returns the viewport's padding box in translated logical window
    /// coordinates, before intersecting it with enclosing clips.
    pub fn scroll_viewport_bounds(&self, id: NodeId) -> Result<Rect, UiError> {
        self.node(id)?;
        if !self.spatial.viewports.contains(id.slot) {
            return Err(UiError::ScrollUnavailable);
        }
        Ok(self.padding_clip(id)?.0)
    }

    /// Moves a viewport to a logical offset, clamped to the committed extent.
    /// Returns whether its position changed and interrupts an ongoing gesture.
    /// Flush UI updates to deliver any pending stationary hover notifications.
    pub fn set_scroll_offset(&mut self, id: NodeId, offset: Point) -> Result<bool, UiError> {
        if !finite_point(offset) {
            return Err(UiError::InvalidScrollGeometry);
        }
        let offset = clamp(offset, self.scroll_max_offset(id)?);
        self.interrupt_scroll();
        self.apply_scroll_offset(id, offset)
    }

    /// Scrolls enclosing viewports, innermost first, to expose a retained node's
    /// committed border box. Returns whether any offset changed.
    pub fn reveal_node(&mut self, id: NodeId) -> Result<bool, UiError> {
        if self.suppressed(id)? {
            return Ok(false);
        }
        let path = self.surface_path(id)?;
        let mut visible = None;
        let mut changed = false;
        for ancestor in path.into_iter().rev().skip(1) {
            if !self.clips_descendants(ancestor)? {
                continue;
            }
            let [mut left, mut top, mut right, mut bottom] = match visible {
                Some(rect) => rect,
                None => self.bounds(id)?.edges(),
            };
            let [clip_left, clip_top, clip_right, clip_bottom] =
                self.padding_clip(ancestor)?.0.edges();
            if let Some(before) = self
                .spatial
                .viewports
                .get(ancestor.slot)
                .map(|viewport| viewport.offset)
            {
                let delta = Point::new(
                    reveal_axis(left, right, clip_left, clip_right),
                    reveal_axis(top, bottom, clip_top, clip_bottom),
                );
                if self.consume_scroll(&[ancestor], delta)? {
                    let offset = self.scroll_offset(ancestor)?;
                    let x = offset.x() - before.x();
                    let y = offset.y() - before.y();
                    left -= x;
                    right -= x;
                    top -= y;
                    bottom -= y;
                    changed = true;
                }
            }
            visible = Some([
                left.max(clip_left),
                top.max(clip_top),
                right.min(clip_right),
                bottom.min(clip_bottom),
            ]);
            if left >= clip_right || right <= clip_left || top >= clip_bottom || bottom <= clip_top
            {
                break;
            }
        }
        if changed {
            self.interrupt_scroll();
        }
        Ok(changed)
    }

    /// Whether framework momentum needs another frame opportunity. Native
    /// momentum advances when the platform supplies its next scroll event.
    pub fn scroll_animation_active(&self) -> bool {
        matches!(self.spatial.scroll_input.motion, Motion::Inertia(_))
    }

    pub(super) fn scroll_sample_due(&self, timestamp: Duration) -> bool {
        matches!(&self.spatial.scroll_input.motion, Motion::Inertia(motion) if timestamp > motion.timestamp)
    }

    pub(super) fn commit_scroll_layout(
        &mut self,
        id: NodeId,
        layout: LayoutBox,
    ) -> Result<(), UiError> {
        let border = self.node(id)?.style.layout.border_width;
        self.node_mut(id)?.layout = layout;
        let changed = if let Some(viewport) = self.spatial.viewports.get_mut(id.slot) {
            let max = viewport.max_offset(layout.size, border);
            let offset = clamp(viewport.offset, max);
            let changed = offset != viewport.offset;
            if changed {
                viewport.offset = offset;
            }
            changed
        } else {
            false
        };
        if changed {
            self.scroll_geometry_changed();
        }
        Ok(())
    }

    pub(super) fn interrupt_scroll(&mut self) {
        self.spatial.scroll_input.motion = Motion::Idle;
        self.publish_scroll_demand();
    }

    pub(super) fn set_scroll_reduced_motion(&mut self, reduced: bool) {
        self.spatial.scroll_input.reduced_motion = reduced;
        if reduced && !matches!(self.spatial.scroll_input.motion, Motion::Direct(_)) {
            self.interrupt_scroll();
        }
    }

    pub(super) fn wheel_scroll(&mut self, position: Point, delta: Point) -> Result<bool, UiError> {
        if !self.accepts_scroll(position, delta) {
            return Ok(false);
        }
        self.interrupt_scroll();
        if delta == Point::default() {
            return Ok(false);
        }
        let path = self.scroll_path_at(position)?;
        self.consume_scroll(&path, delta)
    }

    pub(super) fn phased_scroll(
        &mut self,
        position: Point,
        delta: Point,
        phase: ScrollPhase,
        timestamp: Duration,
    ) -> Result<bool, UiError> {
        if !self.accepts_scroll(position, delta) {
            return Ok(false);
        }

        let mut direct_pointer = false;
        let motion = std::mem::take(&mut self.spatial.scroll_input.motion);
        self.publish_scroll_demand();
        self.spatial.scroll_input.motion = match (phase, motion) {
            (ScrollPhase::Begin(producer), _) => {
                let path = self.scroll_path_at(position)?;
                direct_pointer = !path.is_empty();
                self.consume_scroll(&path, delta)?;
                Motion::Direct(Direct {
                    path,
                    producer,
                    started: timestamp,
                    last_motion: None,
                    velocity: Point::default(),
                })
            }
            (ScrollPhase::Update, Motion::Direct(mut direct)) => {
                direct_pointer = !direct.path.is_empty();
                self.consume_scroll(&direct.path, delta)?;
                direct.sample(delta, timestamp);
                Motion::Direct(direct)
            }
            (ScrollPhase::End, Motion::Direct(mut direct)) => {
                direct_pointer = !direct.path.is_empty();
                self.consume_scroll(&direct.path, delta)?;
                direct.sample(delta, timestamp);
                self.release_scroll(direct, timestamp)?
            }
            (ScrollPhase::MomentumBegin, Motion::AwaitingNative(path)) => {
                self.consume_scroll(&path, delta)?;
                Motion::Native(path)
            }
            (ScrollPhase::MomentumUpdate, Motion::Native(path)) => {
                self.consume_scroll(&path, delta)?;
                Motion::Native(path)
            }
            (ScrollPhase::MomentumEnd, Motion::Native(path)) => {
                self.consume_scroll(&path, delta)?;
                Motion::Idle
            }
            (ScrollPhase::Cancel, _) => Motion::Idle,
            (_, motion) => motion,
        };
        self.publish_scroll_demand();
        // Direct input updates the pointer used by stationary hover. Native
        // momentum may carry a captured position from earlier in the gesture.
        Ok(direct_pointer)
    }

    fn release_scroll(&self, direct: Direct, timestamp: Duration) -> Result<Motion, UiError> {
        if self.spatial.scroll_input.reduced_motion {
            return Ok(Motion::Idle);
        }
        if direct.producer == ScrollMomentum::Native {
            return Ok(Motion::AwaitingNative(direct.path));
        }
        if direct.producer != ScrollMomentum::Framework
            || !direct.last_motion.is_some_and(|last| {
                timestamp
                    .checked_sub(last)
                    .is_some_and(|gap| gap < RELEASE_TIMEOUT)
            })
        {
            return Ok(Motion::Idle);
        }
        let velocity = self.scrollable_velocity(&direct.path, direct.velocity)?;
        if velocity == Point::default() {
            return Ok(Motion::Idle);
        }
        Ok(Motion::Inertia(Inertia {
            path: direct.path,
            timestamp,
            velocity,
        }))
    }

    pub(super) fn advance_scroll_motion(&mut self, timestamp: Duration) -> Result<(), UiError> {
        if !self.scroll_sample_due(timestamp) {
            return Ok(());
        }
        let Motion::Inertia(mut motion) = std::mem::take(&mut self.spatial.scroll_input.motion)
        else {
            return Ok(());
        };
        self.publish_scroll_demand();
        let seconds = timestamp.saturating_sub(motion.timestamp).as_secs_f64();
        let (x, vx) = decay(motion.velocity.x(), seconds);
        let (y, vy) = decay(motion.velocity.y(), seconds);
        if self.consume_scroll(&motion.path, Point::new(x, y))? {
            motion.timestamp = timestamp;
            motion.velocity = self.scrollable_velocity(&motion.path, Point::new(vx, vy))?;
            if motion.velocity != Point::default() {
                self.spatial.scroll_input.motion = Motion::Inertia(motion);
                self.publish_scroll_demand();
            }
        }
        Ok(())
    }

    fn accepts_scroll(&self, position: Point, delta: Point) -> bool {
        self.accepts_input()
            && self.capture_holder().is_none()
            && finite_point(position)
            && finite_point(delta)
    }

    fn scroll_path_at(&self, position: Point) -> Result<Vec<NodeId>, UiError> {
        if position.x() < 0.0
            || position.y() < 0.0
            || position.x() >= self.spatial.viewport.width()
            || position.y() >= self.spatial.viewport.height()
        {
            return Ok(Vec::new());
        }
        match self.hit_test(position)? {
            Some(target) => self.scroll_ancestors(target),
            None => Ok(Vec::new()),
        }
    }

    fn scroll_ancestors(&self, target: NodeId) -> Result<Vec<NodeId>, UiError> {
        let mut path = Vec::new();
        for node in self.ancestors(target) {
            let node = node?;
            if self.spatial.viewports.contains(node.id.slot) {
                path.push(node.id);
            }
            if self.is_overlay_node(node.id) {
                break;
            }
        }
        Ok(path)
    }

    fn scroll_available(&self, id: NodeId) -> Result<bool, UiError> {
        // A latched path may outlive a row, a viewport, or the viewport's scope.
        Ok(self.contains(id) && self.interaction_available(id)?)
    }

    fn consume_scroll(&mut self, path: &[NodeId], mut delta: Point) -> Result<bool, UiError> {
        let mut changed = false;
        for &id in path {
            if delta == Point::default() {
                break;
            }
            if !self.scroll_available(id)? {
                continue;
            }
            let offset = self.scroll_offset(id)?;
            let max = self.scroll_max_offset(id)?;
            let (x, remaining_x) = consume_axis(offset.x(), max.x(), delta.x());
            let (y, remaining_y) = consume_axis(offset.y(), max.y(), delta.y());
            changed |= self.apply_scroll_offset(id, Point::new(x, y))?;
            delta = Point::new(remaining_x, remaining_y);
        }
        Ok(changed)
    }

    fn scrollable_velocity(&self, path: &[NodeId], velocity: Point) -> Result<Point, UiError> {
        let mut active_x = false;
        let mut active_y = false;
        for &id in path {
            if !self.scroll_available(id)? {
                continue;
            }
            let offset = self.scroll_offset(id)?;
            let max = self.scroll_max_offset(id)?;
            active_x |= can_move(offset.x(), max.x(), velocity.x());
            active_y |= can_move(offset.y(), max.y(), velocity.y());
            if active_x && active_y {
                break;
            }
        }
        Ok(Point::new(
            if active_x { velocity.x() } else { 0.0 },
            if active_y { velocity.y() } else { 0.0 },
        ))
    }

    fn apply_scroll_offset(&mut self, id: NodeId, offset: Point) -> Result<bool, UiError> {
        self.node(id)?;
        let changed = {
            let viewport = self
                .spatial
                .viewports
                .get_mut(id.slot)
                .ok_or(UiError::ScrollUnavailable)?;
            if viewport.offset == offset {
                false
            } else {
                viewport.offset = offset;
                true
            }
        };
        if changed {
            self.scroll_offset_changed();
            if self.has_scroll_observers(id.slot) {
                self.notify_scroll_viewport(id)?;
            }
        }
        Ok(changed)
    }

    fn scroll_geometry_changed(&mut self) {
        self.dirty_paint();
        self.reconcile_scroll();
    }

    fn scroll_offset_changed(&mut self) {
        self.dirty_scroll_placement();
        self.reconcile_scroll();
    }

    fn reconcile_scroll(&mut self) {
        if !self.spatial.overlays.is_empty() && !self.spatial.layout_dirty {
            let _ = self.reposition_active_overlays();
        }
        self.spatial.scroll_input.hover_pending = true;
    }
}

fn padding_size(size: Size, border: Edges<f64>) -> Size {
    Size::new(
        (size.width() - (border.left + border.right)).max(0.0),
        (size.height() - (border.top + border.bottom)).max(0.0),
    )
}

fn finite_point(point: Point) -> bool {
    point.x().is_finite() && point.y().is_finite()
}

fn clamp(offset: Point, max: Point) -> Point {
    let max_x = max.x().max(0.0);
    let max_y = max.y().max(0.0);
    Point::new(offset.x().clamp(0.0, max_x), offset.y().clamp(0.0, max_y))
}

fn consume_axis(offset: f64, max: f64, delta: f64) -> (f64, f64) {
    let to_end = max - offset;
    if delta >= to_end {
        (max, delta - to_end)
    } else if delta <= -offset {
        (0.0, delta + offset)
    } else {
        // The viewport has room for the entire update. Subtracting absolute
        // offsets here would pass floating-point rounding noise to its parent.
        let hi = max.max(0.0);
        ((offset + delta).clamp(0.0, hi), 0.0)
    }
}

fn can_move(offset: f64, max: f64, velocity: f64) -> bool {
    (velocity > MIN_SPEED && offset < max) || (velocity < -MIN_SPEED && offset > 0.0)
}

fn decay(velocity: f64, seconds: f64) -> (f64, f64) {
    if velocity == 0.0 {
        return (0.0, 0.0);
    }
    let until_stop = (velocity.abs() / MIN_SPEED).ln() / DECAY_PER_SECOND;
    let exponent = -DECAY_PER_SECOND * seconds.min(until_stop);
    let distance = -velocity * exponent.exp_m1() / DECAY_PER_SECOND;
    let next = if seconds < until_stop {
        velocity * exponent.exp()
    } else {
        0.0
    };
    (distance, next)
}

fn reveal_axis(low: f64, high: f64, clip_low: f64, clip_high: f64) -> f64 {
    if clip_low >= clip_high {
        return 0.0;
    }
    if high - low > clip_high - clip_low {
        if low > clip_low {
            low - clip_low
        } else {
            (high - clip_high).min(0.0)
        }
    } else if low < clip_low {
        low - clip_low
    } else {
        (high - clip_high).max(0.0)
    }
}
