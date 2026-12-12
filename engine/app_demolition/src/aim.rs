//! The cannon: where its muzzle is and how a shot leaves it. Plain numbers in, plain numbers out:
//! the aim is three values (yaw, pitch, power), which is also what a replay stores (design note
//! `demolition-game-v0`, section 5).

use base::dmath::sin_cos;
use base::math::Vec3;

/// Where the cannon stands (the centre of its muzzle), in metres.
pub const MUZZLE: Vec3 = Vec3::new(-9.0, 1.5, 0.0);
/// Yaw limit each side of straight at the tower, radians (about 29 degrees).
pub const MAX_YAW: f32 = 0.5;
/// Pitch limits, radians (a little below the horizontal is no use; nearly straight up is a joke).
pub const MIN_PITCH: f32 = 0.0;
pub const MAX_PITCH: f32 = 0.6;
/// Muzzle speed limits, metres per second: the range the feasibility measurement covered.
pub const MIN_POWER: f32 = 10.0;
pub const MAX_POWER: f32 = 40.0;
/// What one key press held for one frame turns or adds.
pub const TURN_STEP: f32 = 0.01;
pub const POWER_STEP: f32 = 0.25;

/// One aim: where the cannon points and how hard it shoots.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    yaw: f32,
    pitch: f32,
    power: f32,
}

/// `value` held between `low` and `high`; a value that is not a number gives `fallback`.
fn clamp(value: f32, low: f32, high: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(low, high)
    }
}

impl Default for Aim {
    /// Straight at the tower, a slight lift, a medium shot.
    fn default() -> Self {
        Self::new(0.0, 0.1, 25.0)
    }
}

impl Aim {
    /// An aim, each value held to its limits; a value that is not a number becomes straight on
    /// (yaw) or the lowest pitch or power.
    #[must_use]
    pub fn new(yaw: f32, pitch: f32, power: f32) -> Self {
        Self {
            yaw: clamp(yaw, -MAX_YAW, MAX_YAW, 0.0),
            pitch: clamp(pitch, MIN_PITCH, MAX_PITCH, MIN_PITCH),
            power: clamp(power, MIN_POWER, MAX_POWER, MIN_POWER),
        }
    }

    /// An aim for a constant, the values taken as they are: they must lie inside the limits (a test
    /// of the script checks that), as there is no clamping in a constant.
    #[must_use]
    pub const fn fixed(yaw: f32, pitch: f32, power: f32) -> Self {
        Self { yaw, pitch, power }
    }

    /// Turns the cannon by `yaw` and `pitch` radians and changes the power by `power` metres per
    /// second, all held to the limits.
    pub fn adjust(&mut self, yaw: f32, pitch: f32, power: f32) {
        *self = Self::new(self.yaw + yaw, self.pitch + pitch, self.power + power);
    }

    /// Turn to the left of the tower (positive) or right, radians.
    #[must_use]
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// Lift above the horizontal, radians.
    #[must_use]
    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// Muzzle speed, metres per second.
    #[must_use]
    pub fn power(&self) -> f32 {
        self.power
    }

    /// The direction a shot leaves in: +x at zero yaw, turned about the vertical axis by the yaw
    /// and lifted by the pitch. A unit vector.
    #[must_use]
    pub fn direction(&self) -> Vec3 {
        let (sin_yaw, cos_yaw) = sin_cos(self.yaw);
        let (sin_pitch, cos_pitch) = sin_cos(self.pitch);
        Vec3::new(cos_pitch * cos_yaw, sin_pitch, -cos_pitch * sin_yaw)
    }

    /// The velocity of a ball leaving the muzzle.
    #[must_use]
    pub fn velocity(&self) -> Vec3 {
        self.direction() * self.power
    }
}

#[cfg(test)]
mod tests;
