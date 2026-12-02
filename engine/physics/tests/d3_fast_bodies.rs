//! A body that moves farther in one step than the thinnest size of either shape can pass it, and so
//! it still meets the other one (cards 9-52 and 9-54): the distance within which two shapes get a
//! speculative contact grows with the distance they close in one step, but only for such a pair and
//! only up to a bound, and a thin plate that lands fast stops on a thick floor instead of passing it.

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

/// A cube of the given half side: 0.5 is a metre, which no body of these tests can skip in a step.
fn cube(half: f32) -> Shape3 {
    Shape3::Box {
        half_extents: Vec3::new(half, half, half),
    }
}

/// How many manifolds the world holds after one step of a unit cube that moves along y at `speed`
/// towards a floor, `gap` metres above it once the step is done.
fn manifolds_after_one_step(half: f32, speed: f32, gap: f32) -> Result<usize, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    ))?;
    let start = half + gap + speed * DT;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, start, 0.0), cube(half));
    falling.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    world.create_body(&falling)?;
    world.step(DT)?;
    Ok(world.manifolds().as_slice().len())
}

#[test]
fn a_small_cube_that_moves_more_than_its_size_has_a_contact_before_it_touches()
-> Result<(), PhysicsError> {
    // Half a metre of side; 40 m/s is 0.67 m per step, more than the cube is thick. It ends the
    // step 0.05 m above the floor, outside the fixed margin of 0.02 m, inside what it closes next.
    assert_eq!(manifolds_after_one_step(0.25, 40.0, 0.05)?, 1);
    Ok(())
}

#[test]
fn the_order_in_which_the_bodies_were_made_does_not_matter() -> Result<(), PhysicsError> {
    // The small fast cube first and the floor second: the thinner of the two is the first body.
    let mut world = world(Vec3::ZERO)?;
    let mut falling = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 0.25 + 0.05 + 40.0 * DT, 0.0),
        cube(0.25),
    );
    falling.linear_velocity = Vec3::new(0.0, -40.0, 0.0);
    world.create_body(&falling)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    ))?;
    world.step(DT)?;
    assert_eq!(world.manifolds().as_slice().len(), 1);
    Ok(())
}

#[test]
fn a_body_that_moves_less_than_its_size_keeps_the_fixed_margin() -> Result<(), PhysicsError> {
    // 20 m/s is 0.33 m per step, less than the 0.5 m of the cube: it cannot skip the floor, so the
    // gap of 0.05 m is out of reach, as before the cards. A unit cube at 50 m/s is the same.
    assert_eq!(manifolds_after_one_step(0.25, 20.0, 0.05)?, 0);
    assert_eq!(manifolds_after_one_step(0.5, 50.0, 0.05)?, 0);
    // And inside the fixed margin there is a contact.
    assert_eq!(manifolds_after_one_step(0.25, 1.0, 0.01)?, 1);
    Ok(())
}

#[test]
fn a_body_faster_than_the_bound_keeps_the_fixed_margin() -> Result<(), PhysicsError> {
    // 100 m/s is 1.67 m per step, past the bound of one metre: the speeds the engine refuses or
    // clamps are not followed, so what was recorded at them does not change.
    assert_eq!(manifolds_after_one_step(0.25, 100.0, 0.05)?, 0);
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
            Vec3::new(-0.25 - travelled / 2.0, 0.0, 0.0),
            cube(0.25),
        );
        a.linear_velocity = Vec3::new(left, 0.0, 0.0);
        let mut b = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(0.25 + gap_after + travelled / 2.0, 0.0, 0.0),
            cube(0.25),
        );
        b.linear_velocity = Vec3::new(right, 0.0, 0.0);
        world.create_body(&a)?;
        world.create_body(&b)?;
        world.step(DT)?;
        Ok(world.manifolds().as_slice().len())
    };
    // Closing at 40 m/s: a contact. Both moving at 40 m/s the same way: they never close, none.
    assert_eq!(apart(20.0, -20.0)?, 1);
    assert_eq!(apart(40.0, 40.0)?, 0);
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
    for k in 0..30_u8 {
        let angle = 0.1 + 0.2 * f32::from(k);
        for axis in axes {
            below += usize::from(lowest_after(height, axis, angle, 300)? < -limit);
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

#[test]
fn a_plate_that_lands_at_28_metres_a_second_stays_on_the_floor() -> Result<(), PhysicsError> {
    assert_eq!(plates_below(40.0, 1.0)?, 0, "fell through");
    Ok(())
}

#[test]
fn the_thinnest_size_of_each_shape() -> Result<(), PhysicsError> {
    use physics::core::Dim;
    use physics::d3::D3;
    let near = |a: f32, b: f32| (a - b).abs() < 1.0e-4;
    assert!(near(D3::thickness(&Shape3::Sphere { radius: 0.3 }), 0.6));
    assert!(near(
        D3::thickness(&Shape3::Capsule {
            half_height: 2.0,
            radius: 0.25
        }),
        0.5
    ));
    assert!(near(
        D3::thickness(&Shape3::Box {
            half_extents: Vec3::new(2.0, 0.1, 1.0)
        }),
        0.2
    ));
    // The plate of the tests below: 1 m by 0.1 m by 1 m, in whatever frame its hull is stored.
    assert!(near(
        D3::thickness(&Shape3::Hull(Hull::new(&plate())?)),
        0.1
    ));
    Ok(())
}

#[test]
fn the_thinnest_size_of_a_sheared_slab_is_the_distance_between_its_big_faces()
-> Result<(), PhysicsError> {
    use physics::core::Dim;
    use physics::d3::D3;
    // A square of a metre at height 0 and the same square moved half a metre along x at height
    // 0.1: the inertia axes of this slab are tilted, and no axis extent is as small as 0.1.
    let corner = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let mut points = Vec::new();
    for (shift, height) in [(0.0, 0.0), (0.5, 0.1)] {
        for (x, z) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            points.push(corner(x + shift, height, z));
        }
    }
    let thickness = D3::thickness(&Shape3::Hull(Hull::new(&points)?));
    assert!(thickness <= 0.1 + 1.0e-4, "thickness {thickness}");
    assert!(thickness > 0.09, "thickness {thickness}");
    Ok(())
}

/// A cube of a metre that moves along y at `speed` towards a static wall `thick` metres thick that
/// lies flat at the origin, `gap` metres above it once the step is done. How many manifolds the
/// world holds after one step.
fn manifolds_against_wall(speed: f32, thick: f32, gap: f32) -> Result<usize, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, thick * 0.5, 10.0),
        },
    ))?;
    let start = 0.5 + thick * 0.5 + gap + speed * DT;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, start, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    world.create_body(&falling)?;
    world.step(DT)?;
    Ok(world.manifolds().as_slice().len())
}

#[test]
fn a_thick_cube_that_moves_more_than_a_thin_wall_has_a_contact_before_it_touches()
-> Result<(), PhysicsError> {
    // 30 m/s is half a metre per step: less than the cube, more than a wall of 0.1 m. It ends the
    // step 0.15 m above the wall, outside the broadphase margin of 0.1 m.
    assert_eq!(manifolds_against_wall(30.0, 0.1, 0.15)?, 1);
    Ok(())
}

/// The height of a cube of a metre after it fell at 55 m/s from `drop_y` towards a wall 0.1 m thick.
fn height_after_landing_on_wall(drop_y: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::new(0.0, -9.81, 0.0))?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, drop_y, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -55.0, 0.0);
    let handle = world.create_body(&falling)?;
    for _ in 0..120 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.position().y)
}

#[test]
fn a_thick_cube_that_lands_at_55_metres_a_second_stays_on_a_thin_wall() -> Result<(), PhysicsError>
{
    // Twenty heights, 0.05 m apart: together they cover a whole step of the cube (0.92 m), so some
    // of them put the cube on the far side of the wall at the end of a step. It rests at 0.55 m.
    for k in 0..20_u8 {
        let y = height_after_landing_on_wall(12.0 + f32::from(k) * 0.05)?;
        assert!(y > 0.5, "drop {k}: the cube went through the wall, y = {y}");
    }
    Ok(())
}
