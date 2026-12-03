//! Cartesian point clouds with nearest-point inspection and domain-space marquee.

use super::{
    ChartLegend, LegendItem,
    legend::Appearance,
    plot::{self, Axes, Gesture},
    scale::extent,
};
use crate::{Error, SeriesPalette};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{View, component};
use oxiview_platform::KeyCode;
use oxiview_reactive::{Signal, memo, signal};
use oxiview_scene::Primitive;
use oxiview_style::{AppearanceMode, linear::LinearPalette};
use std::{collections::BTreeSet, rc::Rc};

/// One labeled scatter mark.
#[derive(Clone, Debug, PartialEq)]
pub struct ScatterPoint {
    /// Horizontal domain coordinate.
    pub x: f64,
    /// Vertical domain coordinate.
    pub y: f64,
    /// Radius in logical points.
    pub radius: f64,
    /// Optional inspection label.
    pub label: Option<String>,
}
impl ScatterPoint {
    /// Creates an unlabeled mark with a 4.5-point radius.
    pub fn new(x: f64, y: f64) -> Self {
        Self {
            x,
            y,
            radius: 4.5,
            label: None,
        }
    }
    fn radius(&self) -> f64 {
        if self.radius.is_finite() {
            self.radius.max(0.)
        } else {
            4.5
        }
    }
}
/// Named collection of scatter marks.
#[must_use]
#[derive(Clone, Debug, PartialEq)]
pub struct ScatterSeries {
    /// Stable series key.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Ordered series data.
    pub points: Vec<ScatterPoint>,
    slot: Option<usize>,
}
impl ScatterSeries {
    /// Creates a named series using its ordinal palette slot.
    pub fn new(id: impl Into<String>, name: impl Into<String>, points: Vec<ScatterPoint>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            points,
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
type Index = (usize, usize);
/// Focusable scatter plot with marquee selection and linked point inspection.
#[must_use]
#[derive(Clone, Debug)]
pub struct ScatterChart {
    series: Vec<ScatterSeries>,
    label: String,
    appearance: Appearance,
    region: Option<Signal<Option<Rect>>>,
    hover: Option<Signal<Option<Index>>>,
    legend: bool,
}
impl ScatterChart {
    /// Creates a plot of named point collections.
    pub fn new(series: Vec<ScatterSeries>) -> Self {
        Self {
            series,
            label: "Scatter chart".into(),
            appearance: None,
            region: None,
            hover: None,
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

    /// Publishes the marquee rectangle in domain units.
    #[must_use = "use the configured builder"]
    pub fn selected_region(mut self, value: Signal<Option<Rect>>) -> Self {
        self.region = Some(value);
        self
    }

    /// Shares original (series, point) indices for inspection.
    #[must_use = "use the configured builder"]
    pub fn hovered_point(mut self, value: Signal<Option<(usize, usize)>>) -> Self {
        self.hover = Some(value);
        self
    }

    /// Controls series visibility pills.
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
        let region = plot::state(self.region, None)?;
        let hover = plot::state(self.hover, None)?;
        let hidden = signal(BTreeSet::new())?;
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
        let data = Rc::new(self.series);
        let source = data.clone();
        let visible = memo(move || {
            let hidden = hidden.get()?;
            let ids = source
                .iter()
                .enumerate()
                .filter(|(_, s)| !hidden.contains(&s.id))
                .flat_map(|(i, s)| {
                    s.points
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.x.is_finite() && p.y.is_finite())
                        .map(move |(j, _)| (i, j))
                })
                .collect::<Vec<_>>();
            let x = extent(ids.iter().map(|&(i, j)| source[i].points[j].x));
            let y = extent(ids.iter().map(|&(i, j)| source[i].points[j].y));
            Ok(Rc::new(Cloud { ids, x, y }))
        })?;
        let marks = data.clone();
        let canvas = plot::surface(self.label, self.appearance, move |size, p| {
            Ok(visible
                .get()?
                .draw(&marks, size, p, region.get()?, hover.get()?))
        });
        let hits = data.clone();
        let canvas = plot::pointer(canvas, move |g, size| {
            let Ok(cloud) = visible.get() else { return };
            let axes = cloud.axes(size);
            match g {
                Gesture::Hover(p) | Gesture::Start(p) => {
                    let _ = hover.set_if_changed(cloud.hit(&hits, axes, p));
                }
                Gesture::Drag(a, b) | Gesture::End(a, b) => {
                    if a != b {
                        let _ =
                            region.set_if_changed(Some(plot::rect(axes.domain(a), axes.domain(b))));
                    }
                }
                Gesture::Leave | Gesture::Cancel => {
                    let _ = hover.set(None);
                }
            }
        });
        let canvas = plot::keyboard(canvas, move |key| {
            if key == KeyCode::Escape {
                let _ = region.set(None);
                let _ = hover.set(None);
                return;
            }
            if let (Ok(cloud), Ok(current)) = (visible.get(), hover.get()) {
                let i = current.and_then(|id| cloud.ids.iter().position(|&k| k == id));
                let next = if key == KeyCode::ArrowLeft {
                    i.map_or(cloud.ids.len().saturating_sub(1), |n| n.saturating_sub(1))
                } else {
                    i.map_or(0, |n| (n + 1).min(cloud.ids.len().saturating_sub(1)))
                };
                let _ = hover.set(cloud.ids.get(next).copied());
            }
        })?;
        Ok(root.child(canvas).child(plot::readout(move || {
            Ok(visible.get()?.inspect(&data, region.get()?, hover.get()?))
        })))
    }
}
#[derive(PartialEq)]
struct Cloud {
    ids: Vec<Index>,
    x: (f64, f64),
    y: (f64, f64),
}
fn contains(region: Rect, p: &ScatterPoint) -> bool {
    let [l, t, r, b] = region.edges();
    (l..=r).contains(&p.x) && (t..=b).contains(&p.y)
}
impl Cloud {
    fn axes(&self, size: Size) -> Axes {
        Axes::new(size, self.x, self.y)
    }
    fn hit(&self, data: &[ScatterSeries], axes: Axes, target: Point) -> Option<Index> {
        self.ids
            .iter()
            .filter_map(|&(i, j)| {
                let p = &data[i].points[j];
                let pos = axes.point(p.x, p.y);
                let d = (pos.x() - target.x()).hypot(pos.y() - target.y());
                (d <= p.radius().max(6.)).then_some((d, (i, j)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }
    fn draw(
        &self,
        data: &[ScatterSeries],
        size: Size,
        p: LinearPalette,
        region: Option<Rect>,
        hover: Option<Index>,
    ) -> Vec<Primitive> {
        let axes = self.axes(size);
        let mut out = axes.grid(p);
        let colors = SeriesPalette::for_palette(p);
        if let Some(region) = region {
            let [l, t, r, b] = region.edges();
            out.push(plot::fill(
                plot::rect(axes.point(l, t), axes.point(r, b)),
                plot::tint(p.accent, 0.16),
            ));
        }
        for &(i, j) in &self.ids {
            let v = &data[i].points[j];
            let pos = axes.point(v.x, v.y);
            let radius = v.radius();
            if hover == Some((i, j)) || region.is_some_and(|r| contains(r, v)) {
                out.push(plot::dot(pos, radius + 2., p.text_primary));
            }
            out.push(plot::dot(
                pos,
                radius,
                colors.color(data[i].slot.unwrap_or(i)),
            ));
        }
        out
    }
    fn inspect(
        &self,
        data: &[ScatterSeries],
        region: Option<Rect>,
        hover: Option<Index>,
    ) -> String {
        if let Some(r) = region {
            let (mut n, mut x, mut y) = (0_usize, 0., 0.);
            for &(i, j) in &self.ids {
                let v = &data[i].points[j];
                if contains(r, v) {
                    n += 1;
                    let w = 1. / n as f64;
                    x = x * (1. - w) + v.x * w;
                    y = y * (1. - w) + v.y * w;
                }
            }
            if n == 0 {
                return "Selected 0".into();
            }
            return format!("Selected {n}   Centroid ({x:.2}, {y:.2})");
        }
        if let Some((i, j)) = hover.filter(|id| self.ids.contains(id)) {
            let s = &data[i];
            let p = &s.points[j];
            return format!(
                "{}   ({}, {})",
                p.label.as_deref().unwrap_or(&s.name),
                p.x,
                p.y
            );
        }
        format!("{} points", self.ids.len())
    }
}
