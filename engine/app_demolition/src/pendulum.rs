//! The wrecking ball (card 9-147, W7): a heavy ball on a rigid rod hung from a post beside the
//! tower. The player chooses where it is let go from, by the angle of the rod (the power keys) and
//! the side it swings to (the turn keys); Space lets it go and it swings down into the tower.
//!
//! The rod holds its length to a thousandth of a metre (measured, note section 5g), so the ball
//! runs on a circle of the rod's length about the post, and the path of the swing is that circle.

use crate::aim::{Aim, MAX_PITCH, MAX_POWER, MIN_PITCH, MIN_POWER};
use crate::guide::{DOTS, Guide};
use crate::level::Level;
use base::math::Vec3;

/// Where the rod is hung: the top of the post, metres.
pub const ANCHOR: Vec3 = Vec3::new(-6.0, 9.5, 0.0);
/// The shortest and the longest rod, metres: the lift of the aim (the up and down keys) picks the
/// length. A short rod meets the tower high, a long one low.
pub const MIN_ROD: f32 = 4.5;
pub const MAX_ROD: f32 = 8.5;
/// The density of the ball (a cannon ball is 5): about 21 kg.
pub const BALL_DENSITY: f32 = 20.0;
/// The lowest and the highest angle of the rod at the let-go, from the vertical, radians.
pub const MIN_RELEASE: f32 = 0.35;
pub const MAX_RELEASE: f32 = 1.48;
/// Instances the post, the rod and the ball held at the let-go point add to the scene at most.
pub const EXTRAS: usize = 40;
/// Space between two dots of the swing, metres along the circle.
const DOT_SPACING: f32 = 0.35;
/// Space between two dots of the drawn rod, metres, and the most dots it has.
pub const ROD_DOT_SPACING: f32 = 0.4;
pub const MAX_ROD_DOTS: u8 = 30;

/// Half the size of the post, metres.
pub const POST_HALF: f32 = 0.15;
/// The radius of the sphere the physics knows the top of the post by, metres.
pub const POST_RADIUS: f32 = 0.1;
/// How far behind the swing (towards +z) the drawn post stands, metres, so the ball does not pass
/// through it.
pub const POST_BEHIND: f32 = 1.5;

/// The length of the rod for `aim`: from the shortest at the lowest lift to the longest at the
/// highest.
#[must_use]
pub fn rod_length(aim: &Aim) -> f32 {
    let along = (aim.pitch() - MIN_PITCH) / (MAX_PITCH - MIN_PITCH);
    MIN_ROD + along.clamp(0.0, 1.0) * (MAX_ROD - MIN_ROD)
}

/// The angle of the rod from the vertical at the let-go for `aim`: the power, from its lowest to
/// its highest, picks the angle from its lowest to its highest.
#[must_use]
pub fn release_angle(aim: &Aim) -> f32 {
    let along = (aim.power() - MIN_POWER) / (MAX_POWER - MIN_POWER);
    MIN_RELEASE + along.clamp(0.0, 1.0) * (MAX_RELEASE - MIN_RELEASE)
}

/// The point on the circle of the rod at `angle` from the vertical, on the side the turn of `aim`
/// picks: negative angles are on the cannon's side of the post.
#[must_use]
pub fn on_circle(aim: &Aim, angle: f32) -> Vec3 {
    let rod = rod_length(aim);
    let (sin, cos) = base::dmath::sin_cos(angle);
    let (sin_yaw, cos_yaw) = base::dmath::sin_cos(aim.yaw());
    Vec3::new(
        ANCHOR.x + rod * sin * cos_yaw,
        ANCHOR.y - rod * cos,
        ANCHOR.z - rod * sin * sin_yaw,
    )
}

/// Where the ball is let go from for `aim`.
#[must_use]
pub fn release_at(aim: &Aim) -> Vec3 {
    on_circle(aim, -release_angle(aim))
}

/// The path of the swing for `aim` at the tower of `level`: dots along the circle from the let-go
/// point, the last where the ball first touches the floor or the tower.
#[must_use]
pub fn swing(aim: Aim, level: &Level) -> Guide {
    let mut guide = Guide::empty();
    let start = -release_angle(&aim);
    let step = DOT_SPACING / rod_length(&aim);
    let mut angle = start;
    let mut before = on_circle(&aim, angle);
    while angle < -start && guide.dots().len() < DOTS {
        angle += step;
        let at = on_circle(&aim, angle);
        if let Some(hit) = crate::guide::first_touch(before, at, level) {
            guide.set_hit(hit);
            break;
        }
        guide.push_dot(at);
        before = at;
    }
    guide
}

#[cfg(test)]
mod tests;
