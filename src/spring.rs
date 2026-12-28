//! Damped harmonic oscillator spring motion.
//!
//! Ported 1:1 from CirrusMusic `ui/theme/spring_math.h` and `ui/theme/spring.cpp`
//! (Guang233/CirrusMusic, MIT License, Copyright (c) 2026 guang233).
//! `spring_advance` is the exact closed-form state after `t` seconds for unit mass,
//! correct for any frame rate; retargeting keeps the current velocity so interrupted
//! motions never jump.

#![allow(dead_code)]

/// Spring state in the target-relative displacement space.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SpringState {
    pub displacement: f64,
    pub velocity: f64,
}

/// A spring token: stiffness `k`, damping ratio `zeta`, and whether the motion is
/// spatial (position/size/scale; may overshoot).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringSpec {
    pub stiffness: f64,
    pub damping_ratio: f64,
    pub spatial: bool,
}

pub const FAST_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 800.0,
    damping_ratio: 0.6,
    spatial: true,
};
pub const DEFAULT_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 380.0,
    damping_ratio: 0.8,
    spatial: true,
};
pub const SLOW_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 200.0,
    damping_ratio: 0.8,
    spatial: true,
};
pub const STANDARD_FAST_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 1400.0,
    damping_ratio: 0.9,
    spatial: true,
};
pub const STANDARD_DEFAULT_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 700.0,
    damping_ratio: 0.9,
    spatial: true,
};
pub const STANDARD_SLOW_SPATIAL: SpringSpec = SpringSpec {
    stiffness: 300.0,
    damping_ratio: 0.9,
    spatial: true,
};
pub const FAST_EFFECTS: SpringSpec = SpringSpec {
    stiffness: 3800.0,
    damping_ratio: 1.0,
    spatial: false,
};
pub const DEFAULT_EFFECTS: SpringSpec = SpringSpec {
    stiffness: 1600.0,
    damping_ratio: 1.0,
    spatial: false,
};
pub const SLOW_EFFECTS: SpringSpec = SpringSpec {
    stiffness: 800.0,
    damping_ratio: 1.0,
    spatial: false,
};

/// Closed-form state after `t` seconds; exact for any frame rate.
/// Direct Rust translation of `cirrus::ui::springAdvance`.
pub fn spring_advance(stiffness: f64, damping_ratio: f64, s: SpringState, t: f64) -> SpringState {
    let w = stiffness.sqrt();
    let z = damping_ratio;
    let d0 = s.displacement;
    let v0 = s.velocity;
    if z < 1.0 {
        let wd = w * (1.0 - z * z).sqrt();
        let a = d0;
        let b = (v0 + z * w * d0) / wd;
        let e = (-z * w * t).exp();
        let c = (wd * t).cos();
        let sn = (wd * t).sin();
        SpringState {
            displacement: e * (a * c + b * sn),
            velocity: e * ((b * wd - a * z * w) * c - (a * wd + b * z * w) * sn),
        }
    } else if z == 1.0 {
        let b = v0 + w * d0;
        let e = (-w * t).exp();
        SpringState {
            displacement: (d0 + b * t) * e,
            velocity: (b - w * (d0 + b * t)) * e,
        }
    } else {
        let r = w * (z * z - 1.0).sqrt();
        let r1 = -z * w + r;
        let r2 = -z * w - r;
        let c2 = (v0 - r1 * d0) / (r2 - r1);
        let c1 = d0 - c2;
        let e1 = (r1 * t).exp();
        let e2 = (r2 * t).exp();
        SpringState {
            displacement: c1 * e1 + c2 * e2,
            velocity: c1 * r1 * e1 + c2 * r2 * e2,
        }
    }
}

/// Time for a unit step to stay within `threshold` of the target.
/// Direct Rust translation of `cirrus::ui::springSettleSeconds`.
pub fn spring_settle_seconds(stiffness: f64, damping_ratio: f64, threshold: f64) -> f64 {
    let step = 0.0005;
    let limit = 5.0;
    let mut last = 0.0;
    let mut t = 0.0;
    while t < limit {
        let s = spring_advance(
            stiffness,
            damping_ratio,
            SpringState {
                displacement: -1.0,
                velocity: 0.0,
            },
            t,
        );
        if s.displacement.abs() > threshold {
            last = t;
        }
        t += step;
    }
    last + step
}

/// Retargetable spring value (direct Rust translation of `cirrus::ui::Spring`).
/// Starts settled at the initial target; changing the target keeps the current value and velocity.
#[derive(Debug, Clone)]
pub struct Spring {
    spec: SpringSpec,
    target: f64,
    value: f64,
    velocity: f64,
    threshold: f64,
    segment: SpringState,
    elapsed: f64,
    active: bool,
}

impl Spring {
    pub fn new(spec: SpringSpec, initial: f64, threshold: f64) -> Self {
        let threshold = threshold.max(1e-6);
        Self {
            spec,
            target: initial,
            value: initial,
            velocity: 0.0,
            threshold,
            segment: SpringState::default(),
            elapsed: 0.0,
            active: false,
        }
    }

    pub fn spec(&self) -> SpringSpec {
        self.spec
    }
    pub fn target(&self) -> f64 {
        self.target
    }
    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn velocity(&self) -> f64 {
        self.velocity
    }
    pub fn threshold(&self) -> f64 {
        self.threshold
    }
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Retarget while preserving the current velocity; starts a new closed-form segment.
    pub fn set_target(&mut self, target: f64) {
        if (target - self.target).abs() < 1e-9 {
            return;
        }
        self.target = target;
        // Continue from the current position and velocity towards the new target.
        self.segment = SpringState {
            displacement: self.value - target,
            velocity: self.velocity,
        };
        self.elapsed = 0.0;
        self.active = true;
    }

    /// Jump to `value` and make it the target, without animation.
    pub fn snap_to(&mut self, value: f64) {
        self.target = value;
        self.value = value;
        self.velocity = 0.0;
        self.segment = SpringState::default();
        self.elapsed = 0.0;
        self.active = false;
    }

    /// Advance the current segment by `dt` seconds. Returns true if a visual value changed.
    pub fn tick(&mut self, dt: f64) -> bool {
        if !self.active {
            return false;
        }
        self.elapsed += dt;
        let s = spring_advance(
            self.spec.stiffness,
            self.spec.damping_ratio,
            self.segment,
            self.elapsed,
        );
        self.value = self.target + s.displacement;
        self.velocity = s.velocity;
        if s.displacement.abs() < self.threshold && s.velocity.abs() < self.threshold * 10.0 {
            self.settle();
        }
        true
    }

    fn settle(&mut self) {
        let changed = (self.value - self.target).abs() >= 1e-9 || self.velocity != 0.0;
        self.value = self.target;
        self.velocity = 0.0;
        self.segment = SpringState::default();
        self.elapsed = 0.0;
        self.active = false;
        let _ = changed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underdamped_matches_initial_position_and_velocity() {
        let s0 = SpringState {
            displacement: -1.0,
            velocity: 0.0,
        };
        let s = spring_advance(800.0, 0.6, s0, 0.0);
        assert!((s.displacement + 1.0).abs() < 1e-9);
        assert!(s.velocity.abs() < 1e-9);
    }

    #[test]
    fn critically_damped_closed_form() {
        let s0 = SpringState {
            displacement: 1.0,
            velocity: 0.0,
        };
        let s = spring_advance(1600.0, 1.0, s0, 0.05);
        let w = 40.0_f64;
        let e = (-w * 0.05_f64).exp();
        let expect = (1.0 + w * 0.05) * e;
        assert!((s.displacement - expect).abs() < 1e-9);
    }

    #[test]
    fn overdamped_closed_form_converges() {
        let s = spring_advance(
            200.0,
            1.5,
            SpringState {
                displacement: -1.0,
                velocity: 0.0,
            },
            4.0,
        );
        assert!(s.displacement.abs() < 0.05);
    }

    #[test]
    fn retarget_preserves_velocity() {
        let mut spring = Spring::new(FAST_SPATIAL, 0.0, 0.001);
        spring.set_target(1.0);
        assert!(spring.tick(0.05));
        let v_before = spring.velocity();
        let value_before = spring.value();
        assert!(v_before > 0.0);
        spring.set_target(0.0);
        assert_eq!(spring.velocity(), v_before);
        assert_eq!(spring.value(), value_before);
        assert!(spring.is_active());
    }

    #[test]
    fn settle_threshold_stops_spring() {
        let mut spring = Spring::new(DEFAULT_EFFECTS, 0.0, 0.01);
        spring.set_target(1.0);
        let mut ticks = 0;
        while spring.is_active() && ticks < 1000 {
            spring.tick(1.0 / 120.0);
            ticks += 1;
        }
        assert!(!spring.is_active());
        assert!((spring.value() - 1.0).abs() < 1e-9);
        assert!(spring.velocity() == 0.0);
        assert!(ticks < 200);
    }

    #[test]
    fn token_settle_times_are_finite_and_ordered() {
        let fast = spring_settle_seconds(800.0, 0.6, 0.001);
        let def = spring_settle_seconds(380.0, 0.8, 0.001);
        let slow = spring_settle_seconds(200.0, 0.8, 0.001);
        assert!(fast > 0.0 && fast < def && def < slow);
    }
}
