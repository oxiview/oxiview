//! Samples compatible gradient geometry and stops for declared state transitions.

use super::{Mixer, Property};
use oxiview_base::{Color, Point};
use oxiview_style::{BackgroundGradient, GradientStop};

impl<F: FnMut(Property, f64, f64) -> f64> Mixer<F> {
    pub(super) fn gradient(
        &mut self,
        slot: usize,
        result: &mut Option<BackgroundGradient>,
        from: Option<&BackgroundGradient>,
        to: Option<&BackgroundGradient>,
    ) {
        let (Some(a), Some(b)) = (from.or(to), to.or(from)) else {
            return;
        };
        let gradient = result.get_or_insert_with(|| a.clone());
        let Some(stops) = self.gradient_geometry(slot, gradient, a) else {
            return;
        };
        let (a, b) = (a.stops(), b.stops());
        let (Some(last_a), Some(last_b)) = (a.last(), b.last()) else {
            return;
        };
        // Repeating the last stop leaves the endpoint's gradient unchanged.
        stops.resize(a.len().max(b.len()), *last_b);
        let mut previous = 0.0;
        let mut at_start = true;
        let mut at_target = true;
        for (index, stop) in stops.iter_mut().enumerate() {
            let source = a.get(index).unwrap_or(last_a);
            let target = b.get(index).unwrap_or(last_b);
            // Overshoot on a spring or live splice can bring adjacent stops together.
            stop.position = self
                .number(
                    Property("gradient_position", index, slot),
                    source.position,
                    target.position,
                    0.0,
                    1.0,
                )
                .max(previous);
            previous = stop.position;
            let start_color = if from.is_some() {
                source.color
            } else {
                transparent(source.color)
            };
            let target_color = if to.is_some() {
                target.color
            } else {
                transparent(target.color)
            };
            let color_field = if slot == 0 {
                "gradient_color"
            } else {
                "border_gradient_color"
            };
            stop.color = self.indexed_color(color_field, index, start_color, target_color);
            at_start &= stop == source;
            at_target &= stop == target;
        }
        if at_target {
            stops.truncate(b.len());
        } else if at_start {
            stops.truncate(a.len());
        }
        if to.is_none() && stops.iter().all(|stop| stop.color.to_srgb()[3] == 0.0) {
            *result = None;
        }
    }

    fn gradient_geometry<'a>(
        &mut self,
        slot: usize,
        to: &'a mut BackgroundGradient,
        from: &BackgroundGradient,
    ) -> Option<&'a mut Vec<GradientStop>> {
        use BackgroundGradient::{Linear, Radial, Sweep};

        match (to, from) {
            (
                Linear { angle_deg, stops },
                Linear {
                    angle_deg: start, ..
                },
            ) => {
                *angle_deg =
                    self.gradient_scalar("gradient_angle", slot, *start, *angle_deg, f64::MIN);
                Some(stops)
            }
            (
                Radial {
                    start_center,
                    start_radius,
                    end_center,
                    end_radius,
                    stops,
                },
                Radial {
                    start_center: inner,
                    start_radius: inner_radius,
                    end_center: outer,
                    end_radius: outer_radius,
                    ..
                },
            ) => {
                *start_center =
                    self.gradient_point("gradient_start_center", slot, *inner, *start_center);
                *end_center = self.gradient_point("gradient_end_center", slot, *outer, *end_center);
                *start_radius = self.gradient_scalar(
                    "gradient_start_radius",
                    slot,
                    *inner_radius,
                    *start_radius,
                    0.0,
                );
                *end_radius = self.gradient_scalar(
                    "gradient_end_radius",
                    slot,
                    *outer_radius,
                    *end_radius,
                    0.0,
                );
                Some(stops)
            }
            (
                Sweep {
                    center,
                    start_angle,
                    end_angle,
                    stops,
                },
                Sweep {
                    center: origin,
                    start_angle: start,
                    end_angle: end,
                    ..
                },
            ) => {
                *center = self.gradient_point("gradient_center", slot, *origin, *center);
                *end_angle = self.gradient_scalar(
                    "gradient_end_angle",
                    slot,
                    *end,
                    *end_angle,
                    f64::MIN.next_up(),
                );
                *start_angle = self
                    .gradient_scalar("gradient_start_angle", slot, *start, *start_angle, f64::MIN)
                    .min(end_angle.next_down());
                Some(stops)
            }
            _ => None,
        }
    }

    fn gradient_scalar(
        &mut self,
        field: &'static str,
        slot: usize,
        from: f64,
        to: f64,
        min: f64,
    ) -> f64 {
        self.number(Property(field, slot, 0), from, to, min, f64::MAX)
    }

    fn gradient_point(
        &mut self,
        field: &'static str,
        slot: usize,
        from: Point,
        to: Point,
    ) -> Point {
        Point::new(
            self.number(
                Property(field, slot, 0),
                from.x(),
                to.x(),
                f64::MIN,
                f64::MAX,
            ),
            self.number(
                Property(field, slot, 1),
                from.y(),
                to.y(),
                f64::MIN,
                f64::MAX,
            ),
        )
    }
}

fn transparent(color: Color) -> Color {
    let [r, g, b, _] = color.to_srgb();
    Color::from_srgb([r, g, b, 0.0])
}
