//! Card 9-164 (S1 of the space courier note, `wiki/architecture/space-courier-game-v0.md`
//! section 4): is a free-flying astronaut with a gas unit flyable on the 3D physics? The body is a
//! capsule of 1.0 m by 0.5 m and 150 kg in zero gravity, the thrusters are forces and torques
//! applied for one step (`World::apply_force`, `World::apply_torque`), the gyroscopic term is on.
//! The pilot below is test code: a metered-pulse law on the predicted stop error, once for the
//! attitude and once for each axis of the position. Pass values are the ones proposed in the note (choice C5).

use base::dmath::atan2;
use base::math::{Quat, Vec3};
use base::rng::Pcg32;
use jobs::pool::WorkStealingPool;
use jobs::scheduler::IScheduler;
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    PhysicsError, Shape3, SleepConfig, SolverConfig, SolverExecution, World, WorldConfig,
};
use platform::threads::StdThreads;
use std::sync::Arc;

const DT: f32 = 1.0 / 60.0;
const MASS: f32 = 150.0;
const PUSH: f32 = 10.0;
/// Two thrusters of one push each, 0.4 m from the centre, make a couple of 8 N m.
const ARM: f32 = 0.4;
const TORQUE: f32 = 2.0 * PUSH * ARM;
/// Cold gas leaves the nozzle at about this speed (an assumption of the scene, not a measurement).
const EXHAUST_SPEED: f32 = 70.0;
const RADIUS: f32 = 0.25;
const HALF_HEIGHT: f32 = 0.25;
const STARTS: u64 = 20;
/// The centre of the astronaut should end here; the dock face is at x = 20.
const GOAL_X: f32 = 19.0;
/// Width of the proportional band of the pilot: 0.03 rad of attitude and 0.05 m of position.
const TURN_BAND: f32 = 0.03;
const PUSH_BAND: f32 = 0.05;

fn config(gyroscopic: bool) -> WorldConfig {
    WorldConfig {
        max_bodies: 16,
        gravity: Vec3::ZERO,
        max_pairs: 64,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig {
            gyroscopic,
            ..SolverConfig::DEFAULT
        },
        // A drifting body at 0.05 m/s would fall asleep and freeze: the game turns it off.
        sleep: SleepConfig::DISABLED,
    }
}

fn capsule_volume() -> f32 {
    let pi = std::f32::consts::PI;
    pi * RADIUS * RADIUS * 2.0 * HALF_HEIGHT + 4.0 / 3.0 * pi * RADIUS * RADIUS * RADIUS
}

struct Scene {
    world: World,
    astronaut: BodyHandle,
}

fn scene(
    gyroscopic: bool,
    position: Vec3,
    rotation: Quat,
    spin: Vec3,
) -> Result<Scene, PhysicsError> {
    let mut world = World::new(config(gyroscopic))?;
    // The dock: a box of 2 m, its face towards the astronaut at x = 20.
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(21.0, 0.0, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1.0, 1.0, 1.0),
        },
    ))?;
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        position,
        Shape3::Capsule {
            half_height: HALF_HEIGHT,
            radius: RADIUS,
        },
    );
    desc.density = MASS / capsule_volume();
    desc.rotation = rotation;
    desc.angular_velocity = spin;
    let astronaut = world.create_body(&desc)?;
    Ok(Scene { world, astronaut })
}

/// A unit vector drawn from the seeded generator.
fn random_axis(rng: &mut Pcg32) -> Vec3 {
    let draw = Vec3::new(
        rng.next_f32() * 2.0 - 1.0,
        rng.next_f32() * 2.0 - 1.0,
        rng.next_f32() * 2.0 - 1.0,
    );
    draw.normalized().unwrap_or(Vec3::new(1.0, 0.0, 0.0))
}

fn random_rotation(rng: &mut Pcg32) -> Quat {
    let axis = random_axis(rng);
    Quat::from_axis_angle(axis, rng.next_f32() * std::f32::consts::PI).unwrap_or(Quat::IDENTITY)
}

/// The turn that `q` makes, as axis times angle (the short way round).
fn rotation_vector(q: Quat) -> Vec3 {
    let sign = if q.w < 0.0 { -1.0 } else { 1.0 };
    let v = Vec3::new(q.x, q.y, q.z) * sign;
    let s = v.length();
    if s < 1.0e-6 {
        return v * 2.0;
    }
    v * (2.0 * atan2(s, q.w * sign) / s)
}

/// The thruster command along one axis, from -1 to +1 (the share of the step the thruster fires,
/// as a gas unit meters its pulses): the stop error predicted for braking at full thrust from now
/// on, `error - rate * |rate| / (2 accel)`, minus a damping term, over `sat`. Far from the target
/// this is full thrust towards it (and full braking in time); within `sat` of the curve it is
/// proportional, so that the pilot settles instead of chattering.
fn pulse(error: f32, rate: f32, accel: f32, sat: f32) -> f32 {
    let tau = 2.0 * (sat / accel).sqrt();
    let predicted = error - rate * (rate.abs() / (2.0 * accel) + tau);
    (predicted / sat).clamp(-1.0, 1.0)
}

/// What the pilot flies: the attitude to the identity, and the position to `goal` (or not).
struct Pilot {
    goal: Option<Vec3>,
    /// Gas for pushing, and gas for turning, as exhaust impulse over the exhaust speed (kg).
    push_gas: f32,
    turn_gas: f32,
    /// Kept for the steps in which the tilt is above this, the position is not flown.
    tilt_limit: f32,
}

impl Pilot {
    fn new(goal: Option<Vec3>) -> Self {
        Self {
            goal,
            push_gas: 0.0,
            turn_gas: 0.0,
            tilt_limit: 0.2,
        }
    }

    /// Commands for this step in body axes: (push, turn), each component -1, 0 or +1.
    fn command(&self, scene: &Scene) -> Result<(Vec3, Vec3), PhysicsError> {
        let body = scene.world.body(scene.astronaut)?;
        let q = body.rotation();
        let omega = q.conjugate().rotate(body.angular_velocity());
        // Turning to the identity: the error in body axes is the inverse turn.
        let err = rotation_vector(q.conjugate());
        let inv = body.inverse_inertia();
        let turn = Vec3::new(
            pulse(err.x, omega.x, TORQUE * inv.x, TURN_BAND),
            pulse(err.y, omega.y, TORQUE * inv.y, TURN_BAND),
            pulse(err.z, omega.z, TORQUE * inv.z, TURN_BAND),
        );
        let push = match self.goal {
            Some(goal) if err.length() < self.tilt_limit => {
                let to_goal = q.conjugate().rotate(goal - body.position());
                let v = q.conjugate().rotate(body.linear_velocity());
                let a = PUSH / MASS;
                Vec3::new(
                    pulse(to_goal.x, v.x, a, PUSH_BAND),
                    pulse(to_goal.y, v.y, a, PUSH_BAND),
                    pulse(to_goal.z, v.z, a, PUSH_BAND),
                )
            }
            _ => Vec3::ZERO,
        };
        Ok((push, turn))
    }

    fn fly_step(&mut self, scene: &mut Scene) -> Result<(), PhysicsError> {
        let (push, turn) = self.command(scene)?;
        let q = scene.world.body(scene.astronaut)?.rotation();
        scene
            .world
            .apply_force(scene.astronaut, q.rotate(push * PUSH))?;
        scene
            .world
            .apply_torque(scene.astronaut, q.rotate(turn * TORQUE))?;
        self.push_gas += (push.x.abs() + push.y.abs() + push.z.abs()) * PUSH * DT / EXHAUST_SPEED;
        self.turn_gas +=
            (turn.x.abs() + turn.y.abs() + turn.z.abs()) * 2.0 * PUSH * DT / EXHAUST_SPEED;
        scene.world.step(DT)
    }
}

fn spin_is_below(scene: &Scene, limit: f32) -> Result<bool, PhysicsError> {
    Ok(scene
        .world
        .body(scene.astronaut)?
        .angular_velocity()
        .length()
        < limit)
}

fn angular_momentum(scene: &Scene) -> Result<Vec3, PhysicsError> {
    let body = scene.world.body(scene.astronaut)?;
    let q = body.rotation();
    let inv = body.inverse_inertia();
    let local = q.conjugate().rotate(body.angular_velocity());
    Ok(q.rotate(Vec3::new(local.x / inv.x, local.y / inv.y, local.z / inv.z)))
}

#[test]
fn the_astronaut_weighs_what_the_scene_says() -> Result<(), PhysicsError> {
    let s = scene(true, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO)?;
    let mass = s.world.body(s.astronaut)?.mass();
    assert!((mass - MASS).abs() < 0.5, "mass {mass}");
    Ok(())
}

#[test]
fn one_second_of_push_changes_the_speed_by_force_over_mass() -> Result<(), PhysicsError> {
    let mut s = scene(true, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO)?;
    for _ in 0..60 {
        s.world
            .apply_force(s.astronaut, Vec3::new(PUSH, 0.0, 0.0))?;
        s.world.step(DT)?;
    }
    let v = s.world.body(s.astronaut)?.linear_velocity();
    assert!((v.x - PUSH / MASS).abs() < 1.0e-3, "speed {v:?}");
    assert!(v.y.abs() < 1.0e-6 && v.z.abs() < 1.0e-6, "speed {v:?}");
    Ok(())
}

#[test]
fn one_second_of_torque_changes_the_spin_by_torque_over_inertia() -> Result<(), PhysicsError> {
    let mut s = scene(true, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO)?;
    let inv = s.world.body(s.astronaut)?.inverse_inertia();
    for _ in 0..60 {
        s.world
            .apply_torque(s.astronaut, Vec3::new(TORQUE, 0.0, 0.0))?;
        s.world.step(DT)?;
    }
    let w = s.world.body(s.astronaut)?.angular_velocity();
    assert!((w.x - TORQUE * inv.x).abs() < 1.0e-3, "spin {w:?}");
    Ok(())
}

#[test]
fn attitude_hold_stops_a_tumble_of_half_a_radian_a_second_within_ten_seconds()
-> Result<(), PhysicsError> {
    let mut worst = 0.0_f32;
    for start in 0..STARTS {
        let mut rng = Pcg32::new(7, start);
        let spin = random_axis(&mut rng) * 0.5;
        let mut s = scene(true, Vec3::ZERO, Quat::IDENTITY, spin)?;
        let mut pilot = Pilot::new(None);
        let mut steps = 0_u16;
        while steps < 1200 && !spin_is_below(&s, 0.02)? {
            pilot.fly_step(&mut s)?;
            steps += 1;
        }
        let t = if steps < 1200 {
            f32::from(steps) * DT
        } else {
            f32::INFINITY
        };
        worst = worst.max(t);
        assert!(t <= 10.0, "start {start}: stopped after {t} s");
    }
    eprintln!("tumble 0.5 rad/s stopped: worst {worst:.2} s over {STARTS} starts");
    Ok(())
}

#[test]
fn attitude_hold_levels_any_orientation_and_stays_level() -> Result<(), PhysicsError> {
    let mut worst = 0.0_f32;
    for start in 0..STARTS {
        let mut rng = Pcg32::new(11, start);
        let rotation = random_rotation(&mut rng);
        let mut s = scene(true, Vec3::ZERO, rotation, Vec3::ZERO)?;
        let mut pilot = Pilot::new(None);
        for _ in 0..3600 {
            pilot.fly_step(&mut s)?;
        }
        let body = s.world.body(s.astronaut)?;
        let tilt = rotation_vector(body.rotation()).length();
        let spin = body.angular_velocity().length();
        worst = worst.max(tilt);
        assert!(
            tilt < 0.05 && spin < 0.02,
            "start {start}: tilt {tilt}, spin {spin}"
        );
    }
    eprintln!("levelled after 60 s: worst tilt {worst:.4} rad over {STARTS} starts");
    Ok(())
}

/// How a flight ended. `gas` is the push gas used until the astronaut first sat within 0.1 m of
/// the goal at under 0.02 m/s; `hold_gas` and `turn_gas` are the push gas and turn gas of the whole
/// three minutes, most of it spent holding position and attitude after arriving.
struct Landing {
    miss: f32,
    speed: f32,
    gas: f32,
    settled_at: f32,
    minimum: f32,
    hold_gas: f32,
    turn_gas: f32,
}

/// Four parcel crates that fly into each other beside the flight path, so that the solver has
/// pairs and contacts to hand to the scheduler (the astronaut alone never touches anything).
fn add_crates(world: &mut World) -> Result<(), PhysicsError> {
    for (x, speed) in [(8.0, 0.4), (9.0, -0.4), (8.0, -0.3), (9.0, 0.3)] {
        let mut desc = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(x, 6.0, f32::from(x > 8.5) * 0.2),
            Shape3::Box {
                half_extents: Vec3::new(0.3, 0.3, 0.3),
            },
        );
        desc.linear_velocity = Vec3::new(speed, 0.0, 0.0);
        world.create_body(&desc)?;
    }
    Ok(())
}

fn fly_to_the_dock(
    start: u64,
    execution: Option<SolverExecution>,
    crates: bool,
) -> Result<(Landing, Vec<u64>), PhysicsError> {
    let mut rng = Pcg32::new(13, start);
    let position = Vec3::new(0.0, rng.next_f32() * 2.0 - 1.0, rng.next_f32() * 2.0 - 1.0);
    let rotation = random_rotation(&mut rng);
    let goal = Vec3::new(GOAL_X, 0.0, 0.0);
    let mut s = scene(true, position, rotation, Vec3::ZERO)?;
    if crates {
        add_crates(&mut s.world)?;
    }
    if let Some(execution) = execution {
        s.world.set_execution(execution);
    }
    let mut pilot = Pilot::new(Some(goal));
    let mut hashes = Vec::new();
    let mut settled = None;
    for step in 0..(180 * 60_u16) {
        pilot.fly_step(&mut s)?;
        hashes.push(s.world.state_hash());
        let body = s.world.body(s.astronaut)?;
        let near = (goal - body.position()).length() <= 0.1;
        if settled.is_none() && near && body.linear_velocity().length() <= 0.02 {
            settled = Some((f32::from(step) * DT, pilot.push_gas));
        }
    }
    let (settled_at, gas) = settled.unwrap_or((f32::INFINITY, pilot.push_gas));
    let body = s.world.body(s.astronaut)?;
    let a = PUSH / MASS;
    let d = goal - position;
    // Push to the half way and the same push the other way, on each axis, with no turning.
    let minimum = [d.x, d.y, d.z]
        .iter()
        .map(|e| PUSH * 2.0 * (e.abs() / a).sqrt() / EXHAUST_SPEED)
        .sum::<f32>();
    Ok((
        Landing {
            miss: (goal - body.position()).length(),
            speed: body.linear_velocity().length(),
            gas,
            settled_at,
            minimum,
            hold_gas: pilot.push_gas,
            turn_gas: pilot.turn_gas,
        },
        hashes,
    ))
}

#[test]
fn a_flight_to_the_dock_stops_close_and_slow_with_gas_near_the_minimum() -> Result<(), PhysicsError>
{
    let (mut worst_miss, mut worst_speed, mut worst_ratio) = (0.0_f32, 0.0_f32, 0.0_f32);
    for start in 0..STARTS {
        let (l, _) = fly_to_the_dock(start, None, false)?;
        worst_miss = worst_miss.max(l.miss);
        worst_speed = worst_speed.max(l.speed);
        worst_ratio = worst_ratio.max(l.gas / l.minimum);
        eprintln!(
            "start {start}: settled at {:.1} s, final miss {:.3} m, speed {:.4} m/s, push gas {:.4} kg ({:.3} of the minimum), 3 min: push {:.4} kg, turn {:.4} kg",
            l.settled_at,
            l.miss,
            l.speed,
            l.gas,
            l.gas / l.minimum,
            l.hold_gas,
            l.turn_gas
        );
        assert!(
            l.miss <= 0.5 && l.speed <= 0.1,
            "start {start}: miss {} speed {}",
            l.miss,
            l.speed
        );
        assert!(
            l.gas <= l.minimum * 1.05,
            "start {start}: gas {} minimum {}",
            l.gas,
            l.minimum
        );
        assert!(
            l.settled_at <= 60.0,
            "start {start}: settled after {} s",
            l.settled_at
        );
    }
    eprintln!(
        "worst miss {worst_miss:.3} m, speed {worst_speed:.4} m/s, gas {worst_ratio:.3} x minimum"
    );
    Ok(())
}

/// The note proposes at most 1e-3 relative over 60 s. Measured on this engine: 3.2e-3 at 60 Hz
/// (1.8e-3 at 120 Hz, 1.9e-3 at 240 Hz, 3.2e-3 at 480 Hz: a finer step does not bring it under
/// 1e-3 in `f32`). So the proposed value is NOT met; this test pins the measured behaviour (0.4 %) so that a regression shows, and the owner decides about the pass value (choice C5).
/// With the attitude hold on, the drift does not matter: the hold takes the spin to zero.
#[test]
fn a_tumble_with_no_hold_keeps_its_angular_momentum_within_four_thousandths_for_a_minute()
-> Result<(), PhysicsError> {
    let mut worst = 0.0_f32;
    for start in 0..STARTS {
        let mut rng = Pcg32::new(17, start);
        let spin = random_axis(&mut rng) * 0.5;
        let mut s = scene(true, Vec3::ZERO, Quat::IDENTITY, spin)?;
        let before = angular_momentum(&s)?;
        for _ in 0..3600 {
            s.world.step(DT)?;
        }
        let drift = (angular_momentum(&s)? - before).length() / before.length();
        worst = worst.max(drift);
    }
    eprintln!("angular momentum drift over 60 s: worst {worst:.2e} over {STARTS} starts");
    assert!(worst <= 4.0e-3, "angular momentum drifted by {worst}");
    Ok(())
}

fn scheduled(workers: u32) -> Result<SolverExecution, PhysicsError> {
    let pool = WorkStealingPool::new(workers, &StdThreads::new())
        .map(|pool| Arc::new(pool) as Arc<dyn IScheduler>)
        .map_err(|_| PhysicsError::NotFinite)?;
    Ok(SolverExecution {
        scheduler: Some(pool),
        simd: false,
        chunk: 1,
    })
}

#[test]
fn the_flight_has_the_same_hash_twice_and_at_one_and_four_workers() -> Result<(), PhysicsError> {
    let (_, first) = fly_to_the_dock(3, None, true)?;
    let (_, second) = fly_to_the_dock(3, None, true)?;
    assert_eq!(first, second, "two runs differ");
    for workers in [1, 4] {
        let (_, parallel) = fly_to_the_dock(3, Some(scheduled(workers)?), true)?;
        assert_eq!(first, parallel, "{workers} workers differ");
    }
    Ok(())
}

#[test]
fn the_parcel_crates_of_the_hash_test_really_touch_each_other() -> Result<(), PhysicsError> {
    let mut s = scene(true, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO)?;
    add_crates(&mut s.world)?;
    let mut most = 0;
    for _ in 0..600 {
        s.world.step(DT)?;
        most = most.max(s.world.manifolds().len());
    }
    assert!(
        most >= 2,
        "only {most} manifolds: the scheduler has nothing to share"
    );
    Ok(())
}
