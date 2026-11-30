//! Card 8-56: a contact whose stiffness grows with the load it carried in the last step
//! (`SolverConfig::load_scaled_contacts`, 3D only, off by default).
//!
//! The scene is the one of card 8-39 (`stack_mass_ratio.rs`): a column of `boxes` unit boxes on a
//! floor, the top one `ratio` times as dense as the others, shifted sideways by one of five small
//! offsets; after 600 steps a column is *settled* when no body is more than a metre from its axis.
//! Measured on 2026-11-30, Windows x86-64, sleeping off. These are observations of the solver as it
//! is, not a promise: a pin that moves is a finding to report, not a bound to loosen.
//!
//! What it shows: the stiffness that decides how far a contact gives way is the one of the contacts
//! that carry the weight, which in a column are the lower ones, with a mass ratio of one between the
//! two bodies of each; scaling a contact by the mass ratio of its two bodies changes nothing there
//! (measured with a throwaway patch, card 8-56), scaling it by the load it carried does.

use base::math::Vec3;
use jobs::inline::InlineScheduler;
use jobs::pool::WorkStealingPool;
use jobs::reversed::ReversedScheduler;
use jobs::scheduler::IScheduler;
use physics::d2;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, PhysicsError,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, SolverExecution, World, WorldConfig,
};
use platform::threads::StdThreads;
use std::sync::Arc;

const DT: f32 = 1.0 / 60.0;
const STEPS: u32 = 600;
const OFFSETS: [f32; 5] = [0.0, 0.001, 0.01, 0.05, 0.2];
/// A column is settled when no body is farther than this from its axis, metres.
const SETTLED_BELOW: f32 = 1.0;

/// The cases of the scan of card 8-39 that the stiff preset settles: (boxes, ratio).
const CASES: [(u8, f32); 6] = [
    (8, 30.0),
    (5, 70.0),
    (8, 50.0),
    (5, 100.0),
    (3, 100.0),
    (8, 20.0),
];

fn solver(sub_steps: u32, load_scaled: bool) -> SolverConfig {
    SolverConfig {
        sub_steps,
        load_scaled_contacts: load_scaled,
        ..SolverConfig::DEFAULT
    }
}

fn column(boxes: u8, ratio: f32, offset: f32, solver: SolverConfig) -> Result<World, PhysicsError> {
    let mut world = World::new(WorldConfig {
        max_bodies: 512,
        gravity: STANDARD_GRAVITY,
        max_pairs: 4096,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 4096,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver,
        sleep: SleepConfig::DISABLED,
    })?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(200.0, 0.5, 200.0),
        },
    ))?;
    for level in 0..boxes {
        let top = level + 1 == boxes;
        world.create_body(&BodyDesc {
            density: if top { ratio } else { 1.0 },
            ..BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::new(if top { offset } else { 0.0 }, 0.5 + f32::from(level), 0.0),
                Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            )
        })?;
    }
    Ok(world)
}

/// The farthest any body gets from the axis of the column over `STEPS` steps.
fn drift(world: &mut World) -> Result<f32, PhysicsError> {
    let mut farthest = 0.0_f32;
    for _ in 0..STEPS {
        world.step(DT)?;
        for (_, body) in world.iter().filter(|(_, b)| b.kind() == BodyKind::Dynamic) {
            let at = body.position();
            farthest = farthest.max((at.x * at.x + at.z * at.z).sqrt());
        }
    }
    Ok(farthest)
}

/// How many of the five offsets of one case settle.
fn settled(boxes: u8, ratio: f32, solver: SolverConfig) -> Result<usize, PhysicsError> {
    let mut count = 0;
    for offset in OFFSETS {
        let mut world = column(boxes, ratio, offset, solver)?;
        count += usize::from(drift(&mut world)? < SETTLED_BELOW);
    }
    Ok(count)
}

#[test]
fn with_four_sub_steps_the_load_scaled_contacts_settle_the_columns_the_default_does_not()
-> Result<(), PhysicsError> {
    // Measured: default 0 and 1 of 5, load scaled 4 and 4; (8, 20): 3 and 5.
    for (boxes, ratio, at_least) in [(8, 30.0, 4), (5, 70.0, 4), (8, 20.0, 5)] {
        let default = settled(boxes, ratio, solver(4, false))?;
        let scaled = settled(boxes, ratio, solver(4, true))?;
        assert!(scaled >= at_least, "{boxes} boxes, ratio {ratio}: {scaled}");
        assert!(
            scaled > default,
            "{boxes} boxes, ratio {ratio}: {default} {scaled}"
        );
    }
    Ok(())
}

#[test]
fn with_eight_sub_steps_and_one_relax_pass_the_load_scaled_contacts_settle_every_case()
-> Result<(), PhysicsError> {
    // The stiff preset needs two relax passes, 120 Hz for every contact and a damping ratio of 5 for
    // the same result; here the stiffness is the default 30 Hz and the damping ratio the default 10.
    for (boxes, ratio) in CASES {
        assert_eq!(
            settled(boxes, ratio, solver(8, true))?,
            5,
            "{boxes} boxes, ratio {ratio}"
        );
    }
    Ok(())
}

#[test]
fn the_same_eight_sub_steps_without_the_option_settle_only_the_light_cases()
-> Result<(), PhysicsError> {
    // The option is what changes it: measured 0 of 5 for (8, 30) and 1 for (5, 70).
    assert_eq!(settled(8, 30.0, solver(8, false))?, 0);
    assert!(settled(5, 70.0, solver(8, false))? <= 1);
    Ok(())
}

/// The state hash after every step of a column with the option on.
fn hashes(execution: SolverExecution) -> Result<Vec<u64>, PhysicsError> {
    let mut world = column(5, 70.0, 0.01, solver(4, true))?;
    world.set_execution(execution);
    let mut seen = Vec::new();
    for _ in 0..120 {
        world.step(DT)?;
        seen.push(world.state_hash());
    }
    Ok(seen)
}

fn scheduled(scheduler: Arc<dyn IScheduler>) -> SolverExecution {
    SolverExecution {
        scheduler: Some(scheduler),
        simd: false,
        chunk: 4,
    }
}

#[test]
fn the_load_scaled_step_is_the_same_serially_and_through_any_scheduler() -> Result<(), PhysicsError>
{
    let reference = hashes(SolverExecution::SERIAL)?;
    let pool = WorkStealingPool::new(4, &StdThreads::new())
        .map(|pool| Arc::new(pool) as Arc<dyn IScheduler>)
        .map_err(|_| PhysicsError::NotFinite)?;
    for scheduler in [
        Arc::new(InlineScheduler) as Arc<dyn IScheduler>,
        Arc::new(ReversedScheduler),
        pool,
    ] {
        assert_eq!(hashes(scheduled(scheduler))?, reference);
    }
    let again = hashes(SolverExecution::SERIAL)?;
    assert_eq!(again, reference);
    Ok(())
}

#[test]
fn the_option_changes_the_state_only_when_it_is_on() -> Result<(), PhysicsError> {
    let hash_of = |load_scaled| -> Result<u64, PhysicsError> {
        let mut world = column(5, 70.0, 0.01, solver(4, load_scaled))?;
        for _ in 0..60 {
            world.step(DT)?;
        }
        Ok(world.state_hash())
    };
    let default = {
        let mut world = column(5, 70.0, 0.01, SolverConfig::DEFAULT)?;
        for _ in 0..60 {
            world.step(DT)?;
        }
        world.state_hash()
    };
    assert_eq!(hash_of(false)?, default);
    assert_ne!(hash_of(true)?, default);
    Ok(())
}

/// A pyramid of `rows` rows of unit boxes that touch their neighbours, on a floor.
fn pyramid(rows: u32, solver: SolverConfig) -> Result<World, PhysicsError> {
    let mut world = column(0, 1.0, 0.0, solver)?;
    for row in 0..rows {
        for index in 0..rows - row {
            let x = f32::from(u8::try_from(index).unwrap_or(u8::MAX))
                - 0.5 * f32::from(u8::try_from(rows - row - 1).unwrap_or(u8::MAX));
            world.create_body(&BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::new(
                    x,
                    0.5 + f32::from(u8::try_from(row).unwrap_or(u8::MAX)),
                    0.0,
                ),
                Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            ))?;
        }
    }
    Ok(world)
}

/// How far the top of the pyramid sank and how fast the fastest body moves after 300 steps.
fn sink_and_speed(rows: u32, solver: SolverConfig) -> Result<(f32, f32), PhysicsError> {
    let mut world = pyramid(rows, solver)?;
    for _ in 0..300 {
        world.step(DT)?;
    }
    let (mut top, mut speed) = (0.0_f32, 0.0_f32);
    for (_, body) in world.iter().filter(|(_, b)| b.kind() == BodyKind::Dynamic) {
        top = top.max(body.position().y);
        speed = speed.max(body.linear_velocity().length());
    }
    let start = 0.5 + f32::from(u8::try_from(rows - 1).unwrap_or(u8::MAX));
    Ok((start - top, speed))
}

#[test]
fn a_tall_pyramid_sinks_less_with_the_option_but_has_not_come_to_rest_after_five_seconds()
-> Result<(), PhysicsError> {
    // Measured, 24 rows: the default sank 0.063 m and moved at 0.002 m/s, the option 0.019 m and
    // 0.24 m/s (the stiff preset 0.027 m and 0.026 m/s). The option at four sub-steps keeps the top
    // up and keeps the pile moving: it is for a column under a heavy top, not for a big pile (card
    // 8-56, the cause of the motion is not found).
    let (default_sink, default_speed) = sink_and_speed(24, solver(4, false))?;
    let (scaled_sink, scaled_speed) = sink_and_speed(24, solver(4, true))?;
    assert!(
        default_sink > 0.05 && default_speed < 0.01,
        "{default_sink} {default_speed}"
    );
    assert!(
        scaled_sink < 0.03 && scaled_speed > 0.1,
        "{scaled_sink} {scaled_speed}"
    );
    Ok(())
}

/// The state hash after 120 steps of a 2D column with a heavy top.
fn hash_2d(load_scaled: bool) -> Result<u64, PhysicsError> {
    let mut world = d2::World::new(d2::WorldConfig {
        max_bodies: 16,
        gravity: d2::STANDARD_GRAVITY,
        max_pairs: 64,
        broadphase_margin: d2::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 0,
        speculative_margin: d2::DEFAULT_SPECULATIVE_MARGIN,
        solver: d2::SolverConfig {
            load_scaled_contacts: load_scaled,
            ..d2::SolverConfig::DEFAULT
        },
        sleep: d2::SleepConfig::DISABLED,
    })?;
    let unit = base::math::Vec2::new(0.5, 0.5);
    world.create_body(&d2::BodyDesc::new(
        d2::BodyKind::Static,
        base::math::Vec2::new(0.0, -0.5),
        d2::Shape2::Box {
            half_extents: base::math::Vec2::new(50.0, 0.5),
        },
    ))?;
    for level in 0_u8..4 {
        let density = if level == 3 { 40.0 } else { 1.0 };
        let at = base::math::Vec2::new(0.01 * f32::from(level), 0.5 + f32::from(level));
        world.create_body(&d2::BodyDesc {
            density,
            ..d2::BodyDesc::new(
                d2::BodyKind::Dynamic,
                at,
                d2::Shape2::Box { half_extents: unit },
            )
        })?;
    }
    for _ in 0..120 {
        world.step(DT)?;
    }
    Ok(world.state_hash())
}

#[test]
fn the_option_is_ignored_in_2d() -> Result<(), PhysicsError> {
    assert_eq!(hash_2d(false)?, hash_2d(true)?);
    Ok(())
}
