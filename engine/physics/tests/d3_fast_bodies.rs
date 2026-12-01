//! A body that moves faster than the margin per step still meets the other one (card 9-52): the
//! distance within which two shapes get a speculative contact grows with the distance they close
//! in one step, and a thin plate that lands fast stops on a thick floor instead of passing it.

use base::math::{Quat, Vec3};
use physics::core::PhysicsError;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, Hull,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;

fn world(gravity: Vec3) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 8,
        gravity,
        max_pairs: 256,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 256,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DEFAULT,
    })
}

fn cube(half: f32) -> Shape3 {
    Shape3::Box {
        half_extents: Vec3::new(half, half, half),
    }
}

/// How many manifolds the world holds after one step of a unit cube that moves along y at `speed`
/// towards a floor, `gap` metres above it once the step is done.
fn manifolds_after_one_step(speed: f32, gap: f32) -> Result<usize, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    ))?;
    let start = 0.5 + gap + speed * DT;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, start, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    world.create_body(&falling)?;
    world.step(DT)?;
    Ok(world.manifolds().as_slice().len())
}

#[test]
fn a_fast_cube_has_a_contact_before_it_touches() -> Result<(), PhysicsError> {
    // 20 m/s is 0.33 m per step; the cube ends the step 0.05 m above the floor, outside the fixed
    // margin of 0.02 m and inside the distance it will close in the next step.
    assert_eq!(manifolds_after_one_step(20.0, 0.05)?, 1);
    Ok(())
}

#[test]
fn a_slow_cube_keeps_the_fixed_margin() -> Result<(), PhysicsError> {
    // 1 m/s is 0.017 m per step: the same gap of 0.05 m is out of reach, as before the card.
    assert_eq!(manifolds_after_one_step(1.0, 0.05)?, 0);
    // And inside the fixed margin there is a contact.
    assert_eq!(manifolds_after_one_step(1.0, 0.01)?, 1);
    Ok(())
}

#[test]
fn the_reach_follows_the_speed_two_bodies_close_at_and_not_the_faster_of_them()
-> Result<(), PhysicsError> {
    let apart = |left: f32, right: f32| -> Result<usize, PhysicsError> {
        let mut world = world(Vec3::ZERO)?;
        // Two cubes along x, `0.05` m apart after the step, each moving at its own speed.
        let gap_after = 0.05;
        let travelled = (left - right) * DT;
        let mut a = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(-0.5 - travelled / 2.0, 0.0, 0.0),
            cube(0.5),
        );
        a.linear_velocity = Vec3::new(left, 0.0, 0.0);
        let mut b = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(0.5 + gap_after + travelled / 2.0, 0.0, 0.0),
            cube(0.5),
        );
        b.linear_velocity = Vec3::new(right, 0.0, 0.0);
        world.create_body(&a)?;
        world.create_body(&b)?;
        world.step(DT)?;
        Ok(world.manifolds().as_slice().len())
    };
    // Closing at 20 m/s: a contact. Both moving at 20 m/s the same way: they never close, none.
    assert_eq!(apart(10.0, -10.0)?, 1);
    assert_eq!(apart(20.0, 20.0)?, 0);
    Ok(())
}

fn plate() -> Vec<Vec3> {
    let half = Vec3::new(0.5, 0.05, 0.5);
    (0..8)
        .map(|k| {
            let sign = |bit: u32| if (k >> bit) & 1 == 1 { 1.0 } else { -1.0 };
            Vec3::new(half.x * sign(0), half.y * sign(1), half.z * sign(2))
        })
        .collect()
}

/// The lowest corner of a plate dropped from `height` and left for `steps` steps.
fn lowest_after(height: f32, axis: Vec3, angle: f32, steps: u32) -> Result<f32, PhysicsError> {
    let hull = Hull::new(&plate())?;
    let mut world = world(STANDARD_GRAVITY)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    ))?;
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, height, 0.0),
        Shape3::Hull(hull),
    );
    desc.rotation = Quat::from_axis_angle(axis.normalized().unwrap_or(Vec3::Y), angle)
        .unwrap_or(Quat::IDENTITY);
    let handle = world.create_body(&desc)?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    let body = world.body(handle)?;
    let (at, turn) = (body.position(), body.rotation());
    Ok(hull
        .vertices()
        .iter()
        .map(|v| (at + turn.rotate(*v)).y)
        .fold(f32::INFINITY, f32::min))
}

/// How many of 120 orientations of the plate end below the floor top by more than `limit`.
fn plates_below(height: f32, limit: f32) -> Result<usize, PhysicsError> {
    let axes = [
        Vec3::X,
        Vec3::new(0.2, 1.0, 0.7),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::Z,
    ];
    let mut below = 0;
    for k in 0..30 {
        for axis in axes {
            let angle = 0.1 + 0.2 * k as f32;
            if lowest_after(height, axis, angle, 300)? < -limit {
                below += 1;
            }
        }
    }
    Ok(below)
}

#[test]
fn a_plate_that_lands_at_12_metres_a_second_stays_on_the_floor() -> Result<(), PhysicsError> {
    assert_eq!(plates_below(8.0, 1.0)?, 0, "fell through");
    Ok(())
}

#[test]
fn a_plate_that_lands_at_20_metres_a_second_stays_on_the_floor() -> Result<(), PhysicsError> {
    assert_eq!(plates_below(20.0, 1.0)?, 0, "fell through");
    Ok(())
}
