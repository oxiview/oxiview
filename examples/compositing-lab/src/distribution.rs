//! Summarizes paired host-clock durations using empirical nearest ranks.
use serde::Serialize;
use std::time::Duration;

#[derive(Serialize)]
pub(super) struct Distribution {
    samples: usize,
    p50_ms: f64,
    pub p95_ms: f64,
    max_ms: f64,
    p95_frames: f64,
    submit_p50_ms: f64,
    submit_p95_ms: f64,
    submit_max_ms: f64,
    paint_submit_p50_ms: f64,
    paint_submit_p95_ms: f64,
    paint_submit_max_ms: f64,
    pub pass: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub pixel: Duration,
    pub submit: Duration,
    pub paint_submit: Duration,
}

pub(super) fn summarize(samples: &[Sample], interval: Duration) -> Result<Distribution, String> {
    if samples.is_empty() || interval.is_zero() {
        return Err("latency distribution requires samples and a positive refresh interval".into());
    }
    let ranks = |mut values: Vec<Duration>| {
        values.sort_unstable();
        [50, 95, 100].map(|p| values[(values.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.0)
    };
    let [p50_ms, p95_ms, max_ms] = ranks(samples.iter().map(|s| s.pixel).collect());
    let [submit_p50_ms, submit_p95_ms, submit_max_ms] =
        ranks(samples.iter().map(|s| s.submit).collect());
    let [
        paint_submit_p50_ms,
        paint_submit_p95_ms,
        paint_submit_max_ms,
    ] = ranks(samples.iter().map(|s| s.paint_submit).collect());
    let refresh_ms = interval.as_secs_f64() * 1000.0;
    // Under continuous vsync scheduling, capture-to-submit includes up to one slot wait
    // before the next frame starts (ADR-0036); paint-to-submit bounds per-frame rendering.
    Ok(Distribution {
        samples: samples.len(),
        p50_ms,
        p95_ms,
        max_ms,
        p95_frames: p95_ms / refresh_ms,
        submit_p50_ms,
        submit_p95_ms,
        submit_max_ms,
        paint_submit_p50_ms,
        paint_submit_p95_ms,
        paint_submit_max_ms,
        pass: paint_submit_p95_ms <= refresh_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distribution_uses_independent_nearest_ranks_and_inclusive_gate() {
        let ms = Duration::from_millis;
        let samples: Vec<_> = (1..=21)
            .map(|i| Sample {
                pixel: ms(2 * i),
                submit: ms(30 - i),
                paint_submit: ms(22 - i),
            })
            .collect();
        let d = summarize(&samples, ms(20)).unwrap();
        assert_eq!([d.p50_ms, d.p95_ms, d.max_ms], [22.0, 40.0, 42.0]);
        assert_eq!(
            [d.submit_p50_ms, d.submit_p95_ms, d.submit_max_ms],
            [19.0, 28.0, 29.0]
        );
        assert_eq!(
            [
                d.paint_submit_p50_ms,
                d.paint_submit_p95_ms,
                d.paint_submit_max_ms
            ],
            [11.0, 20.0, 21.0]
        );
        assert_eq!(d.p95_frames, 2.0);
        assert!(d.pass);
        assert!(!summarize(&samples, ms(19)).unwrap().pass);
        assert!(summarize(&samples, Duration::ZERO).is_err());
        assert!(summarize(&[], ms(20)).is_err());
    }
}
