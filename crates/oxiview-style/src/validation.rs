//! Validates owned style inputs before they enter the layout or painting pipeline.

use crate::{BackgroundGradient, GridPlacement, LayoutStyle, Length, TrackBreadth, TrackSize};
use oxiview_base::Color;

/// A property value outside the supported finite domain.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid value for {property}")]
pub struct StyleError {
    /// The rejected property category.
    pub property: &'static str,
}
fn valid_number(value: f64, negative: bool) -> bool {
    value.is_finite() && value.abs() <= f64::from(f32::MAX) && (negative || value >= 0.0)
}
pub(super) fn valid_color(value: Color) -> bool {
    let [r, g, b, a] = value.to_srgb();
    [r, g, b, a].into_iter().all(f32::is_finite) && (0.0..=1.0).contains(&a)
}
fn length(value: Length, negative: bool, auto: bool) -> bool {
    match value {
        Length::Auto => auto,
        Length::Points(v) | Length::Percent(v) => valid_number(v, negative),
    }
}
fn breadth(value: TrackBreadth, flexible: bool) -> bool {
    match value {
        TrackBreadth::Auto => true,
        TrackBreadth::Points(v) | TrackBreadth::Percent(v) => valid_number(v, false),
        TrackBreadth::Fr(v) => flexible && valid_number(v, false),
    }
}
fn track(value: TrackSize) -> bool {
    match value {
        TrackSize::Auto => true,
        TrackSize::Points(v) | TrackSize::Percent(v) | TrackSize::Fr(v) => valid_number(v, false),
        TrackSize::MinMax(min, max) => breadth(min, false) && breadth(max, true),
    }
}
impl LayoutStyle {
    /// Validates values without modifying or clamping them.
    ///
    /// # Errors
    /// Returns the first invalid property category, including out-of-range dimensions, spacing,
    /// or grid placements.
    pub fn validate(&self) -> Result<(), StyleError> {
        let checks = [
            (
                "dimensions",
                [
                    self.width,
                    self.height,
                    self.min_width,
                    self.min_height,
                    self.max_width,
                    self.max_height,
                    self.flex_basis,
                ]
                .into_iter()
                .all(|v| length(v, false, true)),
            ),
            (
                "margin",
                self.margin
                    .values()
                    .into_iter()
                    .all(|v| length(v, true, true)),
            ),
            (
                "inset",
                self.inset
                    .values()
                    .into_iter()
                    .all(|v| length(v, true, true)),
            ),
            (
                "padding",
                self.padding
                    .values()
                    .into_iter()
                    .all(|v| length(v, false, false)),
            ),
            (
                "gap",
                [self.row_gap, self.column_gap]
                    .into_iter()
                    .all(|v| length(v, false, false)),
            ),
            (
                "border_width",
                self.border_width
                    .values()
                    .into_iter()
                    .all(|v| valid_number(v, false)),
            ),
            (
                "flex_factor",
                [self.flex_grow, self.flex_shrink]
                    .into_iter()
                    .all(|v| valid_number(v, false)),
            ),
            (
                "aspect_ratio",
                self.aspect_ratio
                    .is_none_or(|v| valid_number(v, false) && (v as f32) > 0.0),
            ),
            (
                "grid_tracks",
                [
                    &self.grid_template_columns,
                    &self.grid_template_rows,
                    &self.grid_auto_columns,
                    &self.grid_auto_rows,
                ]
                .into_iter()
                .flatten()
                .copied()
                .all(track),
            ),
            (
                "grid_placement",
                [
                    self.grid_column_start,
                    self.grid_column_end,
                    self.grid_row_start,
                    self.grid_row_end,
                ]
                .into_iter()
                .all(|v| match v {
                    GridPlacement::Auto => true,
                    GridPlacement::Line(v) => v != 0,
                    GridPlacement::Span(v) => v != 0,
                }),
            ),
        ];
        for (property, valid) in checks {
            if !valid {
                return Err(StyleError { property });
            }
        }
        Ok(())
    }
}

fn valid_gradient(gradient: &BackgroundGradient) -> bool {
    let finite_point = |point: oxiview_base::Point| point.x().is_finite() && point.y().is_finite();
    let geometry_valid = match *gradient {
        BackgroundGradient::Linear { angle_deg, .. } => angle_deg.is_finite(),
        BackgroundGradient::Radial {
            start_center,
            start_radius,
            end_center,
            end_radius,
            ..
        } => {
            finite_point(start_center)
                && finite_point(end_center)
                && start_radius.is_finite()
                && start_radius >= 0.0
                && end_radius.is_finite()
                && end_radius >= 0.0
        }
        BackgroundGradient::Sweep {
            center,
            start_angle,
            end_angle,
            ..
        } => {
            finite_point(center)
                && start_angle.is_finite()
                && end_angle.is_finite()
                && start_angle < end_angle
        }
    };
    let stops = gradient.stops();
    geometry_valid
        && stops.len() >= 2
        && stops
            .iter()
            .all(|stop| (0.0..=1.0).contains(&stop.position) && valid_color(stop.color))
        && stops
            .windows(2)
            .all(|pair| pair[0].position <= pair[1].position)
}

impl BackgroundGradient {
    /// Validates gradient geometry and stop ordering without modifying this value.
    ///
    /// # Errors
    /// Returns [`StyleError`] when geometry is nonfinite, radii are negative,
    /// sweep angles are unordered, or stops are invalid.
    pub fn validate(&self) -> Result<(), StyleError> {
        if valid_gradient(self) {
            Ok(())
        } else {
            Err(StyleError {
                property: "gradient",
            })
        }
    }
}

impl crate::Style {
    /// Validates layout, painting, and compositing properties without changing this style.
    ///
    /// # Errors
    /// Returns the first invalid property category in layout, transforms, opacity, or paint
    /// properties.
    pub fn validate(&self) -> Result<(), StyleError> {
        self.layout.validate()?;
        if let Some(gradient) = &self.background_gradient
            && !valid_gradient(gradient)
        {
            return Err(StyleError {
                property: "background_gradient",
            });
        }
        if let Some(gradient) = &self.border_gradient
            && !valid_gradient(gradient)
        {
            return Err(StyleError {
                property: "border_gradient",
            });
        }
        if !self
            .transform
            .coefficients()
            .into_iter()
            .all(f64::is_finite)
        {
            return Err(StyleError {
                property: "transform",
            });
        }
        if ![self.transform_origin.x, self.transform_origin.y]
            .into_iter()
            .all(|axis| matches!(axis, Length::Points(v) | Length::Percent(v) if v.is_finite()))
        {
            return Err(StyleError {
                property: "transform_origin",
            });
        }
        for (property, sigma) in [("blur", self.blur), ("backdrop_blur", self.backdrop_blur)] {
            if !sigma.is_finite() || sigma < 0.0 {
                return Err(StyleError { property });
            }
        }
        if !self.scale.is_finite() || self.scale < 0.0 {
            return Err(StyleError { property: "scale" });
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(StyleError {
                property: "opacity",
            });
        }
        if !self
            .border_radii
            .values()
            .into_iter()
            .all(|v| valid_number(v, false))
        {
            return Err(StyleError {
                property: "border_radii",
            });
        }
        for shadow in &self.box_shadow {
            for (property, value, signed) in [
                ("box_shadow.offset_x", shadow.offset_x, true),
                ("box_shadow.offset_y", shadow.offset_y, true),
                ("box_shadow.blur", shadow.blur, false),
                ("box_shadow.spread", shadow.spread, true),
            ] {
                if !valid_number(value, signed) {
                    return Err(StyleError { property });
                }
            }
        }
        for color in [self.background, self.border_color]
            .into_iter()
            .chain(self.box_shadow.iter().map(|shadow| shadow.color))
        {
            if !valid_color(color) {
                return Err(StyleError { property: "color" });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn style_and_patch_require_finite_transform_coefficients() {
        let singular = Affine::new([0.0, 0.0, 0.0, 1.0, 0.0, -2.0]);
        let mut style = Style {
            transform: singular,
            ..Style::default()
        };
        let mut patch = StylePatch {
            transform: Some(singular),
            ..StylePatch::default()
        };
        assert_eq!(style.validate(), Ok(()));
        assert_eq!(patch.validate(), Ok(()));

        for index in 0..6 {
            for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
                let mut coefficients = Affine::IDENTITY.coefficients();
                coefficients[index] = value;
                style.transform = Affine::new(coefficients);
                patch.transform = Some(style.transform);
                let error = Err(StyleError {
                    property: "transform",
                });
                assert_eq!(style.validate(), error);
                assert_eq!(patch.validate(), error);
            }
        }
    }

    #[test]
    fn rejects_nonfinite_and_negative_interior_values() {
        let mut style = Style::default();
        assert!(style.validate().is_ok());
        style.layout.padding.left = Length::Points(-1.0);
        assert!(style.validate().is_err());
        style.layout.padding.left = Length::Points(0.0);
        style.layout.margin.left = Length::Points(-10.0);
        assert!(style.validate().is_ok());
        style.opacity = f64::NAN;
        assert!(style.validate().is_err());
    }
    #[test]
    fn rejects_invalid_grid_ranges_and_zero_spans() {
        let mut style = LayoutStyle {
            grid_template_columns: vec![TrackSize::MinMax(
                TrackBreadth::Fr(1.0),
                TrackBreadth::Auto,
            )],
            ..LayoutStyle::default()
        };
        assert!(style.validate().is_err());
        style.grid_template_columns = vec![TrackSize::MinMax(
            TrackBreadth::Points(10.0),
            TrackBreadth::Fr(1.0),
        )];
        assert!(style.validate().is_ok());
        style.grid_column_start = GridPlacement::Span(0);
        assert!(style.validate().is_err());
    }
}
