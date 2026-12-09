//! The fast swarm of the 3D benchmark (card 9-78): [`SWARM_BODIES`] unit boxes in a block of
//! [`SWARM_SIDE`] on a side, in zero gravity, all sent at one speed along x. No pair closes, so
//! nothing meets and the block moves as one; what a step costs above the follow limit of the time
//! of impact (one metre a step, 60 m/s at 60 Hz) is the search for meetings that a followed body
//! makes against the others (cards 9-59, 9-62, 9-72). The rows: below and above the limit, the
//! boxes a few centimetres apart or in touch.

use crate::error::BenchError;
use crate::scene::{DT, NANOS_PER_SECOND};
use crate::stats::{Summary, summarize};
use base::math::Vec3;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};
use std::time::Instant;

/// Boxes on a side of the block.
pub const SWARM_SIDE: u8 = 6;

/// Boxes of the block.
pub const SWARM_BODIES: u32 = 216;

const _: () = assert!(SWARM_BODIES == (SWARM_SIDE as u32).pow(3));

/// Half side of a box, in metres.
const HALF: f32 = 0.5;

/// Pair and manifold capacity per box (a box in a block in touch has at most 26 neighbours).
const PAIRS_PER_BODY: u32 = 32;

/// One row of the swarm table: the speed of every box (m/s, along x) and the gap between two
/// neighbouring boxes (m; zero for boxes in touch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swarm {
    /// The speed of every box, in metres per second.
    pub speed: f32,
    /// The gap between two neighbouring boxes, in metres.
    pub gap: f32,
}

/// The rows of the report: 30 m/s (not followed), 170 m/s (followed before card 9-72 lifted the
/// cap of 180 m/s) and 250 m/s (followed only since), each with the boxes 5 cm apart and in touch.
pub const SWARMS: [Swarm; 6] = [
    Swarm {
        speed: 30.0,
        gap: 0.05,
    },
    Swarm {
        speed: 30.0,
        gap: 0.0,
    },
    Swarm {
        speed: 170.0,
        gap: 0.05,
    },
    Swarm {
        speed: 170.0,
        gap: 0.0,
    },
    Swarm {
        speed: 250.0,
        gap: 0.05,
    },
    Swarm {
        speed: 250.0,
        gap: 0.0,
    },
];

/// What a run of a swarm found and cost.
#[derive(Debug, Clone, PartialEq)]
pub struct SwarmRun {
    /// The least and the most any box moved, in metres.
    pub least_moved: f32,
    /// See [`Self::least_moved`].
    pub most_moved: f32,
    /// The state hash at the end (the replay hash).
    pub hash: u64,
    /// False when the pair list or the manifold list overflowed.
    pub complete: bool,
    /// Wall time of each step in nanoseconds.
    pub step_ns: Vec<f64>,
}

/// The world of `swarm` and the starting positions of its boxes.
fn build(swarm: Swarm) -> Result<(World, Vec<Vec3>), PhysicsError> {
    let capacity = SWARM_BODIES * PAIRS_PER_BODY;
    let mut world = World::new(WorldConfig {
        max_bodies: SWARM_BODIES,
        gravity: Vec3::ZERO,
        max_pairs: capacity,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: capacity,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })?;
    let pitch = 2.0 * HALF + swarm.gap;
    let mut start = Vec::with_capacity(SWARM_BODIES as usize);
    let side = u32::from(SWARM_SIDE);
    for index in 0..SWARM_BODIES {
        let cell = |n: u32| f32::from(u8::try_from(n % side).unwrap_or(0));
        let at = Vec3::new(cell(index / (side * side)), cell(index / side), cell(index)) * pitch;
        world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(swarm.speed, 0.0, 0.0),
            ..BodyDesc::new(
                BodyKind::Dynamic,
                at,
                Shape3::Box {
                    half_extents: Vec3::splat(HALF),
                },
            )
        })?;
        start.push(at);
    }
    Ok((world, start))
}

/// Builds `swarm` and steps it `steps` times, timing each step.
///
/// # Errors
/// Any [`PhysicsError`] of the build or of a step.
pub fn run_swarm(swarm: Swarm, steps: u32) -> Result<SwarmRun, PhysicsError> {
    let (world, start) = build(swarm)?;
    run_world(world, &start, steps)
}

/// Steps `world` `steps` times, timing each step, and reports how far each body moved from
/// `start` (in creation order), the replay hash and whether the lists held.
pub(crate) fn run_world(
    mut world: World,
    start: &[Vec3],
    steps: u32,
) -> Result<SwarmRun, PhysicsError> {
    let mut step_ns = Vec::with_capacity(steps as usize);
    for _ in 0..steps {
        let began = Instant::now();
        world.step(DT)?;
        step_ns.push(began.elapsed().as_secs_f64() * NANOS_PER_SECOND);
    }
    let (mut least_moved, mut most_moved) = (f32::INFINITY, 0.0_f32);
    for ((_, body), from) in world.iter().zip(start) {
        let moved = (body.position() - *from).length();
        least_moved = least_moved.min(moved);
        most_moved = most_moved.max(moved);
    }
    Ok(SwarmRun {
        least_moved,
        most_moved,
        hash: world.state_hash(),
        complete: world.pairs().is_complete() && world.manifolds().is_complete(),
        step_ns,
    })
}

/// The result of a timed measurement of a swarm.
#[derive(Debug, Clone)]
pub struct MeasuredSwarm {
    /// Nanoseconds per step: minimum, median and 95th percentile of all `samples`.
    pub time: Summary,
    /// Mean nanoseconds per step over all `samples`: unlike the median it sees a cost that sits in
    /// a few steps (the first ones of a hit pile).
    pub mean: f64,
    /// Step times pooled (iterations times steps).
    pub samples: usize,
    /// The last timed run.
    pub run: SwarmRun,
}

/// Runs `swarm` for `steps` steps once as warm-up and `iterations` times timed, each on a fresh
/// world (the protocol of the other timed scenes).
///
/// # Errors
/// [`BenchError::NothingToMeasure`] when `iterations` or `steps` is zero, or an error of a run.
pub fn measure_swarm(
    swarm: Swarm,
    steps: u32,
    iterations: u32,
) -> Result<MeasuredSwarm, BenchError> {
    measure_runs(steps, iterations, || run_swarm(swarm, steps))
}

/// The protocol of a timed swarm: one warm-up run, then `iterations` timed runs of `run`, their
/// step times pooled. Every run must end in the hash of the warm-up.
pub(crate) fn measure_runs(
    steps: u32,
    iterations: u32,
    run: impl Fn() -> Result<SwarmRun, PhysicsError>,
) -> Result<MeasuredSwarm, BenchError> {
    if iterations == 0 || steps == 0 {
        return Err(BenchError::NothingToMeasure);
    }
    let warm_up = run()?.hash;
    let mut samples = Vec::new();
    let mut last = None;
    for _ in 0..iterations {
        let mut timed = run()?;
        if timed.hash != warm_up {
            return Err(BenchError::NotAReplay);
        }
        samples.append(&mut timed.step_ns);
        last = Some(timed);
    }
    let count = samples.len();
    let mean =
        samples.iter().sum::<f64>() / f64::from(u32::try_from(count.max(1)).unwrap_or(u32::MAX));
    match (summarize(&mut samples), last) {
        (Some(time), Some(run)) => Ok(MeasuredSwarm {
            time,
            mean,
            samples: count,
            run,
        }),
        _ => Err(BenchError::NothingToMeasure),
    }
}
