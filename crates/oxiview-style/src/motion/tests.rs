use super::*;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "got {actual:e}, expected {expected:e} (tolerance {tolerance:e})"
    );
}

fn spring(damping: f64) -> MotionSpec {
    MotionSpec::Spring(Spring {
        mass: 1.0,
        stiffness: 4.0,
        damping,
        ..Spring::default()
    })
}

fn timed(duration: Duration, easing: Easing) -> MotionSpec {
    MotionSpec::Timed { duration, easing }
}

#[test]
fn spring_matches_closed_forms_and_rest_in_all_regimes() -> Result<(), MotionError> {
    let t: f64 = 0.5;
    let under: f64 = 3.0_f64.sqrt();
    let over: f64 = 5.0_f64.sqrt();
    let (sin, cos) = (under * t).sin_cos();
    let under_decay = (-t).exp();
    let critical_decay = (-2.0 * t).exp();
    let over_decay = (-3.0 * t).exp();
    let cases = [
        (
            2.0,
            1.0 - under_decay * (cos + sin / under),
            4.0 * under_decay * sin / under,
        ),
        (
            4.0,
            1.0 - critical_decay * (1.0 + 2.0 * t),
            4.0 * t * critical_decay,
        ),
        (
            6.0,
            1.0 - over_decay * ((over * t).cosh() + 3.0 * (over * t).sinh() / over),
            4.0 * over_decay * (over * t).sinh() / over,
        ),
    ];
    for (damping, position, velocity) in cases {
        let mut motion = Motion::new(0.0)?;
        motion.retarget(1.0, spring(damping), ms(20))?;
        let sample = motion.sample(ms(520));
        assert!(sample.active);
        close(sample.value, position, 2e-15);
        close(sample.velocity, velocity, 2e-15);
        assert_eq!(motion.sample(ms(30_000)), MotionSample::resting(1.0));
    }
    Ok(())
}

#[test]
fn nearly_critical_springs_converge_from_both_sides() -> Result<(), MotionError> {
    let [below, at, above] = [4.0_f64.next_down(), 4.0, 4.0_f64.next_up()];
    for damping in [below, at, above] {
        let mut drag = DragMotion::new(3.0, ms(0))?;
        drag.update(2.5, ms(100))?;
        let motion = drag.release(0.0, spring(damping), ms(100))?;
        let sample = motion.sample(ms(400));
        // The incoming velocity is exactly -omega * displacement.
        close(sample.value, 2.5 * (-0.6_f64).exp(), 2e-15);
        close(sample.velocity, -5.0 * (-0.6_f64).exp(), 3e-15);
    }
    Ok(())
}

#[test]
fn extreme_springs_keep_meaningful_displacement_and_speed() -> Result<(), MotionError> {
    let configs = [
        (1e200, 1e-200, 2.0, 5e-101, 1e-100),
        (1.0, 1.0, 1e200, 1e100, 1e100),
    ];
    for (mass, stiffness, damping, expected_position, expected_velocity) in configs {
        let mut motion = Motion::new(0.0)?;
        motion.retarget(
            1e300,
            MotionSpec::Spring(Spring {
                mass,
                stiffness,
                damping,
                ..Spring::default()
            }),
            ms(0),
        )?;
        let sample = motion.sample(ms(1000));
        close(sample.value, expected_position, 3e-15 * expected_position);
        close(
            sample.velocity,
            expected_velocity,
            3e-15 * expected_velocity,
        );
        assert!(sample.active);
    }
    let mut fast = Motion::new(0.0)?;
    fast.retarget(
        1.0,
        MotionSpec::Spring(Spring {
            mass: 1e-300,
            stiffness: 1e300,
            damping: 1.0,
            ..Spring::default()
        }),
        Duration::ZERO,
    )?;
    assert_eq!(
        fast.sample(Duration::from_nanos(1)),
        MotionSample::resting(1.0)
    );
    Ok(())
}

#[test]
fn energy_prevents_settling_at_a_target_crossing() -> Result<(), MotionError> {
    let mut motion = Motion::new(1.0)?;
    motion.retarget(
        0.0,
        MotionSpec::Spring(Spring {
            stiffness: 25.0,
            damping: 2.0,
            position_epsilon: 0.2,
            velocity_epsilon: 20.0,
            ..Spring::default()
        }),
        Duration::ZERO,
    )?;
    let crossing = motion.sample(ms(360));
    assert!(crossing.value.abs() < 0.2 && crossing.velocity.abs() < 20.0);
    assert!(crossing.active);
    assert!(motion.sample(ms(650)).value < -0.2);
    let mut settled = false;
    for t in (650..3_000).step_by(5) {
        let sample = motion.sample(ms(t));
        if settled || !sample.active {
            assert_eq!(sample, MotionSample::resting(0.0));
            settled = true;
        }
    }
    assert!(settled);
    Ok(())
}

#[test]
fn settling_at_a_turning_point_stays_finished_at_nanosecond_resolution() -> Result<(), MotionError>
{
    let turn = std::f64::consts::PI / 3.0_f64.sqrt();
    let mut motion = Motion::new(1.0)?;
    motion.retarget(
        0.0,
        MotionSpec::Spring(Spring {
            stiffness: 4.0,
            damping: 2.0,
            position_epsilon: (-turn).exp(),
            velocity_epsilon: 2.0,
            ..Spring::default()
        }),
        Duration::ZERO,
    )?;
    let start = Duration::from_secs_f64(turn) - Duration::from_micros(30);
    assert!(motion.sample(start).active);
    let mut finished = false;
    for ticks in 0..60_000 {
        let sample = motion.sample(start + Duration::from_nanos(ticks));
        if finished || !sample.active {
            assert_eq!(sample, MotionSample::resting(0.0));
            finished = true;
        }
    }
    assert!(finished);
    assert!(motion.sample(start).active);
    Ok(())
}

#[test]
fn sampling_order_does_not_change_retargets_or_results() -> Result<(), MotionError> {
    let mut dense = Motion::new(-3.0)?;
    let mut sparse = dense.clone();
    for motion in [&mut dense, &mut sparse] {
        motion.retarget(8.0, spring(2.0), ms(100))?;
    }
    for t in (0..1_000).step_by(7) {
        assert_eq!(dense.sample(ms(t)), sparse.sample(ms(t)));
    }
    let _ = dense.sample(ms(10_000));
    for motion in [&mut dense, &mut sparse] {
        motion.retarget(5.0, timed(ms(100), Easing::EaseInOut), ms(300))?;
    }
    for t in [311, 301, 90, 1_000, 300, 399, 310] {
        assert_eq!(dense.sample(ms(t)), sparse.sample(ms(t)));
    }
    Ok(())
}

#[test]
fn retargets_preserve_value_and_velocity_across_curves_and_equal_targets() -> Result<(), MotionError>
{
    let mut motion = Motion::new(0.0)?;
    motion.retarget(10.0, spring(2.0), ms(50))?;
    let before = motion.sample(ms(150));
    motion.retarget(before.value, timed(ms(500), Easing::Linear), ms(150))?;
    assert_eq!(motion.sample(ms(150)), before);
    assert_eq!(motion.sample(ms(1)), before);
    assert!(motion.sample(ms(200)).value > before.value);
    let sample = motion.sample(ms(350));
    motion.retarget(sample.value, spring(6.0), ms(350))?;
    assert_eq!(motion.sample(ms(350)), sample);
    motion.retarget(2.0, spring(4.0), ms(350))?;
    assert_eq!(motion.sample(ms(350)), sample);
    assert_eq!(motion.sample(ms(30_000)), MotionSample::resting(2.0));
    Ok(())
}

#[test]
fn cubic_bezier_inverts_time_and_can_overshoot() -> Result<(), MotionError> {
    let mut motion = Motion::new(0.0)?;
    let easing = Easing::cubic_bezier([0.75, -0.25, 0.25, 1.5])?;
    motion.retarget(1.0, timed(ms(1024), easing), Duration::ZERO)?;
    // At curve parameter 1/4, the time coordinate is 376/1024 and progress is 31/256.
    let sample = motion.sample(ms(376));
    close(sample.value, 31.0 / 256.0, 1e-14);
    close(sample.velocity, (31.0 / 18.0) / 1.024, 1e-13);

    let overshoot = Easing::cubic_bezier([0.25, 2.0, 0.75, 2.0])?;
    motion.retarget(2.0, timed(ms(1000), overshoot), ms(1024))?;
    assert_eq!(motion.sample(ms(1524)).value, 2.625);
    assert_eq!(motion.sample(ms(2024)), MotionSample::resting(2.0));
    Ok(())
}

#[test]
fn cubic_bezier_live_splice_preserves_incoming_velocity() -> Result<(), MotionError> {
    let duration = ms(1000);
    let at = ms(250);
    for points in [[0.2, 0.7, 0.8, 1.0], [0.0, 1.0, 0.0, 1.0]] {
        let mut motion = Motion::new(0.0)?;
        motion.retarget(1.0, timed(duration, Easing::Linear), Duration::ZERO)?;
        let incoming = motion.sample(at);
        motion.retarget(-1.0, timed(duration, Easing::cubic_bezier(points)?), at)?;
        assert_eq!(motion.sample(at), incoming);
        let tick = Duration::from_nanos(1);
        close(
            (motion.sample(at + tick).value - incoming.value) / tick.as_secs_f64(),
            incoming.velocity,
            0.01,
        );
        assert_eq!(motion.sample(at + duration), MotionSample::resting(-1.0));
    }
    let mut motion = Motion::new(0.0)?;
    motion.retarget(1.0, timed(duration, Easing::Linear), Duration::ZERO)?;
    let steep = Easing::cubic_bezier([0.02, 1.0, 0.2, 1.0])?;
    motion.retarget(2.0, timed(duration, steep), at)?;
    assert!((0.25..2.0).contains(&motion.sample(at + ms(200)).value));
    Ok(())
}

#[test]
fn cubic_bezier_retarget_at_vertical_tangent_stays_bounded() -> Result<(), MotionError> {
    let mut motion = Motion::new(0.0)?;
    let easing = Easing::cubic_bezier([1.0, 0.0, 0.0, 1.0])?;
    motion.retarget(1.0, timed(ms(1000), easing), Duration::ZERO)?;
    let at = ms(500);
    assert_eq!(motion.sample(at).value, 0.5);
    motion.retarget(0.0, timed(ms(1000), Easing::Linear), at)?;
    assert!((0.0..0.5).contains(&motion.sample(at + ms(16)).value));
    Ok(())
}

#[test]
fn fresh_timed_curves_match_named_positions_and_slopes() -> Result<(), MotionError> {
    let start = ms(100);
    let duration = ms(1000);
    let end = start + duration;
    let cases = [
        (Easing::Linear, 16.0, 16.0, [(8.0, 16.0), (16.0, 16.0)]),
        (Easing::EaseIn, 0.0, 32.0, [(5.0, 8.0), (13.0, 24.0)]),
        (Easing::EaseOut, 32.0, 0.0, [(11.0, 24.0), (19.0, 8.0)]),
        (Easing::EaseInOut, 0.0, 0.0, [(6.5, 18.0), (17.5, 18.0)]),
    ];
    for (easing, start_velocity, end_velocity, quarters) in cases {
        let mut motion = Motion::new(4.0)?;
        motion.retarget(20.0, timed(duration, easing), start)?;
        let first = motion.sample(start);
        assert_eq!(
            first,
            MotionSample {
                value: 4.0,
                velocity: start_velocity,
                active: true,
            }
        );
        assert_eq!(motion.sample(Duration::ZERO), first);
        for (offset, (value, velocity)) in [ms(250), ms(750)].into_iter().zip(quarters) {
            assert_eq!(
                motion.sample(start + offset),
                MotionSample {
                    value,
                    velocity,
                    active: true,
                }
            );
        }
        let last = motion.sample(end - Duration::from_micros(1));
        assert!(last.active);
        close(last.velocity, end_velocity, 0.0001);
        assert_eq!(motion.sample(end), MotionSample::resting(20.0));
        assert_eq!(motion.sample(end + ms(1)), MotionSample::resting(20.0));
    }
    Ok(())
}

#[test]
fn moving_drag_release_preserves_start_velocity_and_finishes_at_the_target()
-> Result<(), MotionError> {
    let mut drag = DragMotion::new(0.0, ms(0))?;
    drag.update(1.0, ms(100))?;
    let delta = Duration::from_micros(1);
    let start = ms(100);
    let end = ms(600);
    for (easing, end_velocity) in [
        (Easing::Linear, 6.0),
        (Easing::EaseIn, 12.0),
        (Easing::EaseOut, 0.0),
        (Easing::EaseInOut, 0.0),
    ] {
        let motion = drag.release(4.0, timed(ms(500), easing), start)?;
        let first = motion.sample(start);
        assert_eq!(first, drag.sample(start));
        let second = motion.sample(start + delta);
        close(
            (second.value - first.value) / delta.as_secs_f64(),
            first.velocity,
            0.0001,
        );
        let last = motion.sample(end - delta);
        assert!(last.active);
        close(
            (4.0 - last.value) / delta.as_secs_f64(),
            end_velocity,
            0.0001,
        );
        close(last.velocity, end_velocity, 0.0002);
        assert_eq!(motion.sample(end), MotionSample::resting(4.0));
    }
    Ok(())
}

#[test]
fn timed_splices_preserve_positive_negative_and_turning_point_velocities() -> Result<(), MotionError>
{
    use std::cmp::Ordering::{Equal, Greater, Less};

    let mut turning = Motion::new(0.0)?;
    turning.retarget(8.0, timed(ms(1000), Easing::Linear), Duration::ZERO)?;
    let turn_start = ms(250);
    let position = turning.sample(turn_start).value;
    turning.retarget(position, timed(ms(750), Easing::Linear), turn_start)?;

    for (offset, velocity_order) in [(ms(125), Greater), (ms(500), Less), (ms(250), Equal)] {
        let at = turn_start + offset;
        let incoming = turning.sample(at);
        assert!(incoming.active);
        assert_eq!(incoming.velocity.total_cmp(&0.0), velocity_order);

        for (easing, progress, slope, start_slope) in [
            (Easing::Linear, 0.25, 1.0, 1.0),
            (Easing::EaseIn, 0.0625, 0.5, 0.0),
            (Easing::EaseOut, 0.4375, 1.5, 2.0),
            (Easing::EaseInOut, 0.15625, 1.125, 0.0),
        ] {
            let mut motion = turning.clone();
            let target = incoming.value + 8.0;
            motion.retarget(target, timed(ms(1000), easing), at)?;
            assert_eq!(motion.sample(at), incoming);
            let quarter = motion.sample(at + ms(250));
            let distance = target - incoming.value;
            let correction = incoming.velocity - distance * start_slope;
            close(
                quarter.value,
                incoming.value + distance * progress + correction * (0.25 * 0.75 * 0.75),
                2e-15,
            );
            close(
                quarter.velocity,
                distance * slope + correction * (0.75 * (0.75 - 2.0 * 0.25)),
                3e-15,
            );
        }
    }
    Ok(())
}

#[test]
fn stationary_and_expired_drag_releases_start_fresh_timed_curves() -> Result<(), MotionError> {
    let mut drag = DragMotion::new(2.0, Duration::ZERO)?;
    drag.update(2.0, ms(50))?;
    let stationary = drag.clone();
    drag.update(4.0, ms(100))?;
    let expired_at = ms(100) + DragMotion::VELOCITY_TIMEOUT;
    for (drag, at) in [(stationary, ms(50)), (drag, expired_at)] {
        let tracked = drag.sample(at);
        assert!(tracked.active);
        assert_eq!(tracked.velocity, 0.0);
        let motion = drag.release(tracked.value + 4.0, timed(ms(1000), Easing::EaseOut), at)?;
        assert_eq!(
            motion.sample(at),
            MotionSample {
                velocity: 8.0,
                ..tracked
            }
        );
        assert_eq!(
            motion.sample(at + ms(250)),
            MotionSample {
                value: tracked.value + 1.75,
                velocity: 6.0,
                active: true,
            }
        );
    }
    Ok(())
}

#[test]
fn timed_samples_retain_precision_near_endpoints_of_long_legs() -> Result<(), MotionError> {
    let tick = Duration::from_nanos(1);
    let fraction = tick.as_secs_f64() / Duration::MAX.as_secs_f64();
    let squared = fraction * fraction;

    let mut motion = Motion::new(-1.0)?;
    motion.retarget(0.0, timed(Duration::MAX, Easing::EaseOut), Duration::ZERO)?;
    let last = motion.sample(Duration::MAX - tick);
    assert!(last.active);
    close(last.value, -squared, squared * 1e-15);
    assert_eq!(motion.sample(Duration::MAX), MotionSample::resting(0.0));

    let mut motion = Motion::new(0.0)?;
    motion.retarget(1.0, timed(ms(1000), Easing::EaseIn), Duration::ZERO)?;
    motion.retarget(1.0, timed(Duration::MAX, Easing::Linear), Duration::ZERO)?;
    let first_tick = motion.sample(tick);
    assert!(first_tick.active);
    close(first_tick.value, 2.0 * squared, squared * 1e-15);
    Ok(())
}

#[test]
fn invalid_retargets_are_transactional_and_zero_duration_snaps() -> Result<(), MotionError> {
    assert!(matches!(Motion::new(f64::NAN), Err(MotionError::NonFinite)));
    let mut motion = Motion::new(0.0)?;
    motion.retarget(1.0, spring(4.0), ms(50))?;
    let reference = motion.clone();
    let invalid = MotionSpec::Spring(Spring {
        damping: 0.0,
        ..Spring::default()
    });
    let nonfinite = MotionSpec::Spring(Spring {
        mass: f64::INFINITY,
        ..Spring::default()
    });
    let excessive = MotionSpec::Spring(Spring {
        mass: f64::MIN_POSITIVE,
        stiffness: f64::MAX,
        damping: 1.0,
        ..Spring::default()
    });
    for (target, spec, at, error) in [
        (f64::INFINITY, spring(4.0), ms(200), MotionError::NonFinite),
        (1.0, invalid, ms(200), MotionError::InvalidSpring),
        (1.0, nonfinite, ms(200), MotionError::InvalidSpring),
        (1e100, excessive, ms(200), MotionError::NumericRange),
        (
            1e308,
            timed(Duration::from_nanos(1), Easing::EaseIn),
            ms(200),
            MotionError::NumericRange,
        ),
        (
            1.0,
            timed(Duration::MAX, Easing::Linear),
            ms(200),
            MotionError::DurationOverflow,
        ),
        (2.0, spring(4.0), ms(49), MotionError::NonMonotonicTime),
    ] {
        assert_eq!(motion.retarget(target, spec, at), Err(error));
        assert_eq!(motion.sample(ms(350)), reference.sample(ms(350)));
    }
    motion.retarget(7.0, timed(Duration::ZERO, Easing::EaseIn), Duration::MAX)?;
    assert_eq!(motion.sample(Duration::MAX), MotionSample::resting(7.0));
    assert_eq!(motion.sample(Duration::ZERO), MotionSample::resting(7.0));
    Ok(())
}

#[test]
fn spring_rejects_energy_too_close_to_overflow() -> Result<(), MotionError> {
    let radius = f64::MAX * (1.0 - 4.0 * f64::EPSILON);
    let (sin, cos) = 0.25_f64.sin_cos();
    let initial = radius * cos;
    let mut drag = DragMotion::new(initial - radius * sin, ms(0))?;
    drag.update(initial, ms(1000))?;
    let sample = drag.sample(ms(1000));
    assert!(sample.value.hypot(sample.velocity).is_finite());
    let spec = MotionSpec::Spring(Spring {
        stiffness: 1.0,
        damping: 1e-20,
        ..Spring::default()
    });
    assert!(matches!(
        drag.release(0.0, spec, ms(1000)),
        Err(MotionError::NumericRange)
    ));
    Ok(())
}

#[test]
fn drag_replaces_equal_timestamps_expires_velocity_and_releases_both_curves()
-> Result<(), MotionError> {
    let mut drag = DragMotion::new(1.0, ms(100))?;
    drag.update(2.0, ms(100))?;
    assert_eq!(drag.sample(ms(100)).velocity, 0.0);
    drag.update(4.0, ms(150))?;
    drag.update(5.0, ms(150))?;
    let sample = drag.sample(ms(151));
    assert_eq!(
        sample,
        MotionSample {
            value: 5.0,
            velocity: 60.0,
            active: true
        }
    );
    assert_eq!(drag.sample(ms(50)), sample);
    assert_eq!(
        drag.update(f64::MAX, ms(150)),
        Err(MotionError::NumericRange)
    );
    assert_eq!(
        drag.update(10.0, ms(149)),
        Err(MotionError::NonMonotonicTime)
    );
    assert!(matches!(
        drag.release(0.0, spring(2.0), ms(149)),
        Err(MotionError::NonMonotonicTime)
    ));
    for spec in [spring(2.0), timed(ms(500), Easing::EaseOut)] {
        let motion = drag.release(0.0, spec, ms(180))?;
        assert_eq!(motion.sample(ms(180)), sample);
        assert!(motion.sample(ms(181)).value > 5.0);
    }
    let deadline = ms(150) + DragMotion::VELOCITY_TIMEOUT;
    assert_eq!(
        drag.sample(deadline - Duration::from_nanos(1)).velocity,
        60.0
    );
    assert_eq!(drag.sample(deadline).velocity, 0.0);
    let motion = drag.release(0.0, spring(2.0), deadline)?;
    assert_eq!(motion.sample(deadline), drag.sample(deadline));
    Ok(())
}

#[test]
fn nested_timelines_preserve_leaf_order_and_pending_starts() -> Result<(), MotionError> {
    let schedule = Timeline::sequence(vec![
        Timeline::parallel(vec![
            Timeline::clip(ms(5)),
            Timeline::delayed(ms(20), Timeline::clip(ms(10)))?,
        ])?,
        Timeline::stagger(
            ms(5),
            vec![
                Timeline::delayed(ms(8), Timeline::clip(ms(4)))?,
                Timeline::clip(Duration::ZERO),
                Timeline::clip(ms(3)),
            ],
        )?,
    ])?;
    assert_eq!(schedule.duration(), ms(43));
    let gap = schedule.sample(ms(10));
    assert_eq!(
        gap[0],
        TimelineSample {
            index: 0,
            start: ms(0),
            elapsed: ms(5),
            phase: TimelinePhase::Finished
        }
    );
    assert_eq!(
        gap[1],
        TimelineSample {
            index: 1,
            start: ms(20),
            elapsed: ms(0),
            phase: TimelinePhase::Pending
        }
    );
    assert!(!schedule.is_active(ms(10)));
    assert_eq!(schedule.next_pending_start(ms(10)), Some(ms(20)));
    assert!(schedule.is_active(ms(20)));
    let near_zero_clip = schedule.sample(ms(34));
    assert_eq!(near_zero_clip[3].phase, TimelinePhase::Pending);
    let sample = schedule.sample(ms(35));
    assert_eq!(
        sample.iter().map(|clip| clip.index).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    assert_eq!(
        sample.iter().map(|clip| clip.start).collect::<Vec<_>>(),
        [ms(0), ms(20), ms(38), ms(35), ms(40)]
    );
    assert_eq!(sample[3].phase, TimelinePhase::Finished);
    assert_eq!(sample[3].elapsed, Duration::ZERO);
    assert_eq!(schedule.next_pending_start(ms(35)), Some(ms(38)));
    assert_eq!(schedule.next_pending_start(ms(40)), None);
    assert_eq!(schedule.sample(ms(41))[4].elapsed, ms(1));
    assert_eq!(schedule.sample(ms(100))[4].elapsed, ms(3));
    assert!(!schedule.is_active(ms(100)));
    Ok(())
}

#[test]
fn timeline_checks_overflow_and_empty_schedules() -> Result<(), MotionError> {
    let full = Timeline::clip(Duration::MAX);
    let short = Timeline::clip(ms(1));
    for result in [
        Timeline::delayed(ms(1), full.clone()),
        Timeline::sequence(vec![full.clone(), short.clone()]),
        Timeline::stagger(Duration::MAX, vec![short.clone(), short.clone()]),
        Timeline::stagger(
            Duration::MAX,
            vec![short, Timeline::clip(ms(0)), Timeline::clip(ms(0))],
        ),
    ] {
        assert!(matches!(result, Err(MotionError::DurationOverflow)));
    }
    assert_eq!(Timeline::parallel(vec![full])?.duration(), Duration::MAX);
    for empty in [
        Timeline::parallel(vec![])?,
        Timeline::sequence(vec![])?,
        Timeline::stagger(Duration::MAX, vec![])?,
    ] {
        assert_eq!(empty.duration(), Duration::ZERO);
        assert!(empty.sample(Duration::MAX).is_empty());
    }
    Ok(())
}
