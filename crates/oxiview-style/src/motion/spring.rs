//! Samples deterministic spring motion from explicit elapsed time and initial conditions.

use std::time::Duration;

use super::{Curve, MotionError, MotionSample, Spring, in_range, positive};

// Even f64::MAX multiplied by exp(-1500) and a polynomial in the exponent
// rounds to zero. The overdamped form uses the slower mode's exponent here.
const DECAY_LIMIT: f64 = 1500.0;
const TICK: Duration = Duration::from_nanos(1);
const ROUNDING_MARGIN: f64 = 1.0 - 32.0 * f64::EPSILON;

#[derive(Clone, Debug)]
pub(super) struct SpringLeg {
    omega: f64,
    decay: f64,
    regime: Regime,
    displacement: f64,
    scaled_displacement: f64,
    velocity: f64,
    settles_at: Option<Duration>,
}

#[derive(Clone, Debug)]
enum Regime {
    Under { frequency: f64 },
    Critical,
    Over { frequency: f64, slow: f64 },
}

impl SpringLeg {
    pub(super) fn prepare(
        initial: MotionSample,
        target: f64,
        spring: Spring,
        at: Duration,
    ) -> Result<Curve, MotionError> {
        let Spring {
            mass,
            stiffness,
            damping,
            position_epsilon,
            velocity_epsilon,
        } = spring;
        if ![mass, stiffness, damping, position_epsilon, velocity_epsilon]
            .into_iter()
            .all(positive)
        {
            return Err(MotionError::InvalidSpring);
        }
        // Taking square roots first avoids overflow or underflow in k/m.
        let omega = stiffness.sqrt() / mass.sqrt();
        let decay = if mass <= f64::MAX * 0.5 {
            damping / (2.0 * mass)
        } else {
            (damping * 0.5) / mass
        };
        if !positive(omega) || !positive(decay) {
            return Err(MotionError::NumericRange);
        }
        let horizon = Duration::MAX - at;
        let regime = Regime::new(omega, decay, horizon)?;
        if initial.value == target && initial.velocity == 0.0 {
            return Ok(Curve::Rest);
        }
        let displacement = in_range(initial.value - target)?;
        let velocity = initial.velocity;
        let scaled_displacement = in_range(omega * displacement)?;

        // In coordinates (x, v/omega) the oscillator's Euclidean norm can
        // only decrease. Its two unit conversions bound position and speed
        // over the whole segment, including any overshoot.
        let radius = in_range(displacement.hypot(velocity / omega))?;
        let speed_limit = scaled_displacement.hypot(velocity);
        let value_limit = target.abs() + radius;
        // Leave room for rounding when the transition combines both initial
        // components near the end of the floating-point range.
        let safe_limit = f64::MAX * ROUNDING_MARGIN;
        if speed_limit > safe_limit || value_limit > safe_limit {
            return Err(MotionError::NumericRange);
        }
        let mut leg = Self {
            omega,
            decay,
            regime,
            displacement,
            scaled_displacement,
            velocity,
            settles_at: None,
        };
        leg.settles_at = leg.settling_time(horizon, position_epsilon, velocity_epsilon);
        Ok(Curve::Spring(leg))
    }

    pub(super) fn sample(&self, initial: f64, target: f64, elapsed: Duration) -> MotionSample {
        if self
            .settles_at
            .is_some_and(|settles_at| elapsed >= settles_at)
        {
            return MotionSample::resting(target);
        }
        let seconds = elapsed.as_secs_f64();
        let Some(state) = self.state(seconds) else {
            return MotionSample::resting(target);
        };
        let value = if state.weight > 0.5 {
            // Measure small changes from the starting position. Reconstructing
            // from the target would lose them when the target is far away.
            let loss = 1.0 - state.weight;
            let base = if loss < 0.0001 {
                initial - self.small_position_loss(seconds, state.exponent, state.decay_factor)
            } else {
                (-self.displacement).mul_add(loss, initial)
            };
            base + state.drift
        } else {
            target + state.displacement
        };
        MotionSample {
            value,
            velocity: state.speed,
            active: true,
        }
    }

    fn settling_time(
        &self,
        horizon: Duration,
        position_epsilon: f64,
        velocity_epsilon: f64,
    ) -> Option<Duration> {
        if horizon.is_zero() {
            return None;
        }
        // The derivative of x² + (v/omega)² is -4*decay*(v/omega)².
        // A single threshold crossing thus bounds both errors forever. Find
        // it at retarget time so rounding around a turning point cannot make
        // arbitrary-order samples flicker from settled back to active.
        let within_tolerance = |at: Duration| {
            self.state(at.as_secs_f64()).is_none_or(|state| {
                state.displacement.hypot(state.speed / self.omega)
                    <= position_epsilon * ROUNDING_MARGIN
                    && (self.omega * state.displacement).hypot(state.speed)
                        <= velocity_epsilon * ROUNDING_MARGIN
            })
        };
        if within_tolerance(TICK) {
            return Some(TICK);
        }
        let mut lower = TICK;
        let mut upper = Duration::try_from_secs_f64(self.decay.recip())
            .unwrap_or(horizon)
            .clamp(TICK, horizon);
        while !within_tolerance(upper) {
            if upper == horizon {
                return None;
            }
            lower = upper;
            upper = upper.saturating_mul(2).min(horizon);
        }
        while upper - lower > TICK {
            let midpoint = lower + (upper - lower) / 2;
            if within_tolerance(midpoint) {
                upper = midpoint;
            } else {
                lower = midpoint;
            }
        }
        Some(upper)
    }

    fn state(&self, seconds: f64) -> Option<State> {
        let Transition {
            exponent,
            position,
            time,
            coupling,
            velocity,
        } = self.transition(seconds)?;
        // Split the exponential so a very small decay factor can still
        // multiply a large initial state without underflowing first.
        let (outer_decay, inner_decay) = if exponent <= 700.0 {
            ((-exponent).exp(), 1.0)
        } else {
            let half_decay = (-0.5 * exponent).exp();
            (half_decay, half_decay)
        };
        let drift = time * (self.velocity * outer_decay);
        let displacement = position.mul_add(self.displacement * outer_decay, drift) * inner_decay;
        let speed = velocity.mul_add(
            self.velocity * outer_decay,
            -coupling * (self.scaled_displacement * outer_decay),
        ) * inner_decay;

        Some(State {
            displacement,
            speed,
            weight: position * outer_decay * inner_decay,
            drift: drift * inner_decay,
            decay_factor: outer_decay,
            exponent,
        })
    }

    fn small_position_loss(&self, seconds: f64, exponent: f64, decay_factor: f64) -> f64 {
        // All three regimes have a diagonal weight of at most (1+a)*exp(-a),
        // with a the factored exponent. Here that implies a < 0.015. From
        // the integral of a*exp(-a), evaluate its loss without cancellation.
        let a = exponent;
        let gamma = 0.5
            + a * (-1.0 / 3.0
                + a * (1.0 / 8.0
                    + a * (-1.0 / 30.0 + a * (1.0 / 144.0 + a * (-1.0 / 840.0 + a / 5760.0)))));
        let loss = (self.displacement * a) * a * gamma;
        match self.regime {
            Regime::Critical => loss,
            Regime::Under { frequency } => {
                let angle = frequency * seconds;
                let half_sin = (angle * 0.5).sin();
                // 1 - cos(angle) = 2*sin(angle/2)^2. Multiply by the
                // displacement before squaring to preserve tiny movements.
                let cosine_loss = (self.displacement * half_sin) * (2.0 * half_sin);
                let sine_loss = (self.displacement * a) * sinc_loss(angle);
                decay_factor.mul_add(cosine_loss + sine_loss, loss)
            }
            Regime::Over { frequency, slow } => {
                let angle = 2.0 * (frequency * seconds);
                let scaled = (self.displacement * slow) * seconds;
                decay_factor.mul_add(scaled * exponential_mean_loss(angle), loss)
            }
        }
    }

    fn transition(&self, seconds: f64) -> Option<Transition> {
        let exponent = match self.regime {
            Regime::Over { slow, .. } => slow * seconds,
            _ => self.decay * seconds,
        };
        if exponent > DECAY_LIMIT {
            return None;
        }
        let (center, time) = match self.regime {
            Regime::Under { frequency } => {
                let angle = frequency * seconds;
                let (sin, cos) = angle.sin_cos();
                let time = if angle.abs() <= 1.0 {
                    seconds * sinc(sin, angle)
                } else {
                    sin / frequency
                };
                (cos, time)
            }
            Regime::Critical => (1.0, seconds),
            Regime::Over { frequency, slow } => {
                let angle = frequency * seconds;
                // Factor out the slow exponential. exp_m1 avoids cancellation
                // in the difference of the two modes as they coalesce.
                let twice_angle = 2.0 * angle;
                let fast = (-twice_angle).exp();
                let time = if angle <= 1.0 {
                    seconds * sinc(-(-twice_angle).exp_m1(), twice_angle)
                } else {
                    (0.5 * -(-twice_angle).exp_m1()) / frequency
                };
                let correction = slow * time;
                return Some(Transition {
                    exponent,
                    position: 1.0 + correction,
                    time,
                    coupling: self.omega * time,
                    velocity: fast - correction,
                });
            }
        };
        let correction = self.decay * time;
        Some(Transition {
            exponent,
            position: center + correction,
            time,
            coupling: self.omega * time,
            velocity: center - correction,
        })
    }
}

impl Regime {
    fn new(omega: f64, decay: f64, horizon: Duration) -> Result<Self, MotionError> {
        use std::cmp::Ordering;

        match omega.total_cmp(&decay) {
            Ordering::Greater => {
                let frequency = frequency_difference(omega, decay);
                let horizon = horizon.as_secs_f64().min((DECAY_LIMIT + 1.0) / decay);
                in_range(frequency * horizon)?;
                Ok(Self::Under { frequency })
            }
            Ordering::Equal => Ok(Self::Critical),
            Ordering::Less => {
                let frequency = frequency_difference(decay, omega);
                // The slow root is omega²/(decay + frequency). Taking a
                // difference of almost equal rates loses this root.
                let slow = ((omega / decay) * omega) / (1.0 + frequency / decay);
                if !positive(slow) {
                    return Err(MotionError::NumericRange);
                }
                Ok(Self::Over { frequency, slow })
            }
        }
    }
}

fn frequency_difference(larger: f64, smaller: f64) -> f64 {
    // sqrt((larger - smaller) * (larger + smaller)) without squaring or
    // adding rates directly. The small difference remains explicit.
    ((larger - smaller).sqrt() * (larger.sqrt() * (1.0 + smaller / larger).sqrt())).min(larger)
}

fn sinc(numerator: f64, denominator: f64) -> f64 {
    if denominator == 0.0 {
        1.0
    } else {
        numerator / denominator
    }
}

fn sinc_loss(angle: f64) -> f64 {
    if angle >= 0.1 {
        return 1.0 - angle.sin() / angle;
    }
    let square = angle * angle;
    square
        * (1.0 / 6.0
            + square
                * (-1.0 / 120.0
                    + square * (1.0 / 5040.0 + square * (-1.0 / 362880.0 + square / 39916800.0))))
}

fn exponential_mean_loss(angle: f64) -> f64 {
    if angle >= 0.05 {
        return 1.0 + (-angle).exp_m1() / angle;
    }
    angle
        * (0.5
            + angle
                * (-1.0 / 6.0
                    + angle
                        * (1.0 / 24.0
                            + angle
                                * (-1.0 / 120.0
                                    + angle
                                        * (1.0 / 720.0
                                            + angle * (-1.0 / 5040.0 + angle / 40320.0))))))
}

struct Transition {
    exponent: f64,
    position: f64,
    time: f64,
    coupling: f64,
    velocity: f64,
}

struct State {
    displacement: f64,
    speed: f64,
    weight: f64,
    drift: f64,
    decay_factor: f64,
    exponent: f64,
}
