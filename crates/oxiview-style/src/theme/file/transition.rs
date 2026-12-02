//! Compiles role and state transition declarations into deterministic motion specifications.

use super::{Table, ThemeError, Toml, no_unknown_keys, number, required};
use crate::motion::{Easing, MotionSpec, Spring};
use std::{f64::consts::TAU, time::Duration};

pub(super) fn parse(value: Toml, key: &str) -> Result<Option<MotionSpec>, ThemeError> {
    if value.as_str() == Some("none") {
        return Ok(None);
    }
    let Toml::Table(mut table) = value else {
        return Err(ThemeError::new(
            key,
            "expected 'none' or a transition table",
        ));
    };
    let spec = if let Some(preset) = table.remove("spring") {
        if preset.as_str() != Some("snappy") {
            return Err(ThemeError::new(
                format!("{key}.spring"),
                "expected 'snappy'",
            ));
        }
        MotionSpec::Spring(spring(220.0, 0.82, key)?)
    } else if table.contains_key("response_ms") || table.contains_key("damping_ratio") {
        let response = positive_parameter(&mut table, key, "response_ms")?;
        let ratio = positive_parameter(&mut table, key, "damping_ratio")?;
        MotionSpec::Spring(spring(response, ratio, key)?)
    } else {
        let duration_key = format!("{key}.duration_ms");
        let duration = duration(
            required(&mut table, "duration_ms", &duration_key)?,
            &duration_key,
        )?;
        let easing_key = format!("{key}.easing");
        let easing = easing(required(&mut table, "easing", &easing_key)?, &easing_key)?;
        MotionSpec::Timed { duration, easing }
    };
    no_unknown_keys(table, key)?;
    Ok(Some(spec))
}

fn duration(value: Toml, key: &str) -> Result<Duration, ThemeError> {
    let invalid = || {
        ThemeError::new(
            key,
            "expected a finite nonnegative duration in milliseconds within range",
        )
    };
    match value {
        Toml::Integer(ms) => u64::try_from(ms)
            .map(Duration::from_millis)
            .map_err(|_| invalid()),
        Toml::Float(ms) if ms >= 0.0 => {
            Duration::try_from_secs_f64(ms / 1000.0).map_err(|_| invalid())
        }
        _ => Err(invalid()),
    }
}

fn easing(value: Toml, key: &str) -> Result<Easing, ThemeError> {
    match value.as_str() {
        Some("linear") => return Ok(Easing::Linear),
        Some("ease-in") => return Ok(Easing::EaseIn),
        Some("ease-out") => return Ok(Easing::EaseOut),
        Some("ease-in-out") => return Ok(Easing::EaseInOut),
        _ => {}
    }
    let invalid = || {
        ThemeError::new(
            key,
            "expected linear, ease-in, ease-out, ease-in-out or [x1, y1, x2, y2]",
        )
    };
    let Toml::Array(points) = value else {
        return Err(invalid());
    };
    let [x1, y1, x2, y2]: [Toml; 4] = points.try_into().map_err(|_| invalid())?;
    let coordinate = |value| {
        number(
            value,
            key,
            f64::is_finite,
            "expected finite Bezier control points",
        )
    };
    Easing::cubic_bezier([
        coordinate(x1)?,
        coordinate(y1)?,
        coordinate(x2)?,
        coordinate(y2)?,
    ])
    .map_err(|error| ThemeError::new(key, error.to_string()))
}

fn positive_parameter(table: &mut Table, prefix: &str, name: &str) -> Result<f64, ThemeError> {
    let key = format!("{prefix}.{name}");
    number(
        required(table, name, &key)?,
        &key,
        |value| value.is_finite() && value > 0.0,
        "expected a finite positive spring parameter",
    )
}

fn spring(response_ms: f64, damping_ratio: f64, key: &str) -> Result<Spring, ThemeError> {
    // With unit mass, the natural angular frequency is 2π / response in seconds.
    let omega = (1000.0 * TAU) / response_ms;
    let stiffness = omega * omega;
    if !stiffness.is_finite() || stiffness == 0.0 {
        return Err(ThemeError::new(
            format!("{key}.response_ms"),
            "spring stiffness exceeds the numeric range",
        ));
    }
    let damping = 2.0 * omega * damping_ratio;
    if !damping.is_finite() || damping * 0.5 == 0.0 || stiffness / damping == 0.0 {
        return Err(ThemeError::new(
            format!("{key}.damping_ratio"),
            "spring damping exceeds the numeric range",
        ));
    }
    Ok(Spring {
        stiffness,
        damping,
        ..Spring::default()
    })
}
