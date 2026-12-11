//! Card 9-77: the option that solves the normal impulses of all the points of a 3D contact
//! together (`SolverConfig::block_contacts`, off by default).
//!
//! By default the points of a contact are solved one after another, so a hit that is the same at
//! every point of a face pushes more at the points solved first: three equal boxes in a row hit
//! head-on turn and drift sideways, below the speeds the time of impact follows and with no
//! friction or bounce at all. With the option the impulses come from the matrix that couples the
//! points, and such a hit turns nothing. Measured on 2026-12-03 and pinned here.

use base::math::{Quat, Vec3};
use jobs::pool::WorkStealingPool;
use jobs::scheduler::IScheduler;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, SolverExecution, World, WorldConfig,
};
use platform::threads::StdThreads;
use std::sync::Arc;

const DT: f32 = 1.0 / 60.0;

/// The default solver with the option on.
const BLOCK: SolverConfig = SolverConfig {
    block_contacts: true,
    ..SolverConfig::DEFAULT
};

/// Speeds of the rows: the last is one the time of impact follows since card 9-128 (30 m/s at 60 Hz).
const SPEEDS: [f32; 3] = [5.0, 20.0, 59.0];

/// Centres 1.05 apart start with a gap; 0.9 apart, the boxes overlap at the first step.
const GAPS: [f32; 2] = [1.05, 0.9];

fn world(solver: SolverConfig, gravity: Vec3) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 64,
        gravity,
        max_pairs: 512,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 512,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver,
        sleep: SleepConfig::DISABLED,
    })
}

fn unit_box(at: Vec3) -> BodyDesc {
    BodyDesc::new(
        BodyKind::Dynamic,
        at,
        Shape3::Box {
            half_extents: Vec3::splat(0.5),
        },
    )
}

/// What three equal boxes in a row along x do in three steps when the first is sent at `speed`:
/// the largest sideways speed and spin any of them had, and their speeds along x at the end.
struct Row {
    sideways: f32,
    spin: f32,
    along: Vec<f32>,
}

fn row(solver: SolverConfig, gap: f32, speed: f32, restitution: f32) -> Result<Row, PhysicsError> {
    let mut world = world(solver, Vec3::ZERO)?;
    for (index, x) in [0.0, gap, 2.0 * gap].into_iter().enumerate() {
        let moving = if index == 0 { speed } else { 0.0 };
        world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(moving, 0.0, 0.0),
            restitution,
            ..unit_box(Vec3::new(x, 0.0, 0.0))
        })?;
    }
    let (mut sideways, mut spin) = (0.0_f32, 0.0_f32);
    for _ in 0..3 {
        world.step(DT)?;
        for (_, body) in world.iter() {
            let velocity = body.linear_velocity();
            sideways = sideways.max(velocity.y.abs()).max(velocity.z.abs());
            spin = spin.max(body.angular_velocity().length());
        }
    }
    let along = world.iter().map(|(_, b)| b.linear_velocity().x).collect();
    Ok(Row {
        sideways,
        spin,
        along,
    })
}

#[test]
fn the_option_is_off_by_default_and_in_the_stiff_preset() {
    let presets = [SolverConfig::DEFAULT, SolverConfig::STIFF_CONTACTS];
    assert_eq!(presets.map(|preset| preset.block_contacts), [false, false]);
}

#[test]
fn by_default_three_boxes_hit_head_on_in_a_row_turn() -> Result<(), PhysicsError> {
    // Measured: 0.37 rad/s at 5 m/s and 2.5 at 59 m/s when the boxes start in touch, with no
    // bounce; 0.07 and 2.3 when they start 5 cm apart.
    let slow = row(SolverConfig::DEFAULT, 0.9, 5.0, 0.0)?;
    let fast = row(SolverConfig::DEFAULT, 0.9, 59.0, 0.0)?;
    assert!(
        slow.spin > 0.2 && fast.spin > 2.0,
        "{} {}",
        slow.spin,
        fast.spin
    );
    assert!(fast.sideways > 0.1, "{}", fast.sideways);
    Ok(())
}

#[test]
fn with_the_option_three_boxes_hit_head_on_in_a_row_turn_nothing_and_move_only_along_the_row()
-> Result<(), PhysicsError> {
    let cases = [0.0, 1.0]
        .into_iter()
        .flat_map(|restitution| GAPS.map(|gap| (restitution, gap)))
        .flat_map(|(restitution, gap)| SPEEDS.map(|speed| (restitution, gap, speed)));
    for (restitution, gap, speed) in cases {
        let seen = row(BLOCK, gap, speed, restitution)?;
        let case = format!("restitution {restitution}, gap {gap}, {speed} m/s");
        assert!(seen.spin < 1e-4, "{case}: spin {}", seen.spin);
        assert!(seen.sideways < 1e-4, "{case}: sideways {}", seen.sideways);
    }
    Ok(())
}

#[test]
fn with_the_option_an_elastic_row_that_starts_apart_hands_the_whole_speed_to_the_last_box()
-> Result<(), PhysicsError> {
    for speed in SPEEDS {
        let seen = row(BLOCK, 1.05, speed, 1.0)?;
        let expected = [0.0, 0.0, speed];
        for (got, want) in seen.along.iter().zip(expected) {
            assert!(
                (got - want).abs() < 0.01 * speed,
                "{speed}: {:?}",
                seen.along
            );
        }
    }
    Ok(())
}

/// A box dropped from `height` (its centre) onto a static floor whose top is at zero, turned by
/// `tilt` radians about z, after `steps` steps: where it is, how fast it moves and spins.
fn dropped(solver: SolverConfig, tilt: f32, steps: u32) -> Result<(Vec3, f32, f32), PhysicsError> {
    let mut world = world(solver, STANDARD_GRAVITY)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(5.0, 0.5, 5.0),
        },
    ))?;
    let falling = world.create_body(&BodyDesc {
        rotation: Quat::from_axis_angle(Vec3::Z, tilt).unwrap_or(Quat::IDENTITY),
        ..unit_box(Vec3::new(0.0, 1.5, 0.0))
    })?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    let body = world.body(falling)?;
    Ok((
        body.position(),
        body.linear_velocity().length(),
        body.angular_velocity().length(),
    ))
}

#[test]
fn with_the_option_a_box_dropped_flat_lands_and_rests_where_it_fell() -> Result<(), PhysicsError> {
    let (at, speed, spin) = dropped(BLOCK, 0.0, 180)?;
    assert!(speed < 1e-3 && spin < 1e-3, "{speed} {spin}");
    assert!(at.x.abs() < 1e-5 && at.z.abs() < 1e-5, "{at:?}");
    assert!((at.y - 0.5).abs() < 0.01, "{at:?}");
    Ok(())
}

#[test]
fn with_the_option_a_box_dropped_on_an_edge_tips_over_and_comes_to_rest_flat()
-> Result<(), PhysicsError> {
    // Turned by 0.3 rad the box lands on one edge: some points push and some do not, which is the
    // search for the set of points that push.
    let (at, speed, spin) = dropped(BLOCK, 0.3, 300)?;
    assert!(speed < 1e-3 && spin < 1e-3, "{speed} {spin}");
    assert!((at.y - 0.5).abs() < 0.01, "{at:?}");
    Ok(())
}

/// A column of `count` unit boxes on a static floor, 300 steps on: the fastest speed and how far
/// the top sank.
fn column(solver: SolverConfig, count: u8) -> Result<(f32, f32), PhysicsError> {
    let mut world = world(solver, STANDARD_GRAVITY)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(5.0, 0.5, 5.0),
        },
    ))?;
    for level in 0..count {
        world.create_body(&unit_box(Vec3::new(0.0, 0.5 + f32::from(level), 0.0)))?;
    }
    for _ in 0..300 {
        world.step(DT)?;
    }
    let (mut speed, mut top) = (0.0_f32, 0.0_f32);
    for (_, body) in world.iter().filter(|(_, b)| b.kind() == BodyKind::Dynamic) {
        speed = speed.max(body.linear_velocity().length());
        top = top.max(body.position().y);
    }
    Ok((speed, f32::from(count) - 0.5 - top))
}

#[test]
fn with_the_option_a_column_of_eight_boxes_stands_still() -> Result<(), PhysicsError> {
    let (speed, sank) = column(BLOCK, 8)?;
    assert!(speed < 0.01, "{speed}");
    assert!((0.0..0.05).contains(&sank), "{sank}");
    Ok(())
}

/// A pyramid of `rows` rows of unit boxes on a static floor.
fn pyramid(solver: SolverConfig, rows: u8) -> Result<World, PhysicsError> {
    let mut world = world(solver, STANDARD_GRAVITY)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(20.0, 0.5, 20.0),
        },
    ))?;
    for row in 0..rows {
        for column in 0..(rows - row) {
            let x = f32::from(column) * 1.05 + f32::from(row) * 0.525;
            world.create_body(&unit_box(Vec3::new(x, 0.5 + f32::from(row), 0.0)))?;
        }
    }
    Ok(world)
}

fn hashes(mut world: World, execution: SolverExecution) -> Result<Vec<u64>, PhysicsError> {
    world.set_execution(execution);
    let mut seen = Vec::new();
    for _ in 0..60 {
        world.step(DT)?;
        seen.push(world.state_hash());
    }
    Ok(seen)
}

#[test]
fn with_the_option_a_pyramid_steps_to_the_same_bits_twice_and_with_a_pool_of_four_workers()
-> Result<(), PhysicsError> {
    // The option solves on the calling thread whatever the execution, so a scheduler changes no
    // bit (D0 and D1 of the determinism rules).
    let serial = hashes(pyramid(BLOCK, 6)?, SolverExecution::SERIAL)?;
    assert_eq!(hashes(pyramid(BLOCK, 6)?, SolverExecution::SERIAL)?, serial);
    let scheduler = WorkStealingPool::new(4, &StdThreads::new())
        .map(|pool| Arc::new(pool) as Arc<dyn IScheduler>)
        .map_err(|_| PhysicsError::NotFinite)?;
    let pooled = SolverExecution {
        scheduler: Some(scheduler),
        simd: false,
        chunk: 4,
    };
    assert_eq!(hashes(pyramid(BLOCK, 6)?, pooled)?, serial);
    // And the option does change the bits: the default steps the same pyramid otherwise.
    assert_ne!(
        hashes(pyramid(SolverConfig::DEFAULT, 6)?, SolverExecution::SERIAL)?,
        serial
    );
    Ok(())
}
