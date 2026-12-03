//! Streaming line and area plot with linked inspection and a captured zoom brush.

use super::{
    ChartCrosshair, ChartSeries, CurveInterpolation, LegendItem, ReferenceLine,
    legend::{self, Appearance, Hidden},
    line_frame::Frame,
    plot::{self, Gesture},
};
use crate::{Error, canvas::ui};
use oxiview_base::Rect;
use oxiview_core::{View, component, node, show};
use oxiview_platform::KeyCode;
use oxiview_reactive::{Signal, effect, signal};
use oxiview_style::{AppearanceMode, linear::TypeRole};
use std::{collections::BTreeSet, rc::Rc};

/// Reactive Cartesian plot with optional area fills and horizontal zoom.
#[derive(Clone, Debug)]
#[must_use]
pub struct LineChart {
    initial: Vec<ChartSeries>,
    series: Option<Signal<Vec<ChartSeries>>>,
    appearance: Appearance,
    label: String,
    interpolation: CurveInterpolation,
    budget: usize,
    hidden: Option<Hidden>,
    cross: Option<ChartCrosshair>,
    zoom: Option<Signal<Option<(f64, f64)>>>,
    references: Vec<ReferenceLine>,
    bounds: Option<(f64, f64)>,
    legend: bool,
    readout: bool,
}
impl LineChart {
    /// Plots a fixed collection of series.
    pub fn new(series: Vec<ChartSeries>) -> Self {
        Self {
            initial: series,
            series: None,
            appearance: None,
            label: "Line chart".into(),
            interpolation: Default::default(),
            budget: 640,
            hidden: None,
            cross: None,
            zoom: None,
            references: Vec::new(),
            bounds: None,
            legend: true,
            readout: true,
        }
    }
    /// Tracks replacement or in-place updates of the series signal.
    pub fn reactive(series: Signal<Vec<ChartSeries>>) -> Self {
        Self {
            series: Some(series),
            ..Self::new(Vec::new())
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

    /// Chooses the curve drawn between consecutive samples.
    #[must_use = "use the configured builder"]
    pub fn interpolation(mut self, value: CurveInterpolation) -> Self {
        self.interpolation = value;
        self
    }

    /// Limits rendered samples per visible series to at least three.
    #[must_use = "use the configured builder"]
    pub fn max_points(mut self, value: usize) -> Self {
        self.budget = value.max(3);
        self
    }

    /// Shares the legend visibility set.
    #[must_use = "use the configured builder"]
    pub fn hidden_series(mut self, value: Signal<BTreeSet<String>>) -> Self {
        self.hidden = Some(value);
        self
    }

    /// Links horizontal inspection in X-domain units.
    #[must_use = "use the configured builder"]
    pub fn crosshair_x(mut self, value: ChartCrosshair) -> Self {
        self.cross = Some(value);
        self
    }

    /// Enables drag-to-zoom and shares the visible X-domain interval.
    #[must_use = "use the configured builder"]
    pub fn zoom_domain(mut self, value: Signal<Option<(f64, f64)>>) -> Self {
        self.zoom = Some(value);
        self
    }

    /// Adds labeled horizontal thresholds.
    #[must_use = "use the configured builder"]
    pub fn reference_lines(mut self, value: Vec<ReferenceLine>) -> Self {
        self.references = value;
        self
    }

    /// Overrides the vertical data domain.
    #[must_use = "use the configured builder"]
    pub fn y_bounds(mut self, value: Option<(f64, f64)>) -> Self {
        self.bounds = value;
        self
    }

    /// Controls series visibility pills.
    #[must_use = "use the configured builder"]
    pub fn show_legend(mut self, value: bool) -> Self {
        self.legend = value;
        self
    }

    /// Controls the inspection and summary strip.
    #[must_use = "use the configured builder"]
    pub fn show_readout(mut self, value: bool) -> Self {
        self.readout = value;
        self
    }

    /// Builds the retained chart.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let series = plot::state(self.series, self.initial)?;
        let hidden = plot::state(self.hidden, BTreeSet::new())?;
        let cross = plot::state(self.cross, None)?;
        let brush = signal(None::<(f64, f64)>)?;
        let zoom = self.zoom;
        let frame = signal(None::<Rc<Frame>>)?;
        effect(move || {
            let domain = zoom.map(|s| s.get()).transpose()?.flatten();
            let hidden = hidden.get()?;
            frame.set(Some(Rc::new(series.with(|s| {
                Frame::new(s, &hidden, domain, self.bounds, self.budget)
            })?)))
        })?;
        let appearance = self.appearance;
        let mut root = plot::column();
        if self.legend {
            let items = signal(Vec::new())?;
            effect(move || {
                items.set_if_changed(series.with(|ss| {
                    ss.iter()
                        .enumerate()
                        .map(|(i, s)| LegendItem::new(&s.id, &s.name, s.slot.unwrap_or(i)))
                        .collect()
                })?)?;
                Ok(())
            })?;
            root = root.child(legend::live(items, hidden, appearance));
        }
        if let Some(domain) = zoom {
            let active = signal(false)?;
            effect(move || {
                active.set_if_changed(domain.get()?.is_some())?;
                Ok(())
            })?;
            root = root.child(show(active, move || {
                Ok(ui::button("Reset Zoom", move || {
                    let _ = domain.set(None);
                    let _ = cross.set(None);
                }))
            }));
        }
        for line in self.references.iter().filter(|r| r.y.is_finite()) {
            root = root.child(ui::label(
                format!("{}  {}", line.label, line.y),
                TypeRole::TabularSm,
                "extra-muted",
            ));
        }
        let surface = plot::surface(self.label, appearance, move |size, p| {
            match frame.get()? {
                Some(f) => f.draw(size, p, self.interpolation, &self.references),
                None => Ok(Vec::new()),
            }
        })
        .child(ui::scene(
            node().style(ui::layer_style()),
            appearance,
            move |size, p| {
                let mut marks = Vec::new();
                if let Some(f) = frame.get()? {
                    let axes = f.axes(size);
                    let (bottom, top) = axes.y.range();
                    if let Some(x) = cross.get()?.filter(|x| x.is_finite()) {
                        let x = axes.x.project(x);
                        marks.push(plot::fill(Rect::new(x, top, x + 1., bottom), p.accent));
                    }
                    if let Some((a, b)) = brush.get()? {
                        marks.push(plot::fill(
                            Rect::new(a.min(b), top, a.max(b), bottom),
                            plot::tint(p.accent, 0.2),
                        ));
                    }
                }
                Ok(marks)
            },
        ));
        let surface = interactions(surface, frame, cross, brush, zoom)?;
        root = root.child(surface);
        if self.readout {
            root = root.child(plot::readout(move || {
                let x = cross.get()?;
                Ok(frame.get()?.map_or_else(String::new, |f| f.readout(x)))
            }));
        }
        Ok(root)
    }
}

fn interactions(
    surface: View,
    frame: Signal<Option<Rc<Frame>>>,
    cross: ChartCrosshair,
    brush: Signal<Option<(f64, f64)>>,
    zoom: Option<Signal<Option<(f64, f64)>>>,
) -> Result<View, oxiview_core::UiError> {
    let surface = plot::pointer(surface, move |gesture, size| {
        let Ok(Some(f)) = frame.get() else { return };
        let axes = f.axes(size);
        match gesture {
            Gesture::Start(p) => {
                if zoom.is_some() {
                    let _ = brush.set(Some((p.x(), p.x())));
                }
                let _ = cross.set_if_changed(Some(axes.domain(p).x()));
            }
            Gesture::Hover(p) => {
                let _ = cross.set_if_changed(Some(axes.domain(p).x()));
            }
            Gesture::Drag(a, b) if brush.get().is_ok_and(|b| b.is_some()) => {
                let _ = brush.set(Some((a.x(), b.x())));
            }
            Gesture::End(a, b) if brush.get().is_ok_and(|b| b.is_some()) => {
                let _ = brush.set(None);
                if let Some(z) = zoom
                    && (a.x() - b.x()).abs() >= 8.
                {
                    let (a, b) = (axes.domain(a).x(), axes.domain(b).x());
                    if a != b {
                        let _ = z.set(Some((a.min(b), a.max(b))));
                    }
                }
            }
            Gesture::Leave | Gesture::Cancel => {
                let _ = brush.set(None);
                let _ = cross.set(None);
            }
            _ => {}
        }
    });
    plot::keyboard(surface, move |key| {
        if key == KeyCode::Escape {
            if let Some(z) = zoom {
                let _ = z.set(None);
            }
            let _ = brush.set(None);
            let _ = cross.set(None);
        } else if let (Ok(Some(f)), Ok(x)) = (frame.get(), cross.get()) {
            let _ = cross.set_if_changed(f.step(x, key == KeyCode::ArrowRight));
        }
    })
}
