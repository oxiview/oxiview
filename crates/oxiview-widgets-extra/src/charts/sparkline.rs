//! Compact resize-aware inline trends in line, area or column form.

use super::{DataPoint, LinearScale, curve::Curve, legend::Appearance, plot, scale::extent};
use crate::{Error, SeriesPalette, canvas::ui, theme};
use oxiview_base::{Point, Size};
use oxiview_core::{NodeSemantics, SemanticRole, View, component, node};
use oxiview_reactive::Signal;
use oxiview_scene::StrokeStyle;
use oxiview_style::{AppearanceMode, Length, Style};

/// Mark used to display an inline trend.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum SparklineKind {
    /// Continuous stroke.
    #[default]
    Line,
    /// Stroke with a translucent fill.
    Area,
    /// Discrete columns rising from zero.
    Columns,
}
/// Inline trend backed by fixed or streaming samples.
#[derive(Clone, Debug)]
#[must_use]
pub struct Sparkline {
    values: Vec<f64>,
    source: Option<Signal<Vec<f64>>>,
    label: String,
    appearance: Appearance,
    kind: SparklineKind,
    size: Size,
    slot: usize,
    endpoints: bool,
}
impl Sparkline {
    /// Creates a 120 × 28 logical-point trend.
    pub fn new(values: Vec<f64>) -> Self {
        Self {
            values,
            source: None,
            label: "Sparkline".into(),
            appearance: None,
            kind: Default::default(),
            size: Size::new(120., 28.),
            slot: 0,
            endpoints: false,
        }
    }
    /// Subscribes to a stream of replacement sample vectors.
    pub fn reactive(values: Signal<Vec<f64>>) -> Self {
        Self {
            source: Some(values),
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

    /// Sets the inline mark type.
    #[must_use = "use the configured builder"]
    pub fn kind(mut self, value: SparklineKind) -> Self {
        self.kind = value;
        self
    }

    /// Sets the preferred dimensions in logical points.
    #[must_use = "use the configured builder"]
    pub fn size(mut self, value: Size) -> Self {
        if value.width().is_finite() && value.height().is_finite() {
            self.size = Size::new(value.width().max(0.), value.height().max(0.));
        }
        self
    }

    /// Selects the categorical ink.
    #[must_use = "use the configured builder"]
    pub fn color_slot(mut self, value: usize) -> Self {
        self.slot = value;
        self
    }

    /// Marks the minimum, maximum and final samples.
    #[must_use = "use the configured builder"]
    pub fn show_endpoints(mut self, value: bool) -> Self {
        self.endpoints = value;
        self
    }

    /// Builds the retained chart.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let values = plot::state(self.source, self.values)?;
        let mut style = Style::default();
        style.layout.width = Length::Points(self.size.width());
        style.layout.height = Length::Points(self.size.height());
        style.layout.flex_shrink = 0.;
        let view = node()
            .style(style)
            .semantics(NodeSemantics::new(SemanticRole::Region, self.label))
            .on_setup(|t, _| theme::install_theme(t).map(|_| ()));
        Ok(ui::scene(view, self.appearance, move |size, p| {
            let series = values.with(|v| {
                v.iter()
                    .enumerate()
                    .filter(|(_, y)| y.is_finite())
                    .map(|(i, y)| DataPoint::new(i as f64, *y))
                    .collect::<Vec<_>>()
            })?;
            let mut out = vec![];
            if series.is_empty() {
                return Ok(out);
            }
            let x = LinearScale::new(
                extent(series.iter().map(|p| p.x)),
                (3., (size.width() - 3.).max(4.)),
            );
            let zero = (self.kind == SparklineKind::Columns).then_some(0.);
            let y = LinearScale::new(
                extent(series.iter().map(|p| p.y).chain(zero)),
                ((size.height() - 3.).max(4.), 3.),
            );
            let points = series
                .iter()
                .map(|p| Point::new(x.project(p.x), y.project(p.y)))
                .collect::<Vec<_>>();
            let colors = SeriesPalette::for_palette(p);
            let ink = colors.color(self.slot);
            match self.kind {
                SparklineKind::Columns => {
                    let half = (size.width() / series.len() as f64 * 0.35).min(3.);
                    for p in &points {
                        out.push(plot::fill(
                            plot::rect(
                                Point::new(p.x() - half, y.project(0.)),
                                Point::new(p.x() + half, p.y()),
                            ),
                            ink,
                        ));
                    }
                }
                _ => {
                    let curve = Curve {
                        interpolation: Default::default(),
                        stroke: StrokeStyle::round(1.5),
                        ink,
                        area: (self.kind == SparklineKind::Area)
                            .then(|| colors.fill_tint(self.slot, 0.2)),
                    };
                    curve.draw(&mut out, &points, y.range().0)?;
                }
            }
            if self.endpoints {
                let cmp = |a: &&Point, b: &&Point| a.y().total_cmp(&b.y());
                for point in [
                    points.iter().min_by(cmp),
                    points.iter().max_by(cmp),
                    points.last(),
                ]
                .into_iter()
                .flatten()
                {
                    out.push(plot::dot(*point, 2., ink));
                }
            }
            Ok(out)
        }))
    }
}
