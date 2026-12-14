//! Card 9-164 (S1 of the space courier note, section 4): the cost of one physics step with the
//! astronaut (a capsule of 150 kg in zero gravity, thrusters on) and the dock (a static box). Report
//! only: it gates nothing. Run: `cargo run --release -p tools_physics_bench --example eva_flight_step`.

use base::math::Vec3;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};
use std::time::Instant;

const DT: f32 = 1.0 / 60.0;
const STEPS: usize = 3600;

fn build() -> Result<(World, physics::d3::BodyHandle), PhysicsError> {
    let mut world = World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::ZERO,
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig {
            gyroscopic: true,
            ..SolverConfig::DEFAULT
        },
        sleep: SleepConfig::DISABLED,
    })?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(21.0, 0.0, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1.0, 1.0, 1.0),
        },
    ))?;
    let mut astronaut = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Capsule {
            half_height: 0.25,
            radius: 0.25,
        },
    );
    // 150 kg, as in the flight test (the capsule is 0.1636 cubic metres).
    astronaut.density = 150.0 / 0.163_62;
    astronaut.angular_velocity = Vec3::new(0.5, 0.2, 0.1);
    let handle = world.create_body(&astronaut)?;
    Ok((world, handle))
}

fn main() -> Result<(), PhysicsError> {
    let (mut world, astronaut) = build()?;
    let mut micros = Vec::with_capacity(STEPS);
    for _ in 0..STEPS {
        // A push and a torque on every step, as a pilot holding the thrusters would.
        world.apply_force(astronaut, Vec3::new(0.0, 0.0, 10.0))?;
        world.apply_torque(astronaut, Vec3::new(8.0, 0.0, 0.0))?;
        let started = Instant::now();
        world.step(DT)?;
        micros.push(started.elapsed().as_secs_f64() * 1.0e6);
    }
    micros.sort_by(f64::total_cmp);
    println!(
        "eva_flight_step: {STEPS} steps, median {:.2} us, p99 {:.2} us, max {:.2} us (report only)",
        micros[STEPS / 2],
        micros[STEPS * 99 / 100],
        micros[STEPS - 1]
    );
    Ok(())
}
