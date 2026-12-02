//! Interruptible FLIP motion in logical window points, sampled on the window thread.
//! Each axis retains its scalar curve across handoffs to preserve instantaneous velocity.

use oxiview_base::{Affine, Point, Rect, Size};
use oxiview_style::motion::{Motion, MotionError, MotionSpec};
use std::time::Duration;

pub(super) struct FlipSource {
    rect: Rect,
    running: Option<FrozenChannels>,
}

pub(super) struct FlipFlight {
    channels: FrozenChannels,
    origin: Option<Duration>,
    last: Rect,
}

// The curve clock freezes while a shared key has no owner. Reanchoring it at
// the destination's layout turn keeps the first sample identical to the last
// displayed sample even across a one-frame gap.
struct FrozenChannels {
    curves: Box<[Channel; 4]>,
    time: Duration,
}

struct Channel {
    motion: Motion,
    scale: f64,
    offset: f64,
}

impl FlipSource {
    pub(super) fn resting(rect: Rect) -> Self {
        Self {
            rect,
            running: None,
        }
    }

    pub(super) fn moving(&self) -> bool {
        self.running.is_some()
    }

    pub(super) fn play(
        self,
        last: Rect,
        spec: MotionSpec,
        at: Option<Duration>,
    ) -> Result<FlipFlight, MotionError> {
        let [left, top, width, height] = components(self.rect);
        let target = components(last);
        let scale_source = self.running.is_some() || (width > 0.0 && height > 0.0);
        let mut channels = match self.running {
            Some(channels) => channels,
            None => FrozenChannels {
                curves: Box::new([
                    Channel::new(left)?,
                    Channel::new(top)?,
                    Channel::new(width)?,
                    Channel::new(height)?,
                ]),
                time: Duration::ZERO,
            },
        };
        if !scale_source || target[2] <= 0.0 || target[3] <= 0.0 {
            // A collapsed endpoint has no usable scale. Translate the final-sized box.
            channels.curves[2] = Channel::new(target[2])?;
            channels.curves[3] = Channel::new(target[3])?;
        }
        for (curve, value) in channels.curves.iter_mut().zip(target) {
            curve.retarget(value, spec, channels.time)?;
        }
        Ok(FlipFlight {
            channels,
            origin: at,
            last,
        })
    }
}

impl FlipFlight {
    pub(super) fn anchor(&mut self, at: Duration) {
        self.origin.get_or_insert(at);
    }

    pub(super) fn sample(&self, at: Option<Duration>, target: Rect) -> (Rect, bool) {
        let time = self.curve_time(at);
        let samples = self.channels.curves.each_ref().map(|c| c.sample(time));
        if !samples.iter().any(|&(_, active)| active) {
            return (target, false);
        }
        let mut values = samples.map(|(value, _)| value);
        if target != self.last {
            let scale = projection_scale(self.last, target);
            let from = components(self.last);
            let to = components(target);
            for i in 0..4 {
                values[i] = (values[i] - from[i]).mul_add(scale[i], to[i]);
            }
        }
        let [x, y, width, height] = values;
        // A spring can overshoot a small target extent. Clamp at zero so it
        // never mirrors the content while crossing that boundary.
        let size = Size::new(width.max(0.0), height.max(0.0));
        (Rect::from_origin_size(Point::new(x, y), size), true)
    }

    pub(super) fn capture(
        mut self,
        at: Option<Duration>,
        target: Rect,
        presented: Option<Rect>,
    ) -> FlipSource {
        let (sample, active) = self.sample(at, target);
        let rect = presented.unwrap_or(sample);
        let time = self.curve_time(at);
        FlipSource {
            rect,
            running: active.then(|| {
                if self.last != target || rect != sample {
                    let scale = projection_scale(self.last, target);
                    let values = components(rect);
                    for (i, curve) in self.channels.curves.iter_mut().enumerate() {
                        curve.rebase(values[i], scale[i], time);
                    }
                }
                self.channels.time = time;
                self.channels
            }),
        }
    }

    fn curve_time(&self, at: Option<Duration>) -> Duration {
        let elapsed = at
            .zip(self.origin)
            .map_or(Duration::ZERO, |(now, origin)| now.saturating_sub(origin));
        self.channels.time.saturating_add(elapsed)
    }
}

impl Channel {
    fn new(value: f64) -> Result<Self, MotionError> {
        Ok(Self {
            motion: Motion::new(value)?,
            scale: 1.0,
            offset: 0.0,
        })
    }

    fn sample(&self, time: Duration) -> (f64, bool) {
        let sample = self.motion.sample(time);
        (sample.value.mul_add(self.scale, self.offset), sample.active)
    }

    // Keep the solver's velocity in its original units. A shared handoff across
    // a changed projection applies the same scale to positions and velocities.
    fn rebase(&mut self, visible: f64, scale: f64, time: Duration) {
        self.scale *= scale;
        self.offset = (-self.motion.sample(time).value).mul_add(self.scale, visible);
    }

    fn retarget(
        &mut self,
        target: f64,
        spec: MotionSpec,
        time: Duration,
    ) -> Result<(), MotionError> {
        if self.scale == 0.0 {
            *self = Self::new(self.offset)?;
        }
        let mut spec = spec;
        if let MotionSpec::Spring(spring) = &mut spec {
            spring.position_epsilon /= self.scale;
            spring.velocity_epsilon /= self.scale;
        }
        self.motion
            .retarget((target - self.offset) / self.scale, spec, time)
    }
}

fn projection_scale(last: Rect, target: Rect) -> [f64; 4] {
    let size = last.size();
    let current = target.size();
    let ratio = |from, to| if from > 0.0 { to / from } else { 1.0 };
    let x = ratio(size.width(), current.width());
    let y = ratio(size.height(), current.height());
    [x, y, x, y]
}

/// Maps the last box onto the first in coordinates relative to the last box's top left.
pub(in crate::ui) fn inverse_box(first: Rect, last: Rect) -> Affine {
    let [x, y, width, height] = components(first);
    let [left, top, last_width, last_height] = components(last);
    let (sx, sy) = if last_width > 0.0 && last_height > 0.0 {
        (width / last_width, height / last_height)
    } else {
        (1.0, 1.0)
    };
    Affine::new([sx, 0.0, 0.0, sy, x - left, y - top])
}

fn components(rect: Rect) -> [f64; 4] {
    let origin = rect.origin();
    let size = rect.size();
    [origin.x(), origin.y(), size.width(), size.height()]
}
