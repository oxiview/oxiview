//! Finite range normalization, nearest-stop selection and keyboard increments.

use oxiview_core::NumericSemantics;
use std::ops::RangeInclusive;

#[derive(Clone, Copy)]
pub(super) struct Scale {
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) step: Option<f64>,
}

impl Scale {
    pub(super) fn new(range: RangeInclusive<f64>) -> Self {
        let (a, b) = range.into_inner();
        let (min, max) = match (a.is_finite(), b.is_finite()) {
            (true, true) => (a.min(b), a.max(b)),
            (true, false) => (a, a),
            (false, true) => (b, b),
            _ => (0., 0.),
        };
        Self {
            min,
            max,
            step: None,
        }
    }

    pub(super) fn numeric(self, raw: f64) -> NumericSemantics {
        NumericSemantics::new(self.snap(raw)).range(self.min, self.max)
    }

    pub(super) fn fraction(self, value: f64) -> f64 {
        let span = self.max - self.min;
        if span == 0. {
            0.
        } else if span.is_finite() {
            (value - self.min) / span
        } else {
            (value * 0.5 - self.min * 0.5) / (self.max * 0.5 - self.min * 0.5)
        }
    }

    pub(super) fn at(self, fraction: f64) -> f64 {
        let t = fraction.clamp(0., 1.);
        let span = self.max - self.min;
        let raw = if t == 1. {
            self.max
        } else if span.is_finite() {
            span.mul_add(t, self.min)
        } else {
            (1. - t) * self.min + t * self.max
        };
        self.snap(raw)
    }

    pub(super) fn snap(self, raw: f64) -> f64 {
        if raw.is_nan() || raw <= self.min {
            return self.min;
        }
        if raw >= self.max {
            return self.max;
        }
        let Some(step) = self.step else { return raw };
        let index = self.step_index(raw, step);
        // A step smaller than the representable spacing cannot improve this value.
        if !index.is_finite() {
            return raw;
        }
        let stop = index
            .round()
            .mul_add(step, self.min)
            .clamp(self.min, self.max);
        if self.max - raw < (stop - raw).abs() {
            self.max
        } else {
            stop
        }
    }

    fn step_index(self, value: f64, step: f64) -> f64 {
        let offset = value - self.min;
        if offset.is_finite() {
            offset / step
        } else {
            value / step - self.min / step
        }
    }

    pub(super) fn increment(self, current: f64, count: f64) -> f64 {
        let current = self.snap(current);
        if let Some(step) = self.step {
            let index = self.step_index(current, step);
            // The maximum may be a partial step beyond the last regular stop.
            let index = if current == self.max && count < 0. {
                index.ceil()
            } else {
                index.round()
            };
            if index.is_finite() {
                return self.snap((index + count).mul_add(step, self.min));
            }
            return self.snap(step.mul_add(count, current));
        }
        self.at(self.fraction(current) + count / 100.)
    }
}
