//! Finite continuous and ordinal scales for chart coordinates.

/// One sample in chart domain units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DataPoint {
    /// Horizontal coordinate.
    pub x: f64,
    /// Vertical coordinate.
    pub y: f64,
}
impl DataPoint {
    /// Creates a sample in domain units.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub(super) fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

fn interval((a, b): (f64, f64)) -> (f64, f64) {
    if !a.is_finite() || !b.is_finite() {
        return (0., 1.);
    }
    if a != b {
        return (a, b);
    }
    let margin = (a.abs() * 0.01).max(1.);
    ((a - margin).max(f64::MIN), (a + margin).min(f64::MAX))
}
/// Affine map between two finite, possibly descending intervals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearScale {
    domain: (f64, f64),
    range: (f64, f64),
}
impl LinearScale {
    /// Creates an invertible map, widening constant bounds and replacing invalid bounds.
    pub fn new(domain: (f64, f64), range: (f64, f64)) -> Self {
        Self {
            domain: interval(domain),
            range: interval(range),
        }
    }
    /// Maps a domain coordinate into the display interval.
    pub fn project(&self, value: f64) -> f64 {
        map(value, self.domain, self.range)
    }
    /// Recovers a domain coordinate from a display coordinate.
    pub fn invert(&self, pixel: f64) -> f64 {
        map(pixel, self.range, self.domain)
    }
    /// Returns the effective domain bounds.
    pub fn domain(&self) -> (f64, f64) {
        self.domain
    }
    /// Returns the effective display bounds.
    pub fn range(&self) -> (f64, f64) {
        self.range
    }
}
fn map(v: f64, (a, b): (f64, f64), (c, d): (f64, f64)) -> f64 {
    if !v.is_finite() || v == a {
        return c;
    }
    if v == b {
        return d;
    }
    let t = if (b - a).is_finite() && (v - a).is_finite() {
        (v - a) / (b - a)
    } else {
        (v * 0.5 - a * 0.5) / (b * 0.5 - a * 0.5)
    };
    let result = if (d - c).is_finite() {
        t.mul_add(d - c, c)
    } else {
        (1. - t) * c + t * d
    };
    if result.is_finite() {
        result
    } else if result.is_nan() {
        c
    } else {
        result.signum() * f64::MAX
    }
}
/// Generates ascending 1, 2 or 5 × power-of-ten ticks inside the domain.
pub fn nice_ticks(min: f64, max: f64, count: usize) -> Vec<f64> {
    if count == 0 || !min.is_finite() || !max.is_finite() {
        return Vec::new();
    }
    let (lo, hi) = (min.min(max), max.max(min));
    if hi == lo || count == 1 {
        return vec![lo];
    }
    let count = count.min(4096);
    let n = (count - 1) as f64;
    let span = hi - lo;
    let raw = if span.is_finite() {
        span / n
    } else {
        hi / n - lo / n
    };
    let unit = 10_f64.powf(raw.log10().floor());
    if !unit.is_finite() || unit <= 0. {
        return vec![lo, hi];
    }
    let ratio = raw / unit;
    let step = unit
        * if ratio < 1.5 {
            1.
        } else if ratio < 3.5 {
            2.
        } else if ratio < 7.5 {
            5.
        } else {
            10.
        };
    if !step.is_finite() {
        return vec![lo, hi];
    }
    let start = (lo / step).ceil();
    let mut ticks = Vec::new();
    for i in 0..count * 2 + 2 {
        let tick = (start + i as f64) * step;
        if tick > hi || !tick.is_finite() {
            break;
        }
        if tick >= lo && ticks.last().is_none_or(|v| tick > *v) {
            ticks.push(tick);
        }
    }
    if ticks.is_empty() {
        ticks.push(lo);
    }
    ticks
}
/// Formats a tick with compact decimal SI suffixes.
pub fn format_tick(value: f64) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    if value == 0. {
        return "0".into();
    }
    if value.abs() >= 1e6 {
        format!("{:.1}M", value / 1e6)
    } else if value.abs() >= 1e3 {
        format!("{:.1}k", value / 1e3)
    } else if value.abs() < 0.1 {
        format!("{value:.1e}")
    } else {
        format!("{value:.1}")
    }
}
/// Equal-width category bands with symmetric padding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandScale {
    count: usize,
    scale: LinearScale,
    padding: f64,
}
impl BandScale {
    /// Divides a display interval into bands; padding consumes up to 60% of each slot.
    pub fn new(count: usize, range: (f64, f64), padding_ratio: f64) -> Self {
        Self {
            count,
            scale: LinearScale::new((0., count.max(1) as f64), range),
            padding: if padding_ratio.is_finite() {
                padding_ratio.clamp(0., 0.6)
            } else {
                0.
            },
        }
    }
    /// Returns the lower display coordinate of a band.
    pub fn band_start(&self, index: usize) -> f64 {
        self.band_center(index) - self.band_width() * 0.5
    }
    /// Returns the drawable width in display points.
    pub fn band_width(&self) -> f64 {
        if self.count == 0 {
            0.
        } else {
            (self.scale.project(1.) - self.scale.project(0.))
                .abs()
                .min(f64::MAX)
                * (1. - self.padding)
        }
    }
    /// Returns the midpoint in display points.
    pub fn band_center(&self, index: usize) -> f64 {
        self.scale.project(index as f64 + 0.5)
    }
    /// Identifies the category slot, including its padding, at a display coordinate.
    pub fn index_at(&self, pos: f64) -> Option<usize> {
        let i = self.scale.invert(pos);
        (pos.is_finite() && i >= 0. && i < self.count as f64).then_some(i as usize)
    }
}
pub(super) fn extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let bounds = values
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    interval(bounds)
}
