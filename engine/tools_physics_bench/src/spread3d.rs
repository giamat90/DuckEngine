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

/// Half the width of the ground slab, in metres: 40 km, a floor as wide as a level (card 9-98).
const SLAB_HALF: f32 = 20_000.0;

/// Half the thickness of the ground slab, in metres.
const SLAB_THICK: f32 = 0.5;

/// Where the top of the ground slab lies under the lattice, in metres: two metres under the lowest
/// cube, so nothing touches it.
const SLAB_DEPTH: f32 = -3.0;

/// One row of the spread table: how many balls are fast, where they start and whether a ground slab
/// lies under the cubes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// Fast balls flying through the lattice.
    pub fast: u32,
    /// True when the balls start in the middle of the lattice along x instead of before its first
    /// cube, so that half the cubes lie behind them (card 9-98).
    pub mid_block: bool,
    /// True when a static slab 40 km wide lies under the cubes (card 9-98): its path, as wide as
    /// itself, is the widest of the world.
    pub slab: bool,
}

impl Spread {
    /// `fast` balls that start before the lattice, and no slab.
    #[must_use]
    pub const fn new(fast: u32) -> Self {
        Self {
            fast,
            mid_block: false,
            slab: false,
        }
    }

    /// The same row with the balls starting in the middle of the lattice.
    #[must_use]
    pub const fn in_the_middle(self) -> Self {
        Self {
            mid_block: true,
            ..self
        }
    }

    /// The same row with a ground slab.
    #[must_use]
    pub const fn on_a_slab(self) -> Self {
        Self { slab: true, ..self }
    }

    /// Bodies of the world: the cubes, the balls and the slab if there is one.
    #[must_use]
    pub const fn bodies(self) -> u32 {
        SPREAD_CUBES + self.fast + self.slab as u32
    }
}

/// The rows of the report: no fast ball (the floor of the cubes alone), one, 30 and 300 that start
/// before the lattice, then 300 that start in the middle of it, without and with a ground slab.
pub const SPREAD_ROWS: [Spread; 6] = [
    Spread::new(0),
    Spread::new(1),
    Spread::new(30),
    Spread::new(300),
    Spread::new(300).in_the_middle(),
    Spread::new(300).in_the_middle().on_a_slab(),
];

/// The world of `spread`, empty.
fn empty_world(spread: Spread) -> Result<World, PhysicsError> {
    let capacity = spread.bodies() * PAIRS_PER_BODY;
    World::new(WorldConfig {
        max_bodies: spread.bodies(),
        gravity: Vec3::ZERO,
        max_pairs: capacity,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: capacity,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })
}

/// Puts the lattice of cubes in `world`, with the start of each in `start`.
fn add_cubes(world: &mut World, start: &mut Vec<Vec3>) -> Result<(), PhysicsError> {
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
    Ok(())
}

/// Puts the fast balls of `spread` in `world`, one in each lane and then a layer behind.
fn add_balls(world: &mut World, spread: Spread, start: &mut Vec<Vec3>) -> Result<(), PhysicsError> {
    let across = |n: u32| f32::from(u8::try_from(n % (SIDE - 1)).unwrap_or(0));
    let first = if spread.mid_block {
        f32::from(u8::try_from((SIDE - 1) / 2).unwrap_or(0)) * PITCH
    } else {
        -PITCH * LANE_OFFSET
    };
    for ball in 0..spread.fast {
        let lane = ball % LANES;
        let behind = f32::from(u16::try_from(ball / LANES).unwrap_or(0));
        let at = Vec3::new(
            first - behind * BALL_GAP,
            (across(lane / (SIDE - 1)) + LANE_OFFSET) * PITCH,
            (across(lane) + LANE_OFFSET) * PITCH,
        );
        world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(FAST_SPEED, 0.0, 0.0),
            ..BodyDesc::new(BodyKind::Dynamic, at, Shape3::Sphere { radius: RADIUS })
        })?;
        start.push(at);
    }
    Ok(())
}

/// The world of `spread` and the starting positions of its bodies, in creation order: the cubes,
/// the balls, the slab.
fn build(spread: Spread) -> Result<(World, Vec<Vec3>), PhysicsError> {
    let mut world = empty_world(spread)?;
    let mut start = Vec::with_capacity(spread.bodies() as usize);
    add_cubes(&mut world, &mut start)?;
    add_balls(&mut world, spread, &mut start)?;
    if spread.slab {
        let at = Vec3::new(0.0, SLAB_DEPTH - SLAB_THICK, 0.0);
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            at,
            Shape3::Box {
                half_extents: Vec3::new(SLAB_HALF, SLAB_THICK, SLAB_HALF),
            },
        ))?;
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
        } else if index < SPREAD_CUBES + spread.fast {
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
