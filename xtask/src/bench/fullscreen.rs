//! Validates the single-session M10 Metal measurement before baseline comparison.
use super::{Result, native};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(super) const METRIC: &str = "fullscreen_input_to_pixel_ms";
const SAMPLES: usize = 120;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stage {
    samples: usize,
    p50_ms: f64,
    p95_ms: f64,
    max_ms: f64,
    p95_frames: f64,
    submit_p50_ms: f64,
    submit_p95_ms: f64,
    submit_max_ms: f64,
    paint_submit_p50_ms: f64,
    paint_submit_p95_ms: f64,
    paint_submit_max_ms: f64,
    pass: bool,
}

impl Stage {
    fn valid(&self, refresh: f64) -> bool {
        self.samples == SAMPLES
            && 0.0 <= self.p50_ms
            && self.p50_ms <= self.p95_ms
            && self.p95_ms <= self.max_ms
            && 0.0 <= self.submit_p50_ms
            && self.submit_p50_ms <= self.submit_p95_ms
            && self.submit_p95_ms <= self.submit_max_ms
            && 0.0 <= self.paint_submit_p50_ms
            && self.paint_submit_p50_ms <= self.paint_submit_p95_ms
            && self.paint_submit_p95_ms <= self.paint_submit_max_ms
            && self.p95_frames >= 0.0
            && (self.p95_frames - self.p95_ms / refresh).abs() <= 1e-9
            && self.pass == (self.paint_submit_p95_ms <= refresh)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    policy: String,
    samples: usize,
    refresh_interval_ms: f64,
    compositor_offset_ms: f64,
    windowed: Stage,
    fullscreen: Stage,
    fullscreen_vs_windowed_p95_ms: f64,
    pixel_gate: String,
    pass: bool,
}

pub(super) fn parse(text: &str, code: Option<i32>) -> Result<native::Measurement> {
    let report: Report =
        serde_json::from_str(text).map_err(|e| format!("invalid fullscreen latency JSON: {e}"))?;
    let refresh = report.refresh_interval_ms;
    if report.policy != "continuous_window"
        || report.samples != SAMPLES
        || refresh <= 0.0
        || report.compositor_offset_ms < 0.0
        || !report.windowed.valid(refresh)
        || !report.fullscreen.valid(refresh)
        || report.pixel_gate != "requires human-recorded baseline; checked by xtask bench"
        || (report.fullscreen_vs_windowed_p95_ms
            - (report.fullscreen.p95_ms - report.windowed.p95_ms))
            .abs()
            > 1e-9
        || report.pass != (report.windowed.pass && report.fullscreen.pass)
        || code != Some(i32::from(!report.pass))
    {
        return Err("inconsistent fullscreen latency measurement or exit status".into());
    }
    Ok(native::Measurement {
        value: report.fullscreen.p95_ms,
        target: None,
        refresh_interval_ms: Some(refresh),
        hard_pass: Some(report.pass),
        details: serde_json::to_value(report).map_err(|e| e.to_string())?,
    })
}

pub(super) fn measure(root: &Path, stem: &str) -> Result<native::Measurement> {
    let directory = root.join("target/xtask");
    let mut command = crate::check::cargo_command(root);
    command.args([
        "run",
        "--release",
        "-p",
        "compositing-lab",
        "--",
        "--fullscreen-latency",
        "--json",
    ]);
    // The check executor writes the comparison log to bench-m10-fullscreen.log.
    let stderr = directory.join(format!("{stem}-stderr.log"));
    let (text, code) = native::capture_command(
        root,
        &mut command,
        &directory.join(format!("{stem}.json")),
        &stderr,
    )?;
    if !matches!(code, Some(0 | 1)) {
        return Err(format!(
            "fullscreen Metal presentation latency requires macOS 14+, WindowServer and a Metal GPU (exit {code:?}). See {}",
            stderr.display()
        ));
    }
    parse(&text, code)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::{Value, json};

    pub(in crate::bench) fn report(pixel_p95: f64, refresh: f64) -> Value {
        let stage = |p95: f64| {
            json!({
                "samples": 120, "p50_ms": 10.0, "p95_ms": p95, "max_ms": 30.0,
                "p95_frames": p95 / refresh, "submit_p50_ms": 6.0, "submit_p95_ms": 11.0,
                "submit_max_ms": 20.0, "paint_submit_p50_ms": 2.0,
                "paint_submit_p95_ms": refresh, "paint_submit_max_ms": 15.0, "pass": true
            })
        };
        json!({"samples":120, "refresh_interval_ms":refresh, "compositor_offset_ms": 1.0,
            "policy":"continuous_window", "windowed":stage(21.0), "fullscreen":stage(pixel_p95),
            "fullscreen_vs_windowed_p95_ms":pixel_p95 - 21.0,
            "pixel_gate":"requires human-recorded baseline; checked by xtask bench", "pass":true})
    }

    #[test]
    fn fullscreen_report_requires_complete_consistent_measurements() {
        let raw = report(20.0, 10.0);
        assert_eq!(parse(&raw.to_string(), Some(0)).unwrap().details, raw);
        for code in [None, Some(1), Some(2)] {
            assert!(parse(&raw.to_string(), code).is_err());
        }
        for (path, value) in [
            ("/samples", json!(0)),
            ("/samples", json!(20)),
            ("/policy", json!("on_demand")),
            ("/pixel_gate", json!("pass")),
            ("/pass", json!(false)),
            ("/refresh_interval_ms", json!(0)),
            ("/compositor_offset_ms", json!(-1)),
            ("/fullscreen_vs_windowed_p95_ms", json!(0)),
        ] {
            let mut invalid = raw.clone();
            *invalid.pointer_mut(path).unwrap() = value;
            assert!(parse(&invalid.to_string(), Some(0)).is_err(), "{path}");
        }
        for stage in ["windowed", "fullscreen"] {
            for (field, value) in [
                ("p50_ms", json!(-1)),
                ("p50_ms", json!(25)),
                ("max_ms", json!(15)),
                ("submit_p50_ms", json!(12)),
                ("submit_max_ms", json!(9)),
                ("paint_submit_p50_ms", json!(11)),
                ("paint_submit_max_ms", json!(9)),
                ("paint_submit_p95_ms", json!(11)),
                ("pass", json!(false)),
                ("samples", json!(0)),
                ("p95_frames", json!(1)),
            ] {
                let mut invalid = raw.clone();
                invalid[stage][field] = value;
                assert!(
                    parse(&invalid.to_string(), Some(0)).is_err(),
                    "{stage}.{field}"
                );
            }
            for field in raw[stage].as_object().unwrap().keys() {
                let mut invalid = raw.clone();
                invalid[stage].as_object_mut().unwrap().remove(field);
                assert!(
                    parse(&invalid.to_string(), Some(0)).is_err(),
                    "{stage}.{field}"
                );
            }
        }
        for field in raw.as_object().unwrap().keys() {
            let mut invalid = raw.clone();
            invalid.as_object_mut().unwrap().remove(field);
            assert!(parse(&invalid.to_string(), Some(0)).is_err(), "{field}");
        }
    }
}
