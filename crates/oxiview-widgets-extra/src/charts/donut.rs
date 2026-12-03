//! Selectable annular and pie charts with cubic sectors and a retained breakdown.

use super::{
    legend::{Appearance, pill_face, swatch},
    plot::{self, Gesture},
};
use crate::{Error, SeriesPalette, canvas::ui};
use oxiview_base::{PathCommand, Point, Size};
use oxiview_core::{Action, NodeSemantics, SemanticRole, View, component, node};

use oxiview_reactive::{ReactiveError, Signal, signal};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{
    Alignment, AppearanceMode, ContentAlignment, FlexDirection, Length, Style,
    linear::{LinearPalette, TypeRole},
};
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    rc::Rc,
};
/// Named nonnegative contribution to a whole.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct DonutSlice {
    /// Stable slice key.
    pub id: String,
    /// Breakdown label.
    pub label: String,
    /// Slice weight. Only finite positive values contribute area.
    pub value: f64,
    slot: Option<usize>,
}
impl DonutSlice {
    /// Creates a slice in clockwise breakdown order.
    pub fn new(id: impl Into<String>, label: impl Into<String>, value: f64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value,
            slot: None,
        }
    }
    /// Overrides the ordinal categorical color.
    #[must_use = "use the configured builder"]
    pub fn color_slot(mut self, value: usize) -> Self {
        self.slot = Some(value);
        self
    }
}
/// Interactive part-to-whole plot and keyboard-accessible breakdown.
#[derive(Clone, Debug)]
#[must_use]
pub struct DonutChart {
    slices: Vec<DonutSlice>,
    ratio: f64,
    selected: Option<Signal<Option<usize>>>,
    label: String,
    appearance: Appearance,
    title: String,
}
impl DonutChart {
    /// Creates an annular chart with a 62% hole.
    pub fn new(slices: Vec<DonutSlice>) -> Self {
        Self {
            slices,
            ratio: 0.62,
            selected: None,
            label: "Donut chart".into(),
            appearance: None,
            title: "Total".into(),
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

    /// Sets the hole fraction, from zero (pie) to 0.82.
    #[must_use = "use the configured builder"]
    pub fn inner_radius_ratio(mut self, value: f64) -> Self {
        self.ratio = if value.is_finite() {
            value.clamp(0., 0.82)
        } else {
            0.62
        };
        self
    }

    /// Shares the selected slice index.
    #[must_use = "use the configured builder"]
    pub fn selected_slice(mut self, value: Signal<Option<usize>>) -> Self {
        self.selected = Some(value);
        self
    }

    /// Sets the idle center heading.
    #[must_use = "use the configured builder"]
    pub fn center_title(mut self, value: impl Into<String>) -> Self {
        self.title = value.into();
        self
    }

    /// Builds the retained chart.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let selected = plot::state(self.selected, None)?;
        let hover = signal(None)?;
        let pie = Rc::new(Pie::new(self.slices, self.ratio));
        let draw = pie.clone();
        let canvas = plot::surface(self.label, self.appearance, move |size, p| {
            draw.draw(size, p, hover.get()?.or(selected.get()?))
        });
        let center = pie.clone();
        let heading = self.title;
        let title = ui::label("", TypeRole::HeadlineMd, "extra-text").bind_text(move || {
            let i = hover.get()?.or(selected.get()?);
            Ok(i.and_then(|i| center.slices.get(i))
                .map_or_else(|| heading.clone(), |s| s.label.clone()))
        });
        let center = pie.clone();
        let value = plot::readout(move || {
            if let Some(i) = hover.get()?.or(selected.get()?)
                && let Some(s) = center.slices.get(i)
            {
                return Ok(format!("{} · {:.1}%", weight(s), center.share(i) * 100.));
            }
            Ok(center.total.to_string())
        });
        let mut style = ui::layer_style();
        style.layout.flex_direction = FlexDirection::Column;
        style.layout.align_items = Alignment::Center;
        style.layout.justify_content = ContentAlignment::Center;
        // The percentage-sized label layer belongs to the plot, excluding its legend.
        let canvas = canvas
            .style_patch(oxiview_style::StylePatch::layout(
                oxiview_style::LayoutPatch {
                    position: Some(oxiview_style::Position::Relative),
                    ..Default::default()
                },
            ))
            .child(node().style(style).child(title).child(value));
        let hits = pie.clone();
        let canvas = plot::pointer(canvas, move |g, size| match g {
            Gesture::Hover(p) => {
                let _ = hover.set_if_changed(hits.hit(size, p));
            }
            Gesture::Start(p) => {
                let i = hits.hit(size, p);
                let _ = hover.set(None);
                let _ = selected.set(i);
            }
            Gesture::Leave | Gesture::Cancel => {
                let _ = hover.set(None);
            }
            _ => {}
        });
        let n = pie.slices.len();
        let canvas = plot::keyboard(canvas, move |k| {
            let _ = hover.set(None);
            plot::step(selected, n, k);
        })?;
        let mut list = Style::default();
        list.layout.flex_direction = FlexDirection::Column;
        list.layout.row_gap = Length::Points(4.);
        let mut rows = node().style(list);
        for (i, s) in pie.slices.iter().enumerate() {
            let name = format!("{}  {}  {:.1}%", s.label, weight(s), pie.share(i) * 100.);
            let semantics = name.clone();
            rows = rows.child(
                pill_face()
                    .bind_semantics(move || {
                        Ok(Some(
                            NodeSemantics::new(SemanticRole::Button, &semantics)
                                .with_selected(selected.get()? == Some(i)),
                        ))
                    })
                    .on_action(Action::new("select", "Select slice"), move |_, _, _| {
                        let _ = hover.set(None);
                        let _ = selected.set(Some(i));
                    })
                    .activate_with("select")
                    .child(swatch(s.slot.unwrap_or(i), self.appearance))
                    .child(ui::label(name, TypeRole::TabularSm, "extra-text")),
            );
        }
        let mut left = Style::default();
        left.layout.flex_direction = FlexDirection::Column;
        left.layout.flex_grow = 1.;
        left.layout.flex_basis = Length::Points(0.);
        left.layout.min_width = Length::Points(0.);
        left.layout.height = Length::Percent(1.);
        let mut body_row = Style::default();
        body_row.layout.flex_grow = 1.;
        body_row.layout.min_height = Length::Points(0.);
        body_row.layout.align_items = Alignment::Center;
        body_row.layout.column_gap = Length::Points(12.);
        body_row.layout.padding = oxiview_style::Edges::all(Length::Points(8.));
        Ok(plot::column().child(
            node()
                .style(body_row)
                .child(node().style(left).child(canvas))
                .child(rows),
        ))
    }
}
fn weight(s: &DonutSlice) -> f64 {
    if s.value.is_finite() {
        s.value.max(0.)
    } else {
        0.
    }
}
struct Pie {
    slices: Vec<DonutSlice>,
    ends: Vec<f64>,
    ratio: f64,
    total: f64,
}
impl Pie {
    fn new(slices: Vec<DonutSlice>, ratio: f64) -> Self {
        let max = slices.iter().map(weight).fold(0., f64::max);
        let sum = if max > 0. {
            slices.iter().map(|s| weight(s) / max).sum()
        } else {
            0.
        };
        let mut end = 0.;
        let ends = slices
            .iter()
            .map(|s| {
                if sum > 0. {
                    end += weight(s) / max / sum;
                }
                end.min(1.)
            })
            .collect();
        Self {
            total: slices.iter().map(weight).sum(),
            slices,
            ends,
            ratio,
        }
    }
    fn start(&self, i: usize) -> f64 {
        i.checked_sub(1).map_or(0., |j| self.ends[j])
    }
    fn share(&self, i: usize) -> f64 {
        self.ends[i] - self.start(i)
    }
    fn circle(size: Size) -> (Point, f64) {
        (
            Point::new(size.width() * 0.5, size.height() * 0.5),
            (size.width().min(size.height()) * 0.5 - 8.).max(0.),
        )
    }
    fn hit(&self, size: Size, p: Point) -> Option<usize> {
        let (center, r) = Self::circle(size);
        let dx = p.x() - center.x();
        let dy = p.y() - center.y();
        let distance = dx.hypot(dy);
        if r <= 0. || distance < r * self.ratio || distance > r + 3. {
            return None;
        }
        let phase = (dy.atan2(dx) + FRAC_PI_2).rem_euclid(TAU) / TAU;
        let i = self.ends.partition_point(|&end| end <= phase);
        (i < self.ends.len()).then_some(i)
    }
    fn draw(
        &self,
        size: Size,
        p: LinearPalette,
        selected: Option<usize>,
    ) -> Result<Vec<Primitive>, ReactiveError> {
        let (center, r) = Self::circle(size);
        let colors = SeriesPalette::for_palette(p);
        let mut out = vec![];
        for (i, s) in self.slices.iter().enumerate() {
            if self.share(i) <= 0. || r <= 0. {
                continue;
            }
            let a = self.start(i) * TAU - FRAC_PI_2;
            let b = self.ends[i] * TAU - FRAC_PI_2;
            let outer = if selected == Some(i) { r + 3. } else { r };
            let mut commands = vec![PathCommand::MoveTo(polar(center, outer, a))];
            arc(&mut commands, center, outer, a, b);
            commands.push(PathCommand::LineTo(polar(center, r * self.ratio, b)));
            if self.ratio > 0. {
                arc(&mut commands, center, r * self.ratio, b, a);
            }
            commands.push(PathCommand::Close);
            out.push(Primitive::FillPath(
                plot::path(commands)?,
                Default::default(),
                Brush::Solid(colors.color(s.slot.unwrap_or(i))),
            ));
        }
        Ok(out)
    }
}
fn polar(c: Point, r: f64, a: f64) -> Point {
    Point::new(c.x() + r * a.cos(), c.y() + r * a.sin())
}
fn arc(commands: &mut Vec<PathCommand>, c: Point, r: f64, start: f64, end: f64) {
    let n = ((end - start).abs() / FRAC_PI_2).ceil().max(1.) as usize;
    let step = (end - start) / n as f64;
    let tangent = 4. / 3. * (step / 4.).tan() * r;
    for i in 0..n {
        let a = start + i as f64 * step;
        let b = a + step;
        let p = polar(c, r, a);
        let q = polar(c, r, b);
        commands.push(PathCommand::CubicTo(
            Point::new(p.x() - a.sin() * tangent, p.y() + a.cos() * tangent),
            Point::new(q.x() + b.sin() * tangent, q.y() - b.cos() * tangent),
            q,
        ));
    }
}
