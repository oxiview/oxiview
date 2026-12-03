//! Shared time projection for scene bars, labels and pointer hit testing.

use super::{FlameLayout, FlameSpan, FlameTrace, Point, Rect, Size};

pub(super) struct FrameWindow {
    pub(super) start: f64,
    pub(super) duration: f64,
    depth: usize,
    direction: FlameLayout,
    height: f64,
    focus_depth: usize,
}
impl FrameWindow {
    pub(super) fn new(
        trace: &FlameTrace,
        focus: Option<&str>,
        direction: FlameLayout,
        height: f64,
    ) -> Self {
        let focused = focus
            .and_then(|id| trace.index(id))
            .map(|i| &trace.spans[i])
            .filter(|s| s.duration_us > 0.);
        Self {
            start: focused.map_or(0., |s| s.start_us),
            duration: focused.map_or(trace.total_duration_us(), |s| s.duration_us),
            depth: trace.max_depth(),
            direction,
            height,
            focus_depth: focused.map_or(0, |s| s.depth),
        }
    }
    pub(super) fn ancestor(&self, s: &FlameSpan) -> bool {
        s.depth < self.focus_depth
            && s.start_us <= self.start
            && s.end() >= self.start + self.duration
    }
    pub(super) fn rect(&self, s: &FlameSpan, size: Size) -> Rect {
        if self.duration <= 0. || size.width() <= 0. {
            return Rect::default();
        }
        let norm =
            |t: f64| ((t - self.start).max(0.).min(self.duration) / self.duration) * size.width();
        let l = norm(s.start_us);
        let r = norm(s.end());
        let d = if self.direction == FlameLayout::IcicleTopDown {
            s.depth
        } else {
            self.depth - s.depth
        };
        let t = d as f64 * self.height;
        Rect::new(l, t, (r - 1.).max(l), t + self.height - 1.)
    }
    pub(super) fn contains(&self, s: &FlameSpan, size: Size, p: Point) -> bool {
        let [l, t, r, b] = self.rect(s, size).edges();
        p.x() >= l && p.x() < r && p.y() >= t && p.y() < b
    }
}
pub(super) fn time(us: f64) -> String {
    if us >= 1e6 {
        format!("{:.2} s", us / 1e6)
    } else if us >= 1000. {
        format!("{:.2} ms", us / 1000.)
    } else {
        format!("{us:.2} µs")
    }
}
pub(super) fn percent(value: f64, total: f64) -> f64 {
    if total > 0. { value / total * 100. } else { 0. }
}
