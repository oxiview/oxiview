//! Line-series styling, threshold annotations and shared inspection state.

use super::DataPoint;
use oxiview_reactive::Signal;
/// Shared horizontal inspection coordinate in data units.
pub type ChartCrosshair = Signal<Option<f64>>;
/// Interpolation between consecutive samples.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum CurveInterpolation {
    /// Connect samples with straight segments.
    #[default]
    Linear,
    /// Join samples with monotone cubic Hermite segments.
    MonotoneCubic,
}
/// Named stream of Cartesian samples and its drawing style.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ChartSeries {
    /// Stable visibility key.
    pub id: String,
    /// Series label.
    pub name: String,
    /// Source samples in domain units.
    pub points: Vec<DataPoint>,
    pub(super) slot: Option<usize>,
    pub(super) width: f64,
    pub(super) area: bool,
    pub(super) dash: bool,
}
impl ChartSeries {
    /// Creates a series with a two-point stroke and an ordinal palette slot.
    pub fn new(id: impl Into<String>, name: impl Into<String>, points: Vec<DataPoint>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            points,
            slot: None,
            width: 2.,
            area: false,
            dash: false,
        }
    }
    /// Overrides the ordinal categorical color.
    #[must_use = "use the configured builder"]
    pub fn color_slot(mut self, value: usize) -> Self {
        self.slot = Some(value);
        self
    }

    /// Sets stroke width in logical points.
    #[must_use = "use the configured builder"]
    pub fn stroke_width(mut self, value: f64) -> Self {
        self.width = if value.is_finite() { value.max(0.) } else { 2. };
        self
    }

    /// Fills the area beneath the curve.
    #[must_use = "use the configured builder"]
    pub fn area_fill(mut self, value: bool) -> Self {
        self.area = value;
        self
    }

    /// Uses a dashed stroke.
    #[must_use = "use the configured builder"]
    pub fn dashed(mut self, value: bool) -> Self {
        self.dash = value;
        self
    }
}
/// Semantic color of a horizontal threshold.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum ReferenceTone {
    /// Informational threshold.
    #[default]
    Accent,
    /// Warning threshold.
    Warning,
    /// Error threshold.
    Error,
}
/// Labeled horizontal reference in Y-domain units.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ReferenceLine {
    pub(super) y: f64,
    pub(super) label: String,
    pub(super) tone: ReferenceTone,
}
impl ReferenceLine {
    /// Marks the supplied Y coordinate.
    pub fn horizontal(y: f64, label: impl Into<String>) -> Self {
        Self {
            y,
            label: label.into(),
            tone: ReferenceTone::Accent,
        }
    }
    /// Chooses the semantic threshold ink.
    #[must_use = "use the configured builder"]
    pub fn tone(mut self, value: ReferenceTone) -> Self {
        self.tone = value;
        self
    }
}
