//! The spread swarm of the 3D benchmark (card 9-97): [`SPREAD_CUBES`] unit cubes at rest, three
//! metres apart in a lattice, and a few fast balls flying through the lanes between them. No pair
//! closes, so nothing meets (a ball may share a pair list with a cube or a ball behind it, none comes closer); what a step costs is the search for meetings that every followed
//! ball makes against all the other bodies (cards 9-59, 9-84), and the rows grow the number of
//! fast balls from none to 300 on the same cubes. The swarm of card 9-78 keeps all its bodies
//! close together and so cannot show how that search grows with the bodies far from the path.

use crate::error::BenchError;
use crate::scene::DT;
use crate::swarm3d::{MeasuredSwarm, SwarmRun, measure_runs, run_world};
use base::math::Vec3;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

/// Cubes on a side of the lattice.
const SIDE: u32 = 15;

/// Cubes of the lattice.
pub const SPREAD_CUBES: u32 = SIDE * SIDE * SIDE;

/// Distance between the centres of two neighbouring cubes, in metres.
const PITCH: f32 = 3.0;

/// Half side of a cube, in metres.
const HALF: f32 = 0.5;

/// Radius of a fast ball, in metres.
const RADIUS: f32 = 0.25;

/// Speed of a fast ball along x, in metres per second: 2.8 m a step at 60 Hz, above the follow
/// limit of the time of impact (one metre a step).
pub const FAST_SPEED: f32 = 170.0;

/// The speed above which the time of impact follows a body at 60 Hz (one metre a step).
const FOLLOW_SPEED: f32 = 60.0;

const _: () = assert!(FAST_SPEED > FOLLOW_SPEED);

// The lattice cell and the lane indexes are converted through `u8`, the layer of balls through `u16`.
const _: () = assert!(SIDE <= 255);

/// Lanes between the cubes, along x: one between each two neighbouring cubes in y and in z.
const LANES: u32 = (SIDE - 1) * (SIDE - 1);

/// Where a lane lies between two cubes, as a share of the pitch (half way); balls start that far
/// before the first cube.
const LANE_OFFSET: f32 = 0.5;

/// Gap, along x, between two balls that share a lane (they fly at one speed and never meet).
const BALL_GAP: f32 = PITCH;

/// Pair and manifold capacity per body (a cube meets no one; a ball may be paired with a few).
const PAIRS_PER_BODY: u32 = 8;

/// One row of the spread table: how many balls are fast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// Fast balls flying through the lattice.
    pub fast: u32,
}

impl Spread {
    /// Bodies of the world: the cubes and the balls.
    #[must_use]
    pub const fn bodies(self) -> u32 {
        SPREAD_CUBES + self.fast
    }
}

/// The rows of the report: no fast ball (the floor of the cubes alone), one, 30 and 300.
pub const SPREAD_ROWS: [Spread; 4] = [
    Spread { fast: 0 },
    Spread { fast: 1 },
    Spread { fast: 30 },
    Spread { fast: 300 },
];

/// The world of `spread` and the starting positions of its bodies, in creation order.
fn build(spread: Spread) -> Result<(World, Vec<Vec3>), PhysicsError> {
    let capacity = spread.bodies() * PAIRS_PER_BODY;
    let mut world = World::new(WorldConfig {
        max_bodies: spread.bodies(),
        gravity: Vec3::ZERO,
        max_pairs: capacity,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: capacity,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })?;
    let mut start = Vec::with_capacity(spread.bodies() as usize);
    let cell = |n: u32| f32::from(u8::try_from(n % SIDE).unwrap_or(0));
    for index in 0..SPREAD_CUBES {
        let at = Vec3::new(cell(index / (SIDE * SIDE)), cell(index / SIDE), cell(index)) * PITCH;
        world.create_body(&BodyDesc::new(
            BodyKind::Dynamic,
            at,
            Shape3::Box {
                half_extents: Vec3::splat(HALF),
            },
        ))?;
        start.push(at);
    }
    for ball in 0..spread.fast {
        let lane = ball % LANES;
        let behind = f32::from(u16::try_from(ball / LANES).unwrap_or(0));
        let across = |n: u32| f32::from(u8::try_from(n % (SIDE - 1)).unwrap_or(0));
        let at = Vec3::new(
            -PITCH * LANE_OFFSET - behind * BALL_GAP,
            (across(lane / (SIDE - 1)) + LANE_OFFSET) * PITCH,
            (across(lane) + LANE_OFFSET) * PITCH,
        );
        world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(FAST_SPEED, 0.0, 0.0),
            ..BodyDesc::new(BodyKind::Dynamic, at, Shape3::Sphere { radius: RADIUS })
        })?;
        start.push(at);
    }
    Ok((world, start))
}

/// How far the bodies of a spread moved: the cubes (at rest, nothing may move them) and the balls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadMoves {
    /// The most any cube moved, in metres.
    pub cubes_most: f32,
    /// The least any ball moved, in metres (infinite when there is no ball).
    pub balls_least: f32,
    /// The most any ball moved, in metres.
    pub balls_most: f32,
}

/// Steps `spread` `steps` times and reports how far the cubes and the balls moved, body by body.
///
/// # Errors
/// Any [`PhysicsError`] of the build or of a step.
pub fn spread_moves(spread: Spread, steps: u32) -> Result<SpreadMoves, PhysicsError> {
    let (mut world, start) = build(spread)?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    let mut found = SpreadMoves {
        cubes_most: 0.0,
        balls_least: f32::INFINITY,
        balls_most: 0.0,
    };
    for (((_, body), from), index) in world.iter().zip(&start).zip(0..) {
        let moved = (body.position() - *from).length();
        if index < SPREAD_CUBES {
            found.cubes_most = found.cubes_most.max(moved);
        } else {
            found.balls_least = found.balls_least.min(moved);
            found.balls_most = found.balls_most.max(moved);
        }
    }
    Ok(found)
}

/// Builds `spread` and steps it `steps` times, timing each step.
///
/// # Errors
/// Any [`PhysicsError`] of the build or of a step.
pub fn run_spread(spread: Spread, steps: u32) -> Result<SwarmRun, PhysicsError> {
    let (world, start) = build(spread)?;
    run_world(world, &start, steps)
}

/// Runs `spread` for `steps` steps once as warm-up and `iterations` times timed, each on a fresh
/// world (the protocol of the swarm of card 9-78).
///
/// # Errors
/// [`BenchError::NothingToMeasure`] when `iterations` or `steps` is zero, or an error of a run.
pub fn measure_spread(
    spread: Spread,
    steps: u32,
    iterations: u32,
) -> Result<MeasuredSwarm, BenchError> {
    measure_runs(steps, iterations, || run_spread(spread, steps))
}
