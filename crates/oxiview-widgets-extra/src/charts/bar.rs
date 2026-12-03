//! Grouped and diverging stacked categorical bars.

use super::{
    BandScale, ChartLegend, LegendItem, LinearScale,
    legend::{Appearance, Hidden},
    plot::{self, Gesture},
};
use crate::{Error, SeriesPalette};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{View, component};
use oxiview_reactive::Signal;
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{AppearanceMode, linear::LinearPalette};
use std::{collections::BTreeSet, rc::Rc};
/// Named values in category order.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct BarSeries {
    /// Stable series key.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Ordered series data.
    pub values: Vec<f64>,
    slot: Option<usize>,
}
impl BarSeries {
    /// Creates a named series using its ordinal palette slot.
    pub fn new(id: impl Into<String>, name: impl Into<String>, values: Vec<f64>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            values,
            slot: None,
        }
    }
    /// Overrides the ordinal categorical color.
    #[must_use = "use the configured builder"]
    pub fn color_slot(mut self, slot: usize) -> Self {
        self.slot = Some(slot);
        self
    }
}
/// How series share the value axis.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum BarMode {
    /// Side-by-side series.
    #[default]
    Grouped,
    /// Accumulate positive and negative values separately.
    Stacked,
}
/// Direction of the value axis.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum BarOrientation {
    /// Categories run left to right.
    #[default]
    Vertical,
    /// Categories run top to bottom.
    Horizontal,
}
/// Interactive categorical comparison with live stacking and selection.
#[must_use]
#[derive(Clone, Debug)]
pub struct BarChart {
    categories: Vec<String>,
    series: Vec<BarSeries>,
    label: String,
    appearance: Appearance,
    mode: BarMode,
    live: Option<Signal<BarMode>>,
    orientation: BarOrientation,
    selected: Option<Signal<Option<usize>>>,
    hidden: Option<Hidden>,
    legend: bool,
}
impl BarChart {
    /// Pairs category labels with each series in input order.
    pub fn new(categories: Vec<String>, series: Vec<BarSeries>) -> Self {
        Self {
            categories,
            series,
            label: "Bar chart".into(),
            appearance: None,
            mode: BarMode::Grouped,
            live: None,
            orientation: BarOrientation::Vertical,
            selected: None,
            hidden: None,
            legend: true,
        }
    }
    /// Sets the accessible plot label.
    #[must_use = "use the configured builder"]
    pub fn label(mut self, value: impl Into<String>) -> Self {
        self.label = value.into();
        self
    }
    /// Tracks the application's window appearance.
    #[must_use = "use the configured builder"]
    pub fn appearance(mut self, value: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(value);
        self
    }

    /// Sets a fixed comparison mode.
    #[must_use = "use the configured builder"]
    pub fn bar_mode(mut self, value: BarMode) -> Self {
        self.mode = value;
        self.live = None;
        self
    }
    /// Tracks grouped or stacked display mode.
    #[must_use = "use the configured builder"]
    pub fn reactive_mode(mut self, value: Signal<BarMode>) -> Self {
        self.live = Some(value);
        self
    }

    /// Sets the direction of the value axis.
    #[must_use = "use the configured builder"]
    pub fn orientation(mut self, value: BarOrientation) -> Self {
        self.orientation = value;
        self
    }

    /// Shares the inspected category index.
    #[must_use = "use the configured builder"]
    pub fn selected_category(mut self, value: Signal<Option<usize>>) -> Self {
        self.selected = Some(value);
        self
    }

    /// Shares the legend visibility set.
    #[must_use = "use the configured builder"]
    pub fn hidden_series(mut self, value: Signal<BTreeSet<String>>) -> Self {
        self.hidden = Some(value);
        self
    }

    /// Controls the series visibility pills.
    #[must_use = "use the configured builder"]
    pub fn show_legend(mut self, value: bool) -> Self {
        self.legend = value;
        self
    }

    /// Builds the retained chart.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let hidden = plot::state(self.hidden, Default::default())?;
        let selected = plot::state(self.selected, None)?;
        let mode = plot::state(self.live, self.mode)?;
        let mut root = plot::column();
        if self.legend {
            let items = self
                .series
                .iter()
                .enumerate()
                .map(|(i, s)| LegendItem::new(&s.id, &s.name, s.slot.unwrap_or(i)))
                .collect();
            let mut legend = ChartLegend::new(items, hidden);
            if let Some(a) = self.appearance {
                legend = legend.appearance(a);
            }
            root = root.child(legend.view());
        }
        let n = self.categories.len();
        let orientation = self.orientation;
        let data = Rc::new(self.series);
        let bars = data.clone();
        let canvas = plot::surface(self.label, self.appearance, move |size, p| {
            let hidden = hidden.get()?;
            let visible = bars
                .iter()
                .enumerate()
                .filter(|(_, s)| !hidden.contains(&s.id))
                .collect::<Vec<_>>();
            Ok(Geometry::new(n, size, orientation).draw(&visible, mode.get()?, selected.get()?, p))
        });
        let canvas = plot::pointer(canvas, move |g, size| {
            if let Gesture::Hover(p) | Gesture::Start(p) | Gesture::End(_, p) = g {
                let geom = Geometry::new(n, size, orientation);
                let _ = selected.set_if_changed(geom.bands.index_at(
                    if orientation == BarOrientation::Vertical {
                        p.x()
                    } else {
                        p.y()
                    },
                ));
            }
        });
        let canvas = plot::keyboard(canvas, move |k| plot::step(selected, n, k))?;
        Ok(root.child(canvas).child(plot::readout(move || {
            let Some(i) = selected.get()?.filter(|&i| i < n) else {
                return Ok("Select a category".into());
            };
            let hidden = hidden.get()?;
            let mut parts = vec![self.categories[i].clone()];
            let mut total = 0.;
            for s in data.iter().filter(|s| !hidden.contains(&s.id)) {
                if let Some(v) = value(s, i) {
                    parts.push(format!("{} {v}", s.name));
                    total += v;
                }
            }
            parts.push(format!("Total {total}"));
            Ok(parts.join("   "))
        })))
    }
}
fn value(series: &BarSeries, i: usize) -> Option<f64> {
    series.values.get(i).copied().filter(|v| v.is_finite())
}
struct Geometry {
    bands: BandScale,
    count: usize,
    orientation: BarOrientation,
    length: f64,
}
impl Geometry {
    fn new(count: usize, size: Size, orientation: BarOrientation) -> Self {
        let (w, h) = if orientation == BarOrientation::Vertical {
            (size.width(), size.height())
        } else {
            (size.height(), size.width())
        };
        Self {
            count,
            orientation,
            bands: BandScale::new(count, (8., (w - 8.).max(9.)), 0.2),
            length: (h - 8.).max(9.),
        }
    }
    fn rect(&self, a: f64, b: f64, c: f64, d: f64) -> Rect {
        if self.orientation == BarOrientation::Vertical {
            plot::rect(Point::new(a, c), Point::new(b, d))
        } else {
            plot::rect(Point::new(c, a), Point::new(d, b))
        }
    }
    fn draw(
        &self,
        series: &[(usize, &BarSeries)],
        mode: BarMode,
        selected: Option<usize>,
        p: LinearPalette,
    ) -> Vec<Primitive> {
        let mut out = vec![];
        if series.is_empty() {
            return out;
        }
        let magnitude = series
            .iter()
            .flat_map(|(_, s)| s.values.iter().take(self.count))
            .copied()
            .filter(|v| v.is_finite())
            .map(f64::abs)
            .fold(0., f64::max);
        let divisor = if magnitude > 1e150 { magnitude } else { 1. };
        let scaled = |s: &BarSeries, i| value(s, i).map(|v| v / divisor);
        let (mut lo, mut hi) = (0_f64, 0_f64);
        for i in 0..self.count {
            let (mut neg, mut pos) = (0., 0.);
            for (_, s) in series {
                let v = scaled(s, i).unwrap_or(0.);
                if mode == BarMode::Stacked {
                    neg += v.min(0.);
                    pos += v.max(0.);
                } else {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
            lo = lo.min(neg);
            hi = hi.max(pos);
        }
        let range = if self.orientation == BarOrientation::Vertical {
            (self.length, 8.)
        } else {
            (8., self.length)
        };
        let scale = LinearScale::new((lo, hi), range);
        let colors = SeriesPalette::for_palette(p);
        for i in 0..self.count {
            let a = self.bands.band_start(i);
            let w = self.bands.band_width();
            if selected == Some(i) {
                out.push(plot::fill(
                    self.rect(a, a + w, 8., self.length),
                    p.accent_container,
                ));
            }
            let (mut neg, mut pos) = (0., 0.);
            for (j, (index, s)) in series.iter().enumerate() {
                let Some(v) = scaled(s, i) else { continue };
                let (start, width, base) = match mode {
                    BarMode::Grouped => {
                        let width = w / series.len() as f64;
                        (a + j as f64 * width, width, 0.)
                    }
                    BarMode::Stacked => {
                        let acc = if v < 0. { &mut neg } else { &mut pos };
                        let base = *acc;
                        *acc += v;
                        (a, w, base)
                    }
                };
                let r = self.rect(
                    start,
                    start + width,
                    scale.project(base),
                    scale.project(base + v),
                );
                out.push(plot::fill(r, colors.color(s.slot.unwrap_or(*index))));
                if selected == Some(i) {
                    out.push(Primitive::Stroke(
                        r,
                        Default::default(),
                        1.,
                        Brush::Solid(p.text_primary),
                    ));
                }
            }
        }
        out
    }
}
