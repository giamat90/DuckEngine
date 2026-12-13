//! The aim guide (card 9-156): where the ball will go and where it will first touch. The player
//! cannot see the cannon, so this is what tells them where a shot would land without spending it.
//!
//! The path is worked out with the same steps as the physics (gravity, then the move, 1/60 s each,
//! no air drag), so it is the path the ball takes until it touches something. It looks only at the
//! floor and at the box the standing tower fills, not at boxes that have moved: with a tower half
//! fallen the marker says where the ball would hit the tower as it was.

use crate::aim::{Aim, MUZZLE};
use crate::game::BALL_RADIUS;
use crate::level::{EDGE, Level};
use app_sandbox3d::sandbox::DT;
use base::math::Vec3;
use physics::d3::STANDARD_GRAVITY;

/// Physics steps between two dots of the path: dense, so the dots read as the path itself.
pub const STEPS_PER_DOT: usize = 2;
/// Dots at most: 4 s of flight.
pub const DOTS: usize = 120;
/// Instances the guide adds to the scene at most: the dots and a last one where the ball touches.
pub const INSTANCES: usize = DOTS + 1;
/// Steps worked out at most: 6 s of flight, more than any shot takes to land.
const MAX_STEPS: usize = 360;
/// Points looked at along one step: a fast ball moves 0.7 m in a step, and a thin corner of the
/// tower could fall between two steps.
const LOOKS: u16 = 16;
/// Halvings of the last step to find where the ball touched.
const REFINE: u32 = 12;

/// The path of one shot.
#[derive(Clone, Copy, Debug)]
pub struct Guide {
    dots: [Vec3; DOTS],
    count: usize,
    hit: Option<Vec3>,
}

impl Guide {
    /// A guide with nothing to show.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            dots: [Vec3::ZERO; DOTS],
            count: 0,
            hit: None,
        }
    }

    /// Adds a dot to the path; the dot past the last place is not kept.
    pub(crate) fn push_dot(&mut self, at: Vec3) {
        if let Some(place) = self.dots.get_mut(self.count) {
            *place = at;
            self.count += 1;
        }
    }

    /// Sets where the path first touches.
    pub(crate) fn set_hit(&mut self, at: Vec3) {
        self.hit = Some(at);
    }

    /// The dots of the path, the muzzle end first.
    #[must_use]
    pub fn dots(&self) -> &[Vec3] {
        &self.dots[..self.count]
    }

    /// Where the centre of the ball is when it first touches the floor or the tower, `None` when
    /// it touches nothing in the time worked out.
    #[must_use]
    pub fn hit(&self) -> Option<Vec3> {
        self.hit
    }
}

/// Whether a ball centred at `at` touches the floor or the box the tower of `level` fills.
fn touches(at: Vec3, level: &Level) -> bool {
    let on_floor = at.y <= BALL_RADIUS;
    let half_x = f32::from(level.wide) * EDGE / 2.0 + BALL_RADIUS;
    let half_z = f32::from(level.deep) * EDGE / 2.0 + BALL_RADIUS;
    let top = f32::from(level.high) * EDGE + BALL_RADIUS;
    let in_tower = at.x.abs() <= half_x && at.z.abs() <= half_z && at.y <= top;
    on_floor || in_tower
}

/// The first point of the straight move from `before` (touching nothing) to `after` that touches,
/// found by looking at [`LOOKS`] points along it and then halving the last gap; `None` when none
/// of them touches.
pub(crate) fn first_touch(before: Vec3, after: Vec3, level: &Level) -> Option<Vec3> {
    let along = |n: u16| before + (after - before) * (f32::from(n) / f32::from(LOOKS));
    let first = (1..=LOOKS).find(|n| touches(along(*n), level))?;
    let (mut free, mut inside) = (along(first - 1), along(first));
    for _ in 0..REFINE {
        let middle = (free + inside) * 0.5;
        if touches(middle, level) {
            inside = middle;
        } else {
            free = middle;
        }
    }
    Some(inside)
}

/// The guide of a shot fired with `aim` at the tower of `level`.
#[must_use]
pub fn predict(aim: Aim, level: &Level) -> Guide {
    let mut guide = Guide::empty();
    let (mut at, mut velocity) = (MUZZLE, aim.velocity());
    for step in 1..=MAX_STEPS {
        velocity += STANDARD_GRAVITY * DT;
        let before = at;
        at += velocity * DT;
        if let Some(hit) = first_touch(before, at, level) {
            guide.hit = Some(hit);
            break;
        }
        if step % STEPS_PER_DOT == 0 && guide.count < DOTS {
            guide.dots[guide.count] = at;
            guide.count += 1;
        }
    }
    guide
}

#[cfg(test)]
mod tests;
