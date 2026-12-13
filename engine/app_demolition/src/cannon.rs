//! The cannon the player cannot otherwise see (card 9-157): a barrel that turns with the aim and a
//! base it rests on, drawn at the muzzle of the aim. They are drawn only: no body, no entity, so
//! the physics does not know them and the hash of a game does not change.

use crate::aim::{Aim, MUZZLE};
use base::math::{Mat3, Vec3};

/// How many things are drawn: the barrel and the base.
pub const PIECES: usize = 2;
/// Half the size of the barrel (it is long along its own x), metres.
pub const BARREL_HALF: Vec3 = Vec3::new(0.9, 0.2, 0.2);
/// Half the size of the base, metres.
pub const BASE_HALF: Vec3 = Vec3::new(0.55, 0.65, 0.55);
/// The colour of both, a dark metal.
pub const COLOUR: [f32; 4] = [0.3, 0.3, 0.36, 1.0];

/// The turn of the barrel: its length lies along the direction of `aim`, turned by the yaw about
/// the vertical and lifted by the pitch.
#[must_use]
pub fn barrel_rotation(aim: &Aim) -> Mat3 {
    Mat3::from_rotation_y(aim.yaw()) * Mat3::from_rotation_z(aim.pitch())
}

/// The middle of the barrel: its far end is at the muzzle, where the ball leaves.
#[must_use]
pub fn barrel_centre(aim: &Aim) -> Vec3 {
    MUZZLE - aim.direction() * BARREL_HALF.x
}

/// The middle of the base, on the floor under the barrel when it is level.
#[must_use]
pub fn base_centre() -> Vec3 {
    Vec3::new(MUZZLE.x - BARREL_HALF.x, BASE_HALF.y, MUZZLE.z)
}

#[cfg(test)]
mod tests;
