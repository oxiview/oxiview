//! Deterministic frame-clock checks using one synthetic monotonic time base.

use super::*;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-12, "{actual} vs {expected}");
}

#[test]
fn continuous_modes_integrate_new_periods_without_retiming_the_past() {
    let mut clock = CometClock::default();
    let mut options = CometTrailOptions::default().period_ms(1000);
    let first = clock.sample(ms(100_000), &options, true);
    assert!(first.active);
    close(first.phase, REDUCED_MOTION_PHASE);
    let quarter = clock.sample(ms(100_250), &options, true);
    close(quarter.phase, first.phase + 0.25);
    options = options.period_ms(500).mode(CometMode::DualFiber);
    assert_eq!(clock.sample(ms(100_250), &options, true), quarter);
    close(
        clock.sample(ms(100_500), &options, true).phase,
        first.phase + 0.75,
    );
    options.mode = CometMode::LegacyPolarCompare;
    close(
        clock.sample(ms(100_750), &options, true).phase,
        quarter.phase,
    );
    // An out-of-order callback must not cause the next interval to count twice.
    close(
        clock.sample(ms(100_700), &options, true).phase,
        quarter.phase,
    );
    close(
        clock.sample(ms(100_875), &options, true).phase,
        first.phase + 0.5,
    );
}

#[test]
fn hiding_a_surface_suspends_demand_without_dimming_or_advancing() {
    for mode in [CometMode::SingleComet, CometMode::OneShot] {
        let options = CometTrailOptions::default().mode(mode);
        let mut clock = CometClock::default();
        clock.sample(ms(0), &options, true);
        let live = clock.sample(ms(50), &options, true);
        clock.pause();
        assert_eq!(
            clock.current(),
            CometFrame {
                active: false,
                ..live
            }
        );
        assert_eq!(clock.sample(ms(90_000), &options, true), live);
        assert!(clock.sample(ms(90_030), &options, true).phase > live.phase);
    }
}

#[test]
fn pausing_holds_a_quiet_frame_and_excludes_idle_time() {
    let mut clock = CometClock::default();
    let options = CometTrailOptions::default().period_ms(1000);
    let rest = clock.current();
    assert_eq!(clock.sample(ms(20), &options, false), rest);
    close(rest.phase, REDUCED_MOTION_PHASE);
    assert!(!rest.active && rest.intensity > 0.0 && rest.intensity < 1.0);
    close(clock.sample(ms(30_000), &options, true).phase, rest.phase);
    let live = clock.sample(ms(30_250), &options, true);
    close(live.phase, rest.phase + 0.25);
    let held = clock.sample(ms(30_300), &options, false);
    assert!(!held.active && held.intensity < live.intensity);
    close(held.phase, live.phase);
    assert_eq!(clock.sample(ms(40_000), &options, false), held);
    assert_eq!(clock.sample(ms(60_000), &options, true), live);
    assert_eq!(clock.current(), live);
}

#[test]
fn one_shot_decelerates_fades_and_stays_dark_until_rearmed() {
    let mut clock = CometClock::default();
    let continuous = CometTrailOptions::default();
    clock.sample(ms(50), &continuous, true);
    let mut shot = continuous.mode(CometMode::OneShot).period_ms(720);
    let start = clock.sample(ms(100), &shot, true);
    assert!(start.active);
    close(start.phase, 0.0);
    close(start.intensity, 0.0);
    let rising = clock.sample(ms(136), &shot, true);
    let middle = clock.sample(ms(460), &shot, true);
    let falling = clock.sample(ms(784), &shot, true);
    assert!(rising.intensity > 0.0 && rising.intensity < middle.intensity);
    assert!(falling.intensity > 0.0 && falling.intensity < middle.intensity);
    assert!(middle.phase > 0.5 && middle.phase < falling.phase);
    assert!(falling.active && falling.phase < 1.0);
    let end = clock.sample(ms(820), &shot, true);
    assert!(!end.active);
    close(end.intensity, 0.0);
    shot = shot.period_ms(3000).tail_fraction(0.35);
    assert_eq!(clock.sample(ms(960), &shot, false), end);
    assert_eq!(clock.sample(ms(1500), &shot, true), end);
    assert!(clock.sample(ms(1700), &continuous, true).active);
    assert_eq!(clock.sample(ms(1800), &shot, true), start);
}

#[test]
fn explicit_restart_uses_the_event_time_and_slider_edits_preserve_progress() {
    let mut clock = CometClock::default();
    let mut shot = CometTrailOptions::default()
        .mode(CometMode::OneShot)
        .period_ms(800);
    clock.restart(ms(20));
    let quarter = clock.sample(ms(220), &shot, true);
    assert!(quarter.active && quarter.intensity > 0.0);
    shot = shot.period_ms(400).radius(8.);
    assert_eq!(clock.sample(ms(220), &shot, true), quarter);
    let held = clock.sample(ms(300), &shot, false);
    assert!(!held.active && held.intensity < quarter.intensity);
    assert_eq!(clock.sample(ms(2_000), &shot, true), quarter);
    assert!(clock.sample(ms(2_299), &shot, true).active);
    assert!(!clock.sample(ms(2_300), &shot, true).active);
    clock.restart(ms(3_000));
    assert_eq!(clock.sample(ms(3_100), &shot, true), quarter);
}

#[test]
fn finite_offsets_wrap_in_both_directions_without_advancing_the_clock() {
    let mut clock = CometClock::default();
    let options = CometTrailOptions::default().period_ms(0);
    clock.sample(Duration::ZERO, &options, true);
    let frame = clock.sample(Duration::from_micros(750), &options, true);
    close(frame.phase, REDUCED_MOTION_PHASE + 0.75);
    let shifted = frame.shifted(2.5);
    close(shifted.phase, REDUCED_MOTION_PHASE + 0.25);
    close(shifted.phase, frame.shifted(-0.5).phase);
    assert_eq!(shifted.active, frame.active);
    close(shifted.intensity, frame.intensity);
    for offset in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(frame.shifted(offset), frame);
    }
    assert_eq!(clock.current(), frame);
}
