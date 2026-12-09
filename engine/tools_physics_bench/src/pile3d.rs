//! The hit pile of the 3D benchmark (card 9-108): a lattice of unit cubes in touch and fast balls
//! that fly into one face of it, so that the time of impact holds back many bodies that are not
//! followed (the cubes the balls meet and those they push). The swarm and spread rows of cards
//! 9-78 and 9-97 hold no pair back, so they cannot show what the list of held bodies of card 9-104
//! (`reach`) costs; this one does.

use crate::error::BenchError;
use crate::scene::DT;
use crate::swarm3d::{MeasuredSwarm, SwarmRun, measure_runs, run_world};
use base::math::Vec3;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

/// Speed of a ball along x, in metres per second: 5 m a step at 60 Hz, well above the follow limit
/// of the time of impact (one metre a step).
pub const BALL_SPEED: f32 = 300.0;

/// The step counts the report times a pile over: a whole run, then its first steps alone (the second entry is the short run, which `pile_section` names in its text), where the
/// time of impact holds the most bodies back and a mean over the whole run dilutes the cost (card
/// 9-111).
pub const PILE_STEPS: [u32; 2] = [30, 12];

/// Half side of a cube, in metres.
const HALF: f32 = 0.5;

/// Radius of a ball, in metres.
const RADIUS: f32 = 0.4;

/// Where the balls start before the face of the pile, in metres.
const RUN_UP: f32 = 3.0;

/// Pair and manifold capacity per body.
const PAIRS_PER_BODY: u32 = 12;

/// One row of the pile table: cubes on a side of the lattice and the balls flying at it, one in
/// front of each of the first cells of the face, then a layer behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pile {
    /// Cubes on a side of the lattice (the lattice has `side` cubed).
    pub side: u32,
    /// Fast balls.
    pub balls: u32,
}

impl Pile {
    /// Bodies of the world: the cubes and the balls.
    #[must_use]
    pub const fn bodies(self) -> u32 {
        self.side * self.side * self.side + self.balls
    }
}

/// The rows of the report: a small pile hit by a ball in front of every cube of its face, a larger
/// one hit by a tenth of that, and the larger one hit by a ball in front of every cube of its face.
pub const PILE_ROWS: [Pile; 3] = [
    Pile { side: 6, balls: 36 },
    Pile {
        side: 10,
        balls: 10,
    },
    Pile {
        side: 10,
        balls: 100,
    },
];

/// The world of `pile` and the starting positions of its bodies, the cubes first.
fn build(pile: Pile) -> Result<(World, Vec<Vec3>), PhysicsError> {
    debug_assert!(pile.side <= 255, "cell() holds a side of at most 255 cubes");
    let capacity = pile.bodies() * PAIRS_PER_BODY;
    let mut world = World::new(WorldConfig {
        max_bodies: pile.bodies(),
        gravity: Vec3::ZERO,
        max_pairs: capacity,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: capacity,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })?;
    let mut start = Vec::with_capacity(pile.bodies() as usize);
    let cell = |n: u32| f32::from(u8::try_from(n).unwrap_or(0));
    let layer = pile.side * pile.side;
    for index in 0..pile.side * layer {
        let at = Vec3::new(
            cell(index % pile.side),
            cell((index / pile.side) % pile.side),
            cell(index / layer),
        );
        world.create_body(&BodyDesc::new(
            BodyKind::Dynamic,
            at,
            Shape3::Box {
                half_extents: Vec3::splat(HALF),
            },
        ))?;
        start.push(at);
    }
    for ball in 0..pile.balls {
        let behind = f32::from(u16::try_from(ball / layer).unwrap_or(0));
        let at = Vec3::new(
            -RUN_UP - behind * RUN_UP,
            cell(ball % pile.side),
            cell((ball / pile.side) % pile.side),
        );
        world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(BALL_SPEED, 0.0, 0.0),
            ..BodyDesc::new(BodyKind::Dynamic, at, Shape3::Sphere { radius: RADIUS })
        })?;
        start.push(at);
    }
    Ok((world, start))
}

/// Builds `pile` and steps it `steps` times, timing each step.
///
/// # Errors
/// Any [`PhysicsError`] of the build or of a step.
pub fn run_pile(pile: Pile, steps: u32) -> Result<SwarmRun, PhysicsError> {
    let (world, start) = build(pile)?;
    run_world(world, &start, steps)
}

/// Runs `pile` for `steps` steps once as warm-up and `iterations` times timed, each on a fresh
/// world (the protocol of the swarm of card 9-78).
///
/// # Errors
/// [`BenchError::NothingToMeasure`] when `iterations` or `steps` is zero, or an error of a run.
pub fn measure_pile(pile: Pile, steps: u32, iterations: u32) -> Result<MeasuredSwarm, BenchError> {
    measure_runs(steps, iterations, || run_pile(pile, steps))
}

/// The farthest any cube (not ball) of `pile` moved from its place in `steps` steps, in metres:
/// a cube moves only when a hit reached it, so this shows that the balls hit the pile.
///
/// # Errors
/// Any [`PhysicsError`] of the build or of a step.
pub fn cubes_moved(pile: Pile, steps: u32) -> Result<f32, PhysicsError> {
    let (mut world, start) = build(pile)?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    let cubes = (pile.side * pile.side * pile.side) as usize;
    Ok(world
        .iter()
        .zip(&start)
        .take(cubes)
        .map(|((_, body), from)| (body.position() - *from).length())
        .fold(0.0, f32::max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_builds_its_cubes_and_then_its_balls() -> Result<(), PhysicsError> {
        let pile = Pile { side: 3, balls: 4 };
        let (world, start) = build(pile)?;
        assert_eq!(world.iter().count(), pile.bodies() as usize);
        assert_eq!(start.len(), pile.bodies() as usize);
        // The last cube of the lattice and the first ball in front of it.
        assert_eq!(start[26], Vec3::new(2.0, 2.0, 2.0));
        assert_eq!(start[27], Vec3::new(-RUN_UP, 0.0, 0.0));
        Ok(())
    }
}
