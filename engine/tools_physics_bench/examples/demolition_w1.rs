//! Card 9-143: feasibility of the demolition game's shot (design note `demolition-game-v0.md`,
//! section 4). A tower of 300 boxes is hit from the side by a sphere at 10, 20, 30 and 40 m/s from
//! 20 start points each; the example prints one line per shot and a summary. Report only: it gates
//! nothing. Run: `cargo run --release -p tools_physics_bench --example demolition_w1`.

use base::math::{Quat, Vec3};
use jobs::scheduler::IScheduler;
use physics::core::PhysicsError;
use physics::d3;
use platform::threads::StdThreads;
use std::sync::Arc;
use std::time::Instant;

const DT: f32 = 1.0 / 60.0;
const EDGE: f32 = 0.5;
const HALF: f32 = EDGE / 2.0;
const WIDE: u8 = 6;
const DEEP: u8 = 5;
const HIGH: u8 = 10;
const TOWER_DENSITY: f32 = 1.0;
const SPHERE_RADIUS: f32 = 0.4;
const SPHERE_DENSITY: f32 = 5.0;
const SPHERE_ANGULAR_DAMPING: f32 = 2.0;
/// Distance from the sphere's centre to the tower's face at the start of a shot (m).
const RUN_UP: f32 = 3.0;
const SPEEDS: [f32; 4] = [10.0, 20.0, 30.0, 40.0];
const HEIGHTS: [f32; 5] = [0.5, 1.25, 2.0, 2.75, 3.5];
const SIDE_OFFSETS: [f32; 4] = [0.0, 0.1, 0.2, 0.3];
const FLOOR_HALF: f32 = 30.0;
const KILL_HEIGHT: f32 = -2.0;
const MAX_BODIES: u32 = 320;
const MAX_PAIRS: u32 = 8192;
/// Steps timed from the first hit, and the limit for the pile to fall asleep (20 s).
const TIMED_STEPS: usize = 300;
const SLEEP_LIMIT_STEPS: usize = 1200;
/// Steps the sphere may take to reach the tower (the slowest shot needs 18).
const MAX_RUN_UP_STEPS: usize = 120;
const WORKERS: u32 = 4;
const PASS_SINK: f32 = 0.05;
const PASS_MEDIAN_MS: f64 = 8.0;
const PASS_P95_MS: f64 = 13.0;

type Failure = Box<dyn std::error::Error>;

fn pool(workers: u32) -> Result<Arc<dyn IScheduler>, Failure> {
    Ok(Arc::new(jobs::pool::WorkStealingPool::new(
        workers,
        &StdThreads::new(),
    )?))
}

fn execution(workers: u32) -> Result<d3::SolverExecution, Failure> {
    Ok(d3::SolverExecution {
        scheduler: Some(pool(workers)?),
        simd: false,
        chunk: d3::DEFAULT_CHUNK,
    })
}

struct Scene {
    world: d3::World,
    boxes: Vec<d3::BodyHandle>,
    sphere: d3::BodyHandle,
}

fn new_world(max_joints: u32) -> Result<d3::World, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies: MAX_BODIES,
        gravity: d3::STANDARD_GRAVITY,
        max_pairs: MAX_PAIRS,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: MAX_PAIRS,
        max_joints,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver: d3::SolverConfig::default(),
        sleep: d3::SleepConfig::DEFAULT,
    })?;
    world.create_body(&d3::BodyDesc::new(
        d3::BodyKind::Static,
        Vec3::new(0.0, -1.0, 0.0),
        d3::Shape3::Box {
            half_extents: Vec3::new(FLOOR_HALF, 1.0, FLOOR_HALF),
        },
    ))?;
    Ok(world)
}

/// The centres of the 300 boxes, level by level.
fn tower_positions() -> Vec<Vec3> {
    let centred = |index: u8, count: u8| (f32::from(index) - (f32::from(count) - 1.0) / 2.0) * EDGE;
    let cells =
        (0..HIGH).flat_map(|y| (0..DEEP).flat_map(move |z| (0..WIDE).map(move |x| (x, y, z))));
    cells
        .map(|(x, y, z)| {
            Vec3::new(
                centred(x, WIDE),
                HALF + f32::from(y) * EDGE,
                centred(z, DEEP),
            )
        })
        .collect()
}

fn build(speed: f32, height: f32, side: f32) -> Result<Scene, PhysicsError> {
    let mut world = new_world(0)?;
    let mut boxes = Vec::new();
    for at in &tower_positions() {
        let desc = d3::BodyDesc {
            density: TOWER_DENSITY,
            ..d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                *at,
                d3::Shape3::Box {
                    half_extents: Vec3::splat(HALF),
                },
            )
        };
        boxes.push(world.create_body(&desc)?);
    }
    let face = -f32::from(WIDE) * EDGE / 2.0;
    let sphere = world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(speed, 0.0, 0.0),
        density: SPHERE_DENSITY,
        angular_damping: SPHERE_ANGULAR_DAMPING,
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(face - RUN_UP, height, side),
            d3::Shape3::Sphere {
                radius: SPHERE_RADIUS,
            },
        )
    })?;
    Ok(Scene {
        world,
        boxes,
        sphere,
    })
}

/// The lowest corner of a box over the floor (negative: below the floor's top).
fn lowest_corner(body: &d3::Body) -> f32 {
    let rotation: Quat = body.rotation();
    let reach: f32 = [Vec3::X, Vec3::Y, Vec3::Z]
        .iter()
        .map(|axis| rotation.rotate(*axis).y.abs() * HALF)
        .sum();
    body.position().y - reach
}

/// What one shot measured.
struct Shot {
    sink: f32,
    final_sink: f32,
    awake_at_end: usize,
    sphere_awake: bool,
    refused: bool,
    complete: bool,
    median_ms: f64,
    p95_ms: f64,
    asleep_after: Option<usize>,
    hash: u64,
}

/// The value `percent` of the way through a sorted list (nearest rank, rounded).
fn percentile(sorted: &[f64], percent: usize) -> f64 {
    let at = ((sorted.len().saturating_sub(1)) * percent + 50) / 100;
    sorted.get(at).copied().unwrap_or(0.0)
}

/// True once the sphere has reached the tower's face (its surface passes the face plane).
fn hit(scene: &Scene) -> bool {
    let face = -f32::from(WIDE) * EDGE / 2.0;
    scene
        .world
        .body(scene.sphere)
        .is_ok_and(|body| body.position().x + SPHERE_RADIUS >= face)
}

fn destroy_fallen(scene: &mut Scene) -> Result<(), PhysicsError> {
    let fallen: Vec<d3::BodyHandle> = scene
        .world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic)
        .filter(|(_, body)| body.position().y < KILL_HEIGHT)
        .map(|(handle, _)| handle)
        .collect();
    for handle in fallen {
        scene.world.destroy_body(handle)?;
    }
    Ok(())
}

fn all_asleep(world: &d3::World) -> bool {
    world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic)
        .all(|(_, body)| body.is_asleep())
}

fn deepest(scene: &Scene) -> f32 {
    scene
        .boxes
        .iter()
        .filter_map(|handle| scene.world.body(*handle).ok())
        .filter(|body| body.position().x.abs() < FLOOR_HALF && body.position().z.abs() < FLOOR_HALF)
        .map(lowest_corner)
        .fold(0.0, f32::min)
}

/// Runs one shot to the end of the sleep limit counted from the first hit.
fn shoot(speed: f32, height: f32, side: f32, workers: u32) -> Result<Shot, Failure> {
    let mut scene = build(speed, height, side)?;
    scene.world.set_execution(execution(workers)?);
    let mut times = Vec::new();
    let (mut sink, mut refused, mut complete) = (0.0_f32, false, true);
    let (mut since_hit, mut hit_seen, mut asleep_after) = (0_usize, false, None);
    let limit = MAX_RUN_UP_STEPS + SLEEP_LIMIT_STEPS;
    for _ in 0..limit {
        let started = Instant::now();
        if scene.world.step(DT).is_err() {
            refused = true;
            break;
        }
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        complete &= scene.world.pairs().is_complete() && scene.world.manifolds().is_complete();
        sink = sink.max(-deepest(&scene));
        destroy_fallen(&mut scene)?;
        hit_seen = hit_seen || hit(&scene);
        if !hit_seen {
            continue;
        }
        if times.len() < TIMED_STEPS {
            times.push(elapsed);
        }
        since_hit += 1;
        if asleep_after.is_none() && all_asleep(&scene.world) {
            asleep_after = Some(since_hit);
        }
        if since_hit >= SLEEP_LIMIT_STEPS {
            break;
        }
    }
    times.sort_by(f64::total_cmp);
    let awake_at_end = scene
        .world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic && !body.is_asleep())
        .count();
    let sphere_awake = scene
        .world
        .body(scene.sphere)
        .is_ok_and(|body| !body.is_asleep());
    Ok(Shot {
        sink,
        final_sink: -deepest(&scene),
        awake_at_end,
        sphere_awake,
        refused,
        complete,
        median_ms: percentile(&times, 50),
        p95_ms: percentile(&times, 95),
        asleep_after,
        hash: scene.world.state_hash(),
    })
}

/// The stretch of a rigid rod of 4 m that swings a sphere of density 20 from the horizontal.
fn rod_stretch() -> Result<f32, Failure> {
    const LENGTH: f32 = 4.0;
    let mut world = new_world(1)?;
    let anchor_at = Vec3::new(0.0, 10.0, 0.0);
    let anchor = world.create_body(&d3::BodyDesc::new(
        d3::BodyKind::Static,
        anchor_at,
        d3::Shape3::Sphere { radius: 0.1 },
    ))?;
    let ball = world.create_body(&d3::BodyDesc {
        density: 20.0,
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(LENGTH, 10.0, 0.0),
            d3::Shape3::Sphere {
                radius: SPHERE_RADIUS,
            },
        )
    })?;
    world.create_joint(&d3::JointDesc::new(
        anchor,
        ball,
        d3::Joint3::Distance(d3::DistanceJoint3::new(Vec3::ZERO, Vec3::ZERO, LENGTH)),
    ))?;
    let mut longest = LENGTH;
    for _ in 0..600 {
        world.step(DT)?;
        let at = world.body(ball)?.position();
        let apart = Vec3::new(at.x - anchor_at.x, at.y - anchor_at.y, at.z - anchor_at.z);
        longest = longest.max(apart.length());
    }
    Ok(longest - LENGTH)
}

/// `rest`: the control run, the sphere is placed far to the side and never touches the tower, so
/// the sink it prints is the tower settling under its own weight.
fn control() -> Result<(), Failure> {
    let shot = shoot(0.0, 0.5, 20.0, WORKERS)?;
    println!(
        "control (no hit): sink {:.4} m | asleep after {:?} steps | median {:.2} ms",
        shot.sink, shot.asleep_after, shot.median_ms
    );
    Ok(())
}

/// The worst values over all shots.
#[derive(Default)]
struct Totals {
    shots: u32,
    sink: f32,
    final_sink: f32,
    median_ms: f64,
    p95_ms: f64,
    refused: u32,
    incomplete: u32,
    not_asleep: u32,
    hash_mismatches: u32,
}

impl Totals {
    fn add(&mut self, shot: &Shot, hash_agrees: bool) {
        self.shots += 1;
        self.sink = self.sink.max(shot.sink);
        self.final_sink = self.final_sink.max(shot.final_sink);
        self.median_ms = self.median_ms.max(shot.median_ms);
        self.p95_ms = self.p95_ms.max(shot.p95_ms);
        self.refused += u32::from(shot.refused);
        self.incomplete += u32::from(!shot.complete);
        self.not_asleep += u32::from(shot.asleep_after.is_none());
        self.hash_mismatches += u32::from(!hash_agrees);
    }
}

fn print_shot(start: (f32, f32, f32), shot: &Shot) {
    let (speed, height, side) = start;
    println!(
        "{speed:4} {height:5} {side:4} | {:.4} | {:.4} | {} | {} | {:.2} | {:.2} | {:?} | awake {} sphere {} | {:016x}",
        shot.sink,
        shot.final_sink,
        shot.refused,
        shot.complete,
        shot.median_ms,
        shot.p95_ms,
        shot.asleep_after,
        shot.awake_at_end,
        shot.sphere_awake,
        shot.hash
    );
}

/// One start: the shot at 4 workers, again at 4 and once at 1 worker to compare hashes.
fn measure(start: (f32, f32, f32), totals: &mut Totals) -> Result<(), Failure> {
    let (speed, height, side) = start;
    let shot = shoot(speed, height, side, WORKERS)?;
    let again = shoot(speed, height, side, WORKERS)?;
    let single = shoot(speed, height, side, 1)?;
    print_shot(start, &shot);
    totals.add(&shot, shot.hash == again.hash && shot.hash == single.hash);
    Ok(())
}

fn starts() -> Vec<(f32, f32, f32)> {
    let mut all = Vec::new();
    for speed in SPEEDS {
        for height in HEIGHTS {
            all.extend(SIDE_OFFSETS.iter().map(|side| (speed, height, *side)));
        }
    }
    all
}

fn main() -> Result<(), Failure> {
    if std::env::args().nth(1).as_deref() == Some("rest") {
        return control();
    }
    println!(
        "speed height side | sink m | final sink m | refused | complete | median ms | p95 ms | asleep after | hash"
    );
    let mut totals = Totals::default();
    for start in starts() {
        measure(start, &mut totals)?;
    }
    println!(
        "summary: shots {} | worst sink {:.4} m (pass <= {PASS_SINK}), worst final sink {:.4} m | refused {} | incomplete {} | not asleep {} | worst median {:.2} ms (pass <= {PASS_MEDIAN_MS}) | worst p95 {:.2} ms (pass <= {PASS_P95_MS}) | hash mismatches {}",
        totals.shots,
        totals.sink,
        totals.final_sink,
        totals.refused,
        totals.incomplete,
        totals.not_asleep,
        totals.median_ms,
        totals.p95_ms,
        totals.hash_mismatches
    );
    println!("rod stretch: {:.4} m on 4 m", rod_stretch()?);
    Ok(())
}
