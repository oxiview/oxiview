//! Compiles node-local background geometry and palette-dependent stops from a version 1 theme.

use super::{color, into_table, no_unknown_keys, number, reference, required};
use crate::theme::{GradientGeometry, GradientRule, ThemeError, Tokens};
use oxiview_base::Point;
use toml::{Table, Value as Toml};

pub(super) fn parse(
    value: Toml,
    prefix: &str,
    tokens: &Tokens,
) -> Result<Option<GradientRule>, ThemeError> {
    if value.as_str() == Some("none") {
        return Ok(None);
    }
    let mut table = into_table(value, prefix)?;
    let geometry = geometry(&mut table, prefix)?;
    let stops_key = format!("{prefix}.stops");
    let Toml::Array(entries) = required(&mut table, "stops", &stops_key)? else {
        return Err(ThemeError::new(
            stops_key,
            "expected an array of gradient stops",
        ));
    };
    if entries.len() < 2 {
        return Err(ThemeError::new(
            stops_key,
            "expected at least two gradient stops",
        ));
    }
    let mut stops = Vec::with_capacity(entries.len());
    for (index, entry) in entries.into_iter().enumerate() {
        let key = format!("{stops_key}.{index}");
        let mut stop = into_table(entry, &key)?;
        let at_key = format!("{key}.at");
        let at = number(
            required(&mut stop, "at", &at_key)?,
            &at_key,
            |at| (0.0..=1.0).contains(&at),
            "expected a stop position between zero and one",
        )?;
        if stops.last().is_some_and(|(previous, _)| *previous > at) {
            return Err(ThemeError::new(
                at_key,
                "gradient stops must be in nondecreasing order",
            ));
        }
        let color_key = format!("{key}.color");
        let ink = reference(
            required(&mut stop, "color", &color_key)?,
            &color_key,
            &tokens.colors,
            "color",
            color,
        )?;
        no_unknown_keys(stop, &key)?;
        stops.push((at, ink));
    }
    no_unknown_keys(table, prefix)?;
    Ok(Some(GradientRule { geometry, stops }))
}

fn geometry(table: &mut Table, prefix: &str) -> Result<GradientGeometry, ThemeError> {
    let kind = table.remove("kind");
    let invalid_kind =
        || ThemeError::new(format!("{prefix}.kind"), "expected linear, radial or sweep");
    let kind = kind.as_ref().map_or(Ok("linear"), |value| {
        value.as_str().ok_or_else(invalid_kind)
    })?;
    match kind {
        "linear" => Ok(GradientGeometry::Linear {
            angle_deg: scalar(table, prefix, "angle", "expected a finite angle in degrees")?,
        }),
        "radial" => Ok(GradientGeometry::Radial {
            start_center: point(table, prefix, "start_center")?,
            start_radius: radius(table, prefix, "start_radius")?,
            end_center: point(table, prefix, "end_center")?,
            end_radius: radius(table, prefix, "end_radius")?,
        }),
        "sweep" => {
            let center = point(table, prefix, "center")?;
            let radians = "expected a finite angle in radians";
            let start_angle = scalar(table, prefix, "start_angle", radians)?;
            let end_angle = scalar(table, prefix, "end_angle", radians)?;
            if end_angle <= start_angle {
                return Err(ThemeError::new(
                    format!("{prefix}.end_angle"),
                    "expected an angle greater than start_angle",
                ));
            }
            Ok(GradientGeometry::Sweep {
                center,
                start_angle,
                end_angle,
            })
        }
        _ => Err(invalid_kind()),
    }
}

fn scalar(table: &mut Table, prefix: &str, field: &str, message: &str) -> Result<f64, ThemeError> {
    let key = format!("{prefix}.{field}");
    number(required(table, field, &key)?, &key, f64::is_finite, message)
}

fn radius(table: &mut Table, prefix: &str, field: &str) -> Result<f64, ThemeError> {
    let key = format!("{prefix}.{field}");
    number(
        required(table, field, &key)?,
        &key,
        |v| v.is_finite() && v >= 0.0,
        "expected a finite nonnegative radius in logical points",
    )
}

fn point(table: &mut Table, prefix: &str, field: &str) -> Result<Point, ThemeError> {
    let key = format!("{prefix}.{field}");
    let invalid = || ThemeError::new(&key, "expected a pair of finite logical coordinates [x, y]");
    let Toml::Array(pair) = required(table, field, &key)? else {
        return Err(invalid());
    };
    let [x, y]: [Toml; 2] = pair.try_into().map_err(|_| invalid())?;
    let coordinate = |value| {
        number(
            value,
            &key,
            f64::is_finite,
            "expected a finite logical coordinate",
        )
    };
    Ok(Point::new(coordinate(x)?, coordinate(y)?))
}
