//! Native retained charts, linked inspection, continuous and categorical scales, and decimation.

mod bar;
mod curve;
mod decimate;
mod donut;
mod legend;
mod line;
mod line_frame;
mod plot;
mod scale;
mod scatter;
mod series;
mod sparkline;

pub use bar::{BarChart, BarMode, BarOrientation, BarSeries};
pub use decimate::{decimate_lttb, decimate_min_max};
pub use donut::{DonutChart, DonutSlice};
pub use legend::{ChartLegend, LegendItem};
pub use line::LineChart;
pub use scale::{BandScale, DataPoint, LinearScale, format_tick, nice_ticks};
pub use scatter::{ScatterChart, ScatterPoint, ScatterSeries};
pub use series::{ChartCrosshair, ChartSeries, CurveInterpolation, ReferenceLine, ReferenceTone};
pub use sparkline::{Sparkline, SparklineKind};
