/// A 0-to-1 weight that eases toward on or off (hover and press fades).
/// `Fade::holding(seconds)` keeps it on for at least that long after
/// `active` turns false, so a quick tap is still visible.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Fade {
    value: f32,
    target: f32,
    active: bool,
    hold: f32,
    minimum_on: f32,
}

impl Fade {
    pub(crate) fn holding(minimum_on: f32) -> Self {
        Fade {
            minimum_on,
            ..Default::default()
        }
    }

    pub(crate) fn update(&mut self, active: bool, dt: f32, half_life: f32) -> f32 {
        self.active = active;
        self.hold = if active {
            self.minimum_on
        } else {
            (self.hold - dt).max(0.0)
        };
        self.target = if active || self.hold > 0.0 { 1.0 } else { 0.0 };
        self.value = animate_towards(self.value, self.target, dt, half_life);
        self.value
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.value == self.target && (self.active || self.hold <= 0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ease {
    // Take it easey  (get it, ease -> easey? ...ik im not funny)
    Linear,
    EaseOutQuad,
    EaseInOutQuad,
    EaseOutCubic,
    EaseInOutCubic,
    EaseOutQuart,
    EaseOutExpo,
    EaseOutBack,
}

impl Ease {
    #[inline]
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::Linear => t,
            Ease::EaseOutQuad => 1.0 - (1.0 - t) * (1.0 - t),
            Ease::EaseInOutQuad => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Ease::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Ease::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
            Ease::EaseOutQuart => 1.0 - (1.0 - t).powi(4),
            Ease::EaseOutExpo => {
                if t >= 1.0 {
                    1.0
                } else {
                    1.0 - 2.0f32.powf(-10.0 * t)
                }
            }
            Ease::EaseOutBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
        }
    }
}

pub struct Motion;

impl Motion {
    pub const MICRO: f32 = 0.016;
    pub const INSTANT: f32 = 0.030;
    pub const SNAPPY: f32 = 0.045;
    pub const FLUID: f32 = 0.060;
    pub const GENTLE: f32 = 0.090;

    pub fn standard_spring() -> Spring {
        Spring {
            stiffness: 400.0,
            damping: 25.0,
            ..Default::default()
        }
    }

    pub fn snappy_spring() -> Spring {
        Spring {
            stiffness: 450.0,
            damping: 32.0,
            ..Default::default()
        }
    }

    pub fn fluid_spring() -> Spring {
        Spring {
            stiffness: 300.0,
            damping: 26.0,
            ..Default::default()
        }
    }
}

// exponential decay keeps this frame rate independent regardless of dt
#[inline]
pub fn animate_towards(current: f32, target: f32, dt: f32, half_life: f32) -> f32 {
    if (current - target).abs() < 1e-4 {
        return target;
    }
    let decay = (-dt * (std::f32::consts::LN_2 / half_life.max(1e-4))).exp();
    target + (current - target) * decay
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Default for Spring {
    fn default() -> Self {
        Spring {
            value: 0.0,
            velocity: 0.0,
            target: 0.0,
            stiffness: 320.0,
            damping: 26.0,
        }
    }
}

impl Spring {
    pub fn new(initial: f32) -> Self {
        Spring {
            value: initial,
            target: initial,
            ..Default::default()
        }
    }

    pub fn with_physics(initial: f32, stiffness: f32, damping: f32) -> Self {
        Spring {
            value: initial,
            target: initial,
            stiffness,
            damping,
            velocity: 0.0,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn update(&mut self, dt: f32) {
        let dt = dt.min(0.05); // clamp avoids blowup after a stall
        let displacement = self.value - self.target;
        let spring_force = -self.stiffness * displacement;
        let damping_force = -self.damping * self.velocity;
        let acceleration = spring_force + damping_force;

        self.velocity += acceleration * dt;
        self.value += self.velocity * dt;

        if displacement.abs() < 0.0005 && self.velocity.abs() < 0.0005 {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    #[inline]
    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.0005 && self.velocity.abs() < 0.0005
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Ease; 8] = [
        Ease::Linear,
        Ease::EaseOutQuad,
        Ease::EaseInOutQuad,
        Ease::EaseOutCubic,
        Ease::EaseInOutCubic,
        Ease::EaseOutQuart,
        Ease::EaseOutExpo,
        Ease::EaseOutBack,
    ];

    #[test]
    fn eases_hit_both_ends() {
        for ease in ALL {
            assert!(ease.sample(0.0).abs() < 1e-5, "{ease:?}");
            assert!((ease.sample(1.0) - 1.0).abs() < 1e-5, "{ease:?}");
        }
    }

    #[test]
    fn ease_clamps_input() {
        assert_eq!(Ease::Linear.sample(-3.0), 0.0);
        assert_eq!(Ease::Linear.sample(3.0), 1.0);
    }

    #[test]
    fn animate_towards_halves_per_half_life() {
        let v = animate_towards(0.0, 1.0, 0.1, 0.1);
        assert!((v - 0.5).abs() < 1e-4);
    }

    #[test]
    fn animate_towards_snaps_when_close() {
        assert_eq!(animate_towards(0.99999, 1.0, 0.016, 0.1), 1.0);
    }

    #[test]
    fn spring_settles_on_target() {
        let mut spring = Motion::standard_spring();
        spring.set_target(10.0);
        assert!(!spring.is_settled());
        for _ in 0..1000 {
            spring.update(1.0 / 60.0);
        }
        assert!(spring.is_settled());
        assert_eq!(spring.value, 10.0);
    }

    #[test]
    fn new_spring_is_settled() {
        assert!(Spring::new(3.0).is_settled());
    }

    #[test]
    fn a_one_frame_press_stays_on_for_the_minimum_time() {
        let mut fade = Fade::holding(0.08);
        fade.update(true, 0.01, Motion::SNAPPY); // the tap frame

        let mut previous = fade.value;
        for _ in 0..7 {
            // 70 ms later it is still inside the hold, so it keeps rising
            let value = fade.update(false, 0.01, Motion::SNAPPY);
            assert!(value > previous);
            previous = value;
        }

        for _ in 0..3 {
            fade.update(false, 0.01, Motion::SNAPPY); // the hold runs out here
        }
        let before = fade.value;
        let after = fade.update(false, 0.01, Motion::SNAPPY);
        assert!(after < before); // now it is falling
    }

    #[test]
    fn a_held_fade_settles_and_a_released_one_settles_back_at_zero() {
        let mut fade = Fade::holding(0.08);

        for _ in 0..200 {
            fade.update(true, 0.016, Motion::SNAPPY);
        }
        assert!(fade.is_settled()); // held and arrived: no more frames needed

        fade.update(false, 0.016, Motion::SNAPPY);
        assert!(!fade.is_settled()); // released: still has to hold and fade out

        for _ in 0..200 {
            fade.update(false, 0.016, Motion::SNAPPY);
        }
        assert!(fade.is_settled());
        assert_eq!(fade.value, 0.0);
    }
}
