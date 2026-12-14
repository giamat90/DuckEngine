//! The automatic attitude hold: a pulse law on the stop error predicted for braking at full thrust.

use base::dmath::atan2;
use base::math::{Quat, Vec3};

/// Width of the proportional band of the hold (rad).
pub const BAND: f32 = 0.03;

/// Below this the vector part of a rotation is taken as zero.
const TINY: f32 = 1.0e-6;

/// The turn that `q` makes, as axis times angle, the short way round.
#[must_use]
pub fn rotation_vector(q: Quat) -> Vec3 {
    let sign = if q.w < 0.0 { -1.0 } else { 1.0 };
    let v = Vec3::new(q.x, q.y, q.z) * sign;
    let s = v.length();
    if s < TINY {
        return v * 2.0;
    }
    v * (2.0 * atan2(s, q.w * sign) / s)
}

/// The share of the step the thruster of one axis fires, from -1 to +1: the stop error predicted
/// for braking at full thrust from now on, `error - rate * |rate| / (2 accel)`, minus a damping
/// term, over `band`. Far from the target this is full thrust towards it (and full braking in
/// time); within `band` of the curve it is proportional, so that the pilot settles and does not
/// chatter. `accel` is the acceleration of full thrust along this axis.
#[must_use]
pub fn pulse(error: f32, rate: f32, accel: f32, band: f32) -> f32 {
    let tau = 2.0 * (band / accel).sqrt();
    let predicted = error - rate * (rate.abs() / (2.0 * accel) + tau);
    (predicted / band).clamp(-1.0, 1.0)
}
