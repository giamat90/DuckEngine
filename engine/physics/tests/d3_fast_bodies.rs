//! A body that moves farther in one step than the thinnest size of either shape can pass it, and so
//! it still meets the other one (cards 9-52 and 9-54): the distance within which two shapes get a
//! speculative contact grows with the distance they close in one step, but only for such a pair and
//! only up to a bound, and a thin plate that lands fast stops on a thick floor instead of passing it.

use base::math::{Quat, Vec3};
use physics::core::{Dim, PhysicsError};
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, D3, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    HingeJoint3, Hull, Joint3, JointDesc, STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig,
    World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;

fn world(gravity: Vec3) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 8,
        gravity,
        max_pairs: 256,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 256,
        max_joints: 1,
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

/// The height of a cube of a metre after it fell at `speed` from `drop_y` towards a wall 0.1 m thick.
fn height_after_wall(speed: f32, drop_y: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, drop_y, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    let handle = world.create_body(&falling)?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.position().y)
}

#[test]
fn a_cube_faster_than_the_bound_does_not_pass_a_thin_wall() -> Result<(), PhysicsError> {
    // 120 m/s is 2 m per step, twice the bound of 9-54. Twenty heights 0.1 m apart cover a step
    // of the cube; the wall is 0.1 m thick and the cube rests with its centre at 0.55 m.
    for k in 0..20_u8 {
        let y = height_after_wall(120.0, 12.0 + f32::from(k) * 0.1)?;
        assert!(y > 0.4, "drop {k}: the cube went through the wall, y = {y}");
    }
    Ok(())
}

#[test]
fn a_plate_that_lands_at_118_metres_a_second_stays_on_the_floor() -> Result<(), PhysicsError> {
    // From 700 m (118 m/s): past the bound of 9-54 (60 m/s).
    assert_eq!(plates_below(700.0, 1.0)?, 0, "fell through");
    Ok(())
}

#[test]
fn a_cube_that_slides_along_a_floor_at_120_metres_a_second_is_not_held_back()
-> Result<(), PhysicsError> {
    // Two metres per step along a floor it touches: its path is not towards the floor, so the
    // time of impact does not stop it.
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1000.0, 0.5, 10.0),
        },
    ))?;
    let mut sliding = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, 0.5, 0.0), cube(0.5));
    sliding.linear_velocity = Vec3::new(120.0, 0.0, 0.0);
    let handle = world.create_body(&sliding)?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    let x = world.body(handle)?.position().x;
    assert!(x > 55.0, "it was held back: x = {x}");
    Ok(())
}

#[test]
fn a_cube_faster_than_the_bound_does_not_pass_a_thin_sheet_that_can_move()
-> Result<(), PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    let sheet = world.create_body(&BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, 12.0, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    let cube_handle = world.create_body(&falling)?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    let (cube_y, sheet_y) = (
        world.body(cube_handle)?.position().y,
        world.body(sheet)?.position().y,
    );
    assert!(
        cube_y > sheet_y,
        "the cube passed the sheet: {cube_y} against {sheet_y}"
    );
    Ok(())
}

#[test]
fn a_cube_at_any_given_speed_does_not_pass_a_thin_wall() -> Result<(), PhysicsError> {
    // Card 9-72 (owner, 2026-12-03: lift the cap to the largest given speed): the time of impact
    // followed a body only up to 3 m a step (180 m/s at 60 Hz), so a unit cube at 180 m/s passed
    // a wall of 0.1 m that it stopped on at 175. This test replaces the one that pinned that cliff
    // (`a_cube_faster_than_the_followed_speed_is_left_as_before`, 250 m/s passed).
    for speed in [180.0, 250.0, 1000.0, physics::core::MAX_GIVEN_SPEED] {
        for k in 0..5_u8 {
            let drop = 12.0 + speed * DT * 2.0 + f32::from(k) * 0.2;
            let y = height_after_wall(speed, drop)?;
            assert!(y > 0.0, "{speed} m/s from {drop}: ended at {y}");
        }
    }
    Ok(())
}

#[test]
fn a_body_faster_than_the_bound_that_crosses_nothing_in_a_step_is_not_held()
-> Result<(), PhysicsError> {
    // 100 m/s is 1.67 m per step, past the bound of 9-54 (card 9-54 kept the fixed margin here
    // and this test said so) and inside the followed speeds of 9-59. The cube ends the step
    // 0.05 m above the floor: it crossed nothing, so nothing holds it back and it has no contact;
    // the next step's path does cross the floor and is held (the wall tests above).
    assert_eq!(manifolds_after_one_step(0.25, 100.0, 0.05)?, 0);
    Ok(())
}

/// The height of a cube of a metre turned by `angle` about `axis` after it fell at 120 m/s from
/// `drop_y` towards the wall of 0.1 m.
fn height_of_turned_cube(axis: Vec3, angle: f32, drop_y: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, drop_y, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    falling.rotation = Quat::from_axis_angle(axis.normalized().unwrap_or(Vec3::Y), angle)
        .unwrap_or(Quat::IDENTITY);
    let handle = world.create_body(&falling)?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.position().y)
}

#[test]
fn a_turned_cube_faster_than_the_bound_does_not_pass_a_thin_wall() -> Result<(), PhysicsError> {
    // On a corner, on an edge and in between: the shapes whose nearest point is not the middle of a face.
    for (axis, angle) in [
        (Vec3::Z, 0.785),
        (Vec3::X, 0.6),
        (Vec3::new(1.0, 0.0, 1.0), 0.955),
        (Vec3::new(0.3, 1.0, 0.8), 0.4),
    ] {
        for k in 0..10_u8 {
            let y = height_of_turned_cube(axis, angle, 12.0 + f32::from(k) * 0.2)?;
            assert!(
                y > 0.3,
                "{axis:?} {angle} drop {k}: the cube went through, y = {y}"
            );
        }
    }
    Ok(())
}

/// A cube of a metre made `gap` metres above a wall 0.1 m thick and moving at `speed` towards it,
/// stepped at once: its height after `steps` steps (card 9-60).
fn height_of_cube_made_near_wall(speed: f32, gap: f32, steps: u32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut falling = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 0.55 + gap, 0.0),
        cube(0.5),
    );
    falling.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    let handle = world.create_body(&falling)?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.position().y)
}

#[test]
fn a_fast_cube_made_just_above_a_thin_wall_does_not_pass_it_in_its_first_step()
-> Result<(), PhysicsError> {
    // 55 m/s is 0.92 m a step; made 0.15 to 0.6 m above the wall, it reaches it in the first step.
    for k in 0..10_u8 {
        let y = height_of_cube_made_near_wall(55.0, 0.15 + 0.05 * f32::from(k), 30)?;
        assert!(y > 0.5, "gap {k}: the cube went through the wall, y = {y}");
    }
    Ok(())
}

#[test]
fn a_fast_cube_whose_step_time_grows_does_not_pass_a_thin_wall() -> Result<(), PhysicsError> {
    // Stepped at 1/240 s first, so its box is grown for a quarter step; then at 1/60 s it moves
    // 0.92 m in the next step.
    for k in 0..10_u8 {
        let mut world = world(Vec3::ZERO)?;
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            Vec3::ZERO,
            Shape3::Box {
                half_extents: Vec3::new(10.0, 0.05, 10.0),
            },
        ))?;
        let start = 0.55 + 55.0 / 240.0 + 0.15 + 0.05 * f32::from(k);
        let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, start, 0.0), cube(0.5));
        falling.linear_velocity = Vec3::new(0.0, -55.0, 0.0);
        let handle = world.create_body(&falling)?;
        world.step(1.0 / 240.0)?;
        for _ in 0..30 {
            world.step(DT)?;
        }
        let y = world.body(handle)?.position().y;
        assert!(y > 0.5, "gap {k}: the cube went through the wall, y = {y}");
    }
    Ok(())
}

#[test]
fn a_thin_shape_anywhere_grows_the_box_of_a_fast_thick_body() -> Result<(), PhysicsError> {
    // A cube of a metre at 30 m/s (0.5 m a step) towards a thick floor that it ends 0.3 m above:
    // the pair is in the list only when a thin shape is somewhere else in the world (card 9-58;
    // a guard of 9-58's rule that 9-60's review asked for, not a test of 9-60's change).
    let pairs_with = |thin: bool| -> Result<usize, PhysicsError> {
        let mut world = world(Vec3::ZERO)?;
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            Vec3::new(0.0, -0.5, 0.0),
            Shape3::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
        ))?;
        if thin {
            world.create_body(&BodyDesc::new(
                BodyKind::Static,
                Vec3::new(50.0, 0.0, 0.0),
                Shape3::Sphere { radius: 0.05 },
            ))?;
        }
        let mut falling =
            BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, 0.8 + 0.5, 0.0), cube(0.5));
        falling.linear_velocity = Vec3::new(0.0, -30.0, 0.0);
        world.create_body(&falling)?;
        world.step(DT)?;
        Ok(world.pairs().as_slice().len())
    };
    assert_eq!(pairs_with(false)?, 0);
    assert_eq!(pairs_with(true)?, 1);
    Ok(())
}

#[test]
fn the_thinnest_size_of_a_hull_thin_between_two_edges() -> Result<(), PhysicsError> {
    use physics::core::Dim;
    use physics::d3::D3;
    // Two crossed edges 0.2 m apart, the upper one turned and shifted: the thinnest width is
    // between the edges (along z), not along a face normal or a principal axis.
    let (c, s) = (0.5_f32, 0.866_025_4_f32);
    let corners = [
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(0.3 - c, -s, 0.2),
        Vec3::new(0.3 + c, s, 0.2),
    ];
    let thickness = D3::thickness(&Shape3::Hull(Hull::new(&corners)?));
    assert!((thickness - 0.2).abs() < 1.0e-4, "thickness {thickness}");
    Ok(())
}

#[test]
fn a_resting_cube_given_55_metres_a_second_does_not_pass_a_thin_wall() -> Result<(), PhysicsError> {
    // Resting 0.3 m above the wall with no gravity, then sent at it: its box was not grown when
    // the last step ended (card 9-60, review).
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let handle = world.create_body(&BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 0.85, 0.0),
        cube(0.5),
    ))?;
    world.step(DT)?;
    world.set_linear_velocity(handle, Vec3::new(0.0, -55.0, 0.0))?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    let y = world.body(handle)?.position().y;
    assert!(y > 0.5, "the cube went through the wall, y = {y}");
    Ok(())
}

#[test]
fn two_fast_bodies_that_cross_in_a_step_meet() -> Result<(), PhysicsError> {
    // A cube of a metre and a plate 0.1 m thick fly at each other at 90 m/s each (1.5 m a step
    // each, 3 m together); started 2 to 4 m apart, some meet inside a step and end it apart
    // (card 9-61).
    let plate = Shape3::Box {
        half_extents: Vec3::new(2.0, 0.05, 2.0),
    };
    for k in 0..20_u8 {
        let mut world = world(Vec3::ZERO)?;
        let mut sheet = BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, plate);
        sheet.linear_velocity = Vec3::new(0.0, 90.0, 0.0);
        let sheet = world.create_body(&sheet)?;
        let gap = 2.0 + 0.1 * f32::from(k);
        let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, gap, 0.0), cube(0.5));
        falling.linear_velocity = Vec3::new(0.0, -90.0, 0.0);
        let cube_handle = world.create_body(&falling)?;
        for _ in 0..10 {
            world.step(DT)?;
        }
        let (cube_y, sheet_y) = (
            world.body(cube_handle)?.position().y,
            world.body(sheet)?.position().y,
        );
        assert!(
            cube_y > sheet_y,
            "start {k}: they passed each other: {cube_y} against {sheet_y}"
        );
    }
    Ok(())
}

#[test]
fn a_cube_that_slides_into_a_floor_at_120_metres_a_second_is_not_frozen() -> Result<(), PhysicsError>
{
    // Resting on a floor and sent along it at 120 m/s with 2 m/s into it: the floor is already
    // touched, so the contact holds it and the time of impact must not stop it (card 9-61).
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1000.0, 0.5, 10.0),
        },
    ))?;
    let handle = world.create_body(&BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 0.5, 0.0),
        cube(0.5),
    ))?;
    world.step(DT)?;
    world.set_linear_velocity(handle, Vec3::new(120.0, -2.0, 0.0))?;
    for _ in 0..30 {
        world.step(DT)?;
    }
    let at = world.body(handle)?.position();
    assert!(at.x > 50.0, "it was frozen: x = {}", at.x);
    assert!(at.y > 0.3, "it went into the floor: y = {}", at.y);
    Ok(())
}

/// The height of the plate hull turned by `angle` about `axis` after it fell at 150 m/s from
/// `drop_y` towards the wall of 0.1 m.
fn plate_height_after_wall(axis: Vec3, angle: f32, drop_y: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, drop_y, 0.0),
        Shape3::Hull(Hull::new(&plate())?),
    );
    desc.rotation = Quat::from_axis_angle(axis.normalized().unwrap_or(Vec3::Y), angle)
        .unwrap_or(Quat::IDENTITY);
    desc.linear_velocity = Vec3::new(0.0, -150.0, 0.0);
    let handle = world.create_body(&desc)?;
    for _ in 0..20 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.position().y)
}

#[test]
fn thin_plates_turned_every_way_faster_than_the_bound_do_not_pass_a_thin_wall()
-> Result<(), PhysicsError> {
    // The gap of the search is the smallest separation of a clipped manifold; a plate hull turned
    // so that an edge or a corner leads is where that could be too large (card 9-61). Edge first
    // at 150 m/s, the contact alone spins the plate and it passed before the stop of card 9-61.
    let axes = [
        Vec3::X,
        Vec3::new(0.2, 1.0, 0.7),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::Z,
    ];
    for k in 0..12_u8 {
        let angle = 0.1 + 0.5 * f32::from(k);
        for axis in axes {
            let y = plate_height_after_wall(axis, angle, 12.0 + 0.07 * f32::from(k))?;
            assert!(y > 0.0, "{axis:?} {angle}: the plate went through, y = {y}");
        }
    }
    Ok(())
}

#[test]
fn two_touching_cubes_that_fall_together_at_100_metres_a_second_keep_falling()
-> Result<(), PhysicsError> {
    // 1.67 m a step each; the upper one presses on the lower at 0.5 m/s, so they close by less than
    // a centimetre a step: no time of impact, they are left to their contact (card 9-61, review).
    let mut world = world(Vec3::ZERO)?;
    let mut handles = Vec::new();
    for (y, speed) in [(0.0, 100.0), (1.0, 100.5)] {
        let mut desc = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, y, 0.0), cube(0.5));
        desc.linear_velocity = Vec3::new(0.0, -speed, 0.0);
        handles.push(world.create_body(&desc)?);
    }
    for _ in 0..5 {
        world.step(DT)?;
    }
    for (handle, start) in handles.into_iter().zip([0.0, 1.0]) {
        let fell = start - world.body(handle)?.position().y;
        assert!(
            fell > 8.0,
            "a cube was held: it fell {fell} m in five steps"
        );
    }
    Ok(())
}

#[test]
fn two_touching_cubes_side_by_side_that_land_from_different_heights_in_one_step_both_rest_on_the_floor()
-> Result<(), PhysicsError> {
    // Card 9-79: the later-round rule "a pair in touch at the end is not searched". Both cubes fall
    // at 120 m/s (2 m a step), side by side, their sides in touch (or overlapping a little), one
    // 1.9 m and the other 0.1 m above a floor: the first round holds each on the floor, after ways
    // 1.8 m apart, so in the next round the two are a fast pair that was held back and ends in
    // touch. Searched along that way from where both began (0.8 m apart in height), the higher
    // cube's lower edge would meet the other's upper edge after about 0.44 of it, and the higher
    // cube would be stopped in the air (1.57 m up, measured with the rule removed). The pairs that
    // overlap a little count as in touch: within the speculative margin they are left to their
    // contact.
    for overlap in [0.0, 0.005, 0.015] {
        let mut world = world(Vec3::ZERO)?;
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            Vec3::new(0.0, -0.5, 0.0),
            Shape3::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
        ))?;
        let mut handles = Vec::new();
        for (x, above) in [(-0.5, 1.9), (0.5 - overlap, 0.1)] {
            let mut desc =
                BodyDesc::new(BodyKind::Dynamic, Vec3::new(x, 0.5 + above, 0.0), cube(0.5));
            desc.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
            handles.push(world.create_body(&desc)?);
        }
        world.step(DT)?;
        for handle in handles {
            let height = world.body(handle)?.position().y;
            // On the floor: its centre half a metre up, within the speculative margin.
            assert!(
                (height - 0.5).abs() <= DEFAULT_SPECULATIVE_MARGIN,
                "overlap {overlap}: a cube ended with its centre {height} m up"
            );
        }
    }
    Ok(())
}

/// The cube and the plate of `two_fast_bodies_that_cross_in_a_step_meet`, at `cube_speed` and
/// `plate_speed` towards each other from `gap` apart, after `steps` steps: their heights and
/// the total momentum along y before and after.
fn cube_against_plate(
    cube_speed: f32,
    plate_speed: f32,
    gap: f32,
    steps: u32,
) -> Result<(f32, f32, f32, f32), PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    let mut sheet = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(2.0, 0.05, 2.0),
        },
    );
    sheet.linear_velocity = Vec3::new(0.0, plate_speed, 0.0);
    let sheet = world.create_body(&sheet)?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, gap, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -cube_speed, 0.0);
    let cube_handle = world.create_body(&falling)?;
    let momentum = |world: &World| -> Result<f32, PhysicsError> {
        let mut total = 0.0;
        for handle in [sheet, cube_handle] {
            let body = world.body(handle)?;
            total += body.linear_velocity().y / body.inverse_mass();
        }
        Ok(total)
    };
    let before = momentum(&world)?;
    for _ in 0..steps {
        world.step(DT)?;
    }
    Ok((
        world.body(cube_handle)?.position().y,
        world.body(sheet)?.position().y,
        before,
        momentum(&world)?,
    ))
}

#[test]
fn a_crossing_pair_keeps_its_momentum() -> Result<(), PhysicsError> {
    // The stop at the time of impact keeps the momentum along the normal (with no restitution the
    // two leave with the speed they share, weighed by their masses).
    for k in 0..20_u8 {
        let (_, _, before, after) = cube_against_plate(90.0, 90.0, 2.0 + 0.1 * f32::from(k), 10)?;
        assert!(
            (after - before).abs() <= 0.01 * before.abs(),
            "start {k}: momentum {before} became {after}"
        );
    }
    Ok(())
}

#[test]
fn a_fast_cube_and_a_slower_plate_that_comes_at_it_do_not_pass_each_other()
-> Result<(), PhysicsError> {
    // The plate goes 0.83 m a step, under the bound: it is not held back, so the cube is searched
    // against where the plate ended (card 9-61, review).
    for k in 0..20_u8 {
        let (cube_y, sheet_y, _, _) =
            cube_against_plate(100.0, 50.0, 2.0 + 0.1 * f32::from(k), 10)?;
        assert!(
            cube_y > sheet_y,
            "start {k}: they passed each other: {cube_y} against {sheet_y}"
        );
    }
    Ok(())
}

/// The speed along y of a ball of restitution `restitution` that hit the wall of 0.1 m at
/// `speed`, ten steps after it was dropped 12 m above it.
fn ball_speed_after_wall(speed: f32, restitution: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 12.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(0.0, -speed, 0.0);
    ball.restitution = restitution;
    let handle = world.create_body(&ball)?;
    for _ in 0..10 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.linear_velocity().y)
}

#[test]
fn a_bouncy_ball_caught_by_the_time_of_impact_still_bounces() -> Result<(), PhysicsError> {
    // 120 m/s: the hit is caught by the time of impact (card 9-62, owner: keep the bounce).
    let up = ball_speed_after_wall(120.0, 0.8)?;
    assert!((up - 96.0).abs() < 5.0, "it left at {up} m/s, not about 96");
    let dead = ball_speed_after_wall(120.0, 0.0)?;
    assert!(
        dead.abs() < 1.0,
        "with no restitution it left at {dead} m/s"
    );
    Ok(())
}

/// The cube and the plate of `cube_against_plate` with restitution `restitution` on both, after
/// the step in which they meet: their speeds along y and the total momentum before and after.
fn bouncing_pair(restitution: f32, gap: f32) -> Result<(f32, f32, f32, f32), PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    let mut sheet = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(2.0, 0.05, 2.0),
        },
    );
    sheet.linear_velocity = Vec3::new(0.0, 90.0, 0.0);
    sheet.restitution = restitution;
    let sheet = world.create_body(&sheet)?;
    let mut falling = BodyDesc::new(BodyKind::Dynamic, Vec3::new(0.0, gap, 0.0), cube(0.5));
    falling.linear_velocity = Vec3::new(0.0, -90.0, 0.0);
    falling.restitution = restitution;
    let cube_handle = world.create_body(&falling)?;
    let state = |world: &World| -> Result<(f32, f32, f32), PhysicsError> {
        let (c, s) = (world.body(cube_handle)?, world.body(sheet)?);
        let momentum =
            c.linear_velocity().y / c.inverse_mass() + s.linear_velocity().y / s.inverse_mass();
        Ok((c.linear_velocity().y, s.linear_velocity().y, momentum))
    };
    let (_, _, before) = state(&world)?;
    for _ in 0..10 {
        world.step(DT)?;
        let (cube_v, sheet_v, after) = state(&world)?;
        if cube_v > -89.0 {
            return Ok((cube_v, sheet_v, before, after));
        }
    }
    let (cube_v, sheet_v, after) = state(&world)?;
    Ok((cube_v, sheet_v, before, after))
}

#[test]
fn a_bouncing_pair_caught_by_the_time_of_impact_parts_at_restitution_times_its_closing_speed()
-> Result<(), PhysicsError> {
    // Closing at 180 m/s with restitution 0.5: they part at about 90 m/s, momentum kept.
    for k in 0..10_u8 {
        let (cube_v, sheet_v, before, after) = bouncing_pair(0.5, 2.0 + 0.1 * f32::from(k))?;
        let parting = cube_v - sheet_v;
        assert!(
            (parting - 90.0).abs() < 9.0,
            "start {k}: they part at {parting} m/s"
        );
        assert!(
            (after - before).abs() <= 0.01 * before.abs().max(1.0),
            "start {k}: momentum {before} became {after}"
        );
    }
    Ok(())
}

#[test]
fn the_bouncier_body_decides_the_bounce_of_a_caught_hit() -> Result<(), PhysicsError> {
    // A ball of no restitution on a wall of restitution 0.8: it bounces as a ball of 0.8 would,
    // the larger of the two, as the contact solver takes it.
    let mut world = world(Vec3::ZERO)?;
    let mut wall = BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    );
    wall.restitution = 0.8;
    world.create_body(&wall)?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 12.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    let handle = world.create_body(&ball)?;
    for _ in 0..10 {
        world.step(DT)?;
    }
    let up = world.body(handle)?.linear_velocity().y;
    assert!((up - 96.0).abs() < 5.0, "it left at {up} m/s, not about 96");
    Ok(())
}

/// The world of these tests with the solver's restitution threshold set to `threshold`.
fn world_with_threshold(threshold: f32) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 8,
        gravity: Vec3::ZERO,
        max_pairs: 256,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 256,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig {
            restitution_threshold: threshold,
            ..SolverConfig::DEFAULT
        },
        sleep: SleepConfig::DEFAULT,
    })
}

#[test]
fn a_caught_hit_slower_than_the_restitution_threshold_does_not_bounce() -> Result<(), PhysicsError>
{
    // Card 9-63: the parting at a time of impact keeps the solver's threshold, as a contact does.
    let mut world = world_with_threshold(200.0)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 12.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    ball.restitution = 0.8;
    let handle = world.create_body(&ball)?;
    for _ in 0..10 {
        world.step(DT)?;
    }
    let body = world.body(handle)?;
    assert!(body.position().y > 0.0, "the ball passed the wall");
    let left = body.linear_velocity().y;
    assert!(left.abs() < 1.0, "it left at {left} m/s");
    Ok(())
}

/// The speeds along y of a light ball that falls on a heavy plate rising to a ledge, after the step
/// in which the plate meets the ledge first and the ball meets the plate, and the energy of the two
/// (of motion and of turn) before and after.
fn ball_on_a_plate_under_a_ledge(height: f32) -> Result<(f32, f32, f32, f32), PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    let mut ledge = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.9, 0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(0.2, 0.05, 0.2),
        },
    );
    ledge.restitution = 1.0;
    world.create_body(&ledge)?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, height, 0.0),
        Shape3::Sphere { radius: 0.1 },
    );
    ball.linear_velocity = Vec3::new(0.0, -100.0, 0.0);
    ball.restitution = 1.0;
    let ball = world.create_body(&ball)?;
    let mut plate = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(1.0, 0.05, 1.0),
        },
    );
    plate.linear_velocity = Vec3::new(0.0, 100.0, 0.0);
    plate.restitution = 1.0;
    let plate = world.create_body(&plate)?;
    let energy = |world: &World| -> Result<f32, PhysicsError> {
        [ball, plate].iter().try_fold(0.0, |sum, &handle| {
            let body = world.body(handle)?;
            let speed = body.linear_velocity();
            let principal = body.rotation() * body.inertia_frame();
            let local = principal.conjugate().rotate(body.angular_velocity());
            let inverse = body.inverse_inertia();
            let turn = local.x * local.x / inverse.x
                + local.y * local.y / inverse.y
                + local.z * local.z / inverse.z;
            Ok(sum + 0.5 * (speed.dot(speed) / body.inverse_mass() + turn))
        })
    };
    let before = energy(&world)?;
    world.step(DT)?;
    let after = energy(&world)?;
    let ball_v = world.body(ball)?.linear_velocity().y;
    let plate_v = world.body(plate)?.linear_velocity().y;
    Ok((ball_v, plate_v, before, after))
}

#[test]
fn a_body_whose_first_hit_is_another_body_takes_the_push_of_what_met_it_and_no_energy_is_added()
-> Result<(), PhysicsError> {
    // Card 9-63: the plate meets the ledge first, the ball meets the plate; each meeting is one
    // push on both bodies, so the energy of a fully elastic step stays what it was. Card 9-70: the
    // ledge meets the plate 0.85 m off its centre, so the push turns the plate, which leaves
    // still rising at 35.2 m/s (it went back down at the push along the normal alone); one push of
    // the ledge alone, closed form: 100 - 2 * 100 / (1 / 0.4 + 0.85 * 0.85 * 7.48) / 0.4 = 36.7.
    // The energy, now with the turn, is kept to five digits.
    for k in 0..6_u8 {
        let (ball_v, plate_v, before, after) =
            ball_on_a_plate_under_a_ledge(1.5 + 0.05 * f32::from(k))?;
        assert!(ball_v > 250.0, "start {k}: the ball left at {ball_v} m/s");
        assert!(
            (30.0..40.0).contains(&plate_v),
            "start {k}: the plate left at {plate_v} m/s"
        );
        assert!(
            after <= before * 1.001,
            "start {k}: the energy went from {before} to {after}"
        );
    }
    Ok(())
}

#[test]
fn a_sleeping_body_that_a_fast_one_meets_wakes_and_moves() -> Result<(), PhysicsError> {
    // Card 9-63: the push of a time of impact wakes what it pushes; a sleeping body is at rest.
    let mut world = world(Vec3::ZERO)?;
    let resting = world.create_body(&BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, cube(0.5)))?;
    for _ in 0..60 {
        world.step(DT)?;
    }
    assert!(world.body(resting)?.is_asleep(), "the cube fell asleep");
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(-5.0, 0.0, 0.0),
        Shape3::Sphere { radius: 0.25 },
    );
    ball.linear_velocity = Vec3::new(120.0, 0.0, 0.0);
    world.create_body(&ball)?;
    for _ in 0..10 {
        world.step(DT)?;
    }
    let cube = world.body(resting)?;
    assert!(
        cube.position().x > 0.5,
        "the cube is at x {} and asleep: {}",
        cube.position().x,
        cube.is_asleep()
    );
    Ok(())
}

/// The speed along y a ball of restitution 0.8 leaves a wall with after it hit it at 120 m/s,
/// with the solver's restitution threshold at `threshold`.
fn bounce_with_threshold(threshold: f32) -> Result<f32, PhysicsError> {
    let mut world = world_with_threshold(threshold)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.05, 10.0),
        },
    ))?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 12.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    ball.restitution = 0.8;
    let handle = world.create_body(&ball)?;
    for _ in 0..10 {
        world.step(DT)?;
    }
    Ok(world.body(handle)?.linear_velocity().y)
}

#[test]
fn a_caught_hit_exactly_at_the_restitution_threshold_bounces() -> Result<(), PhysicsError> {
    // As in the solver, a pair that closes at the threshold itself bounces.
    let at = bounce_with_threshold(120.0)?;
    assert!(
        (at - 96.0).abs() < 5.0,
        "at the threshold it left at {at} m/s"
    );
    let above = bounce_with_threshold(120.01)?;
    assert!(above.abs() < 1.0, "just above it left at {above} m/s");
    Ok(())
}

/// Card 9-67: a cube that chases a slower one along x, the slower one stopped by a static wall in
/// the step. The two close by less than the follow limit, so before the card the pair was not
/// searched; the slower cube was held back at the wall and the chaser was not, and ended the step
/// inside it (0.86 m at 120 and 90 m/s; both at the same place at 150 and 100). Returns how far
/// the chaser's front is past the back of the other, and the other's front past the wall's face.
fn chase(behind_speed: f32, ahead_speed: f32) -> Result<(f32, f32), PhysicsError> {
    const WALL_FACE: f32 = 1.15;
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(WALL_FACE + 0.05, 0.0, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(0.05, 3.0, 3.0),
        },
    ))?;
    let ahead = world.create_body(&BodyDesc {
        linear_velocity: Vec3::new(ahead_speed, 0.0, 0.0),
        ..BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, cube(0.5))
    })?;
    let behind = world.create_body(&BodyDesc {
        linear_velocity: Vec3::new(behind_speed, 0.0, 0.0),
        ..BodyDesc::new(BodyKind::Dynamic, Vec3::new(-1.5, 0.0, 0.0), cube(0.5))
    })?;
    world.step(DT)?;
    let front = world.body(behind)?.position().x + 0.5;
    let ahead = world.body(ahead)?.position().x;
    Ok((front - (ahead - 0.5), ahead + 0.5 - WALL_FACE))
}

#[test]
fn a_cube_that_chases_a_slower_one_stopped_by_a_wall_does_not_end_inside_it()
-> Result<(), PhysicsError> {
    // (behind, ahead) in m/s: both followed (more than 1 m a step), closing less than 1 m. A held
    // body stops within the speculative margin (0.02 m) of what it met, so a pair apart or touching
    // is below 0.01 into each other; before card 9-67 it was 0.25 to 1 m.
    for (behind_speed, ahead_speed) in
        [(120.0, 90.0), (150.0, 100.0), (120.0, 70.0), (170.0, 110.0)]
    {
        let (into_other, into_wall) = chase(behind_speed, ahead_speed)?;
        assert!(
            into_other < 0.01,
            "{behind_speed} and {ahead_speed}: {into_other} into the other"
        );
        assert!(
            into_wall < 0.01,
            "{behind_speed} and {ahead_speed}: {into_wall} into the wall"
        );
    }
    Ok(())
}

/// Card 9-67: a row of cubes 1.5 m apart along x, each faster than the one ahead (`speeds`, the
/// first is the one nearest the wall), all followed; the first is stopped by a static wall in the
/// step. Returns the deepest overlap of two neighbours, and of the first with the wall.
fn row_into_wall(speeds: &[f32]) -> Result<(f32, f32), PhysicsError> {
    const WALL_FACE: f32 = 1.15;
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(WALL_FACE + 0.05, 0.0, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(0.05, 3.0, 3.0),
        },
    ))?;
    let mut handles = Vec::new();
    for (place, &speed) in (0_u8..).zip(speeds) {
        handles.push(world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(speed, 0.0, 0.0),
            ..BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::new(-1.5 * f32::from(place), 0.0, 0.0),
                cube(0.5),
            )
        })?);
    }
    world.step(DT)?;
    let mut xs = Vec::new();
    for handle in handles {
        xs.push(world.body(handle)?.position().x);
    }
    let neighbours = xs
        .windows(2)
        .map(|pair| pair[1] + 0.5 - (pair[0] - 0.5))
        .fold(f32::NEG_INFINITY, f32::max);
    Ok((neighbours, xs.first().map_or(0.0, |x| x + 0.5) - WALL_FACE))
}

#[test]
fn a_row_of_cubes_each_faster_than_the_one_ahead_does_not_end_inside_itself_at_a_wall()
-> Result<(), PhysicsError> {
    // The same bound as the chase above.
    for speeds in [
        [90.0, 120.0, 150.0, 175.0],
        [70.0, 110.0, 140.0, 170.0],
        [100.0, 130.0, 150.0, 160.0],
    ] {
        let (into_neighbour, into_wall) = row_into_wall(&speeds)?;
        assert!(
            into_neighbour < 0.01,
            "{speeds:?}: {into_neighbour} into a neighbour"
        );
        assert!(into_wall < 0.01, "{speeds:?}: {into_wall} into the wall");
    }
    Ok(())
}

#[test]
fn the_depth_of_two_cubes_is_how_far_they_go_into_each_other_and_zero_apart() {
    use physics::core::{Dim, Placed};
    let at = |x: f32| Placed::new(cube(0.5), Vec3::new(x, 0.0, 0.0), Quat::IDENTITY);
    let deep = physics::d3::D3::depth(&at(0.0), &at(0.7));
    assert!((deep - 0.3).abs() < 1.0e-4, "{deep}");
    assert!(physics::d3::D3::depth(&at(0.0), &at(1.2)).abs() < f32::EPSILON);
}

/// Card 9-67 (review): two cubes that overlap 0.1 m and move together along z at `speed` (both
/// followed, the first closing a little), and in the same step an unrelated cube stopped by a static wall, so a later round of
/// holding back runs. Returns how far the pair went along z in the step.
fn overlapping_pair_beside_a_hit(speed: f32) -> Result<f32, PhysicsError> {
    let mut world = world(Vec3::ZERO)?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(1.2, 0.0, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(0.05, 1.0, 1.0),
        },
    ))?;
    world.create_body(&BodyDesc {
        linear_velocity: Vec3::new(120.0, 0.0, 0.0),
        ..BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, cube(0.5))
    })?;
    let mut pair = Vec::new();
    // The first also closes on the second at 3 m/s.
    for (x, closing) in [(10.0, 3.0), (10.9, 0.0)] {
        pair.push(world.create_body(&BodyDesc {
            linear_velocity: Vec3::new(closing, 0.0, speed),
            ..BodyDesc::new(BodyKind::Dynamic, Vec3::new(x, 0.0, 0.0), cube(0.5))
        })?);
    }
    world.step(DT)?;
    let first = pair
        .first()
        .map_or(Ok(0.0), |&h| world.body(h).map(|b| b.position().z))?;
    Ok(first)
}

#[test]
fn two_cubes_that_overlap_and_move_together_keep_their_way_when_another_body_is_held_back()
-> Result<(), PhysicsError> {
    for speed in [90.0, 150.0] {
        let went = overlapping_pair_beside_a_hit(speed)?;
        // The solver may change the way a little (the overlap is pushed out sideways).
        assert!(went > 0.9 * speed * DT, "{speed}: went {went}");
    }
    Ok(())
}

/// The angular momentum of a body about the origin, of its motion and of its turn.
fn angular_momentum(w: &World, handle: BodyHandle) -> Result<Vec3, PhysicsError> {
    let body = w.body(handle)?;
    let of_motion = body.position().cross(body.linear_velocity()) * body.mass();
    let principal = body.rotation() * body.inertia_frame();
    let local = principal.conjugate().rotate(body.angular_velocity());
    let inverse = body.inverse_inertia();
    let of_turn = Vec3::new(
        local.x / inverse.x,
        local.y / inverse.y,
        local.z / inverse.z,
    );
    Ok(of_motion + principal.rotate(of_turn))
}

/// Card 9-70: a cube of half side 0.1 flies along x at `speed` at a free unit cube at rest, 0.3 m
/// above its centre, with no gravity and the given restitution, and meets it in the second step:
/// the unit cube's spin about z over the speed, and the total angular momentum about z after four
/// steps over the one before. `shot_first` makes the shot first, so it comes first in the pair.
/// `friction` is that of both bodies (card 9-105: the push of the time of impact brakes the slide
/// between two moving bodies, so the closed form of the frictionless push holds at friction 0).
fn off_centre_hit(
    speed: f32,
    restitution: f32,
    shot_first: bool,
    friction: f32,
) -> Result<(f32, f32), PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let mut target = BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, cube(0.5));
    target.restitution = restitution;
    target.friction = friction;
    let start = Vec3::new(-0.6 - speed * DT * 1.5, 0.3, 0.0);
    let mut shot = BodyDesc::new(BodyKind::Dynamic, start, cube(0.1));
    shot.restitution = restitution;
    shot.friction = friction;
    shot.linear_velocity = Vec3::new(speed, 0.0, 0.0);
    let (target, shot) = if shot_first {
        let shot = w.create_body(&shot)?;
        (w.create_body(&target)?, shot)
    } else {
        (w.create_body(&target)?, w.create_body(&shot)?)
    };
    let before = angular_momentum(&w, target)?.z + angular_momentum(&w, shot)?.z;
    for _ in 0..4 {
        w.step(DT)?;
    }
    let after = angular_momentum(&w, target)?.z + angular_momentum(&w, shot)?.z;
    Ok((w.body(target)?.angular_velocity().z / speed, after / before))
}

#[test]
fn a_fast_off_centre_hit_turns_the_body_it_hits_and_keeps_the_angular_momentum()
-> Result<(), PhysicsError> {
    // Card 9-70: the time of impact (from 60 m/s at 60 steps a second, from 30 m/s since card 9-128) parted the two along the
    // normal only, so the hit body did not turn and the angular momentum was lost (kept: 0.008 at
    // restitution 0) or turned round (-0.984 at restitution 1). The closed form of one push at
    // the point, from the masses (unit cube 1 kg, inverse inertia 6 per kg m2; shot 0.008 kg) and
    // the arm of 0.3 m: the push is (1 + e) v / (1 / 0.008 + 1 + 0.3 * 0.3 * 6) and turns the unit
    // cube by -1.8 rad/s per unit of push. (The contact solver, below 30 m/s since card 9-128,
    // turns it 4 to 6% less and keeps 92 to 99% of the angular momentum, measured below 60 m/s
    // before that card.) At friction 0: since card 9-105 the push
    // brakes the slide between two moving bodies, so at the default friction the spin differs
    // (the next test).
    for restitution in [0.0, 0.5, 1.0] {
        let wanted = -(1.0 + restitution) * 1.8 / (1.0 / 0.008 + 1.0 + 0.54);
        let cases = [false, true]
            .into_iter()
            .flat_map(|first| [61.0, 70.0, 100.0, 150.0, 175.0].map(|speed| (first, speed)));
        for (shot_first, speed) in cases {
            let (spin, kept) = off_centre_hit(speed, restitution, shot_first, 0.0)?;
            let case = format!("e {restitution}, {speed} m/s, shot first {shot_first}");
            assert!(
                (spin - wanted).abs() <= 0.001 * wanted.abs(),
                "{case}: spin {spin}, wanted {wanted}"
            );
            assert!((kept - 1.0).abs() <= 0.001, "{case}: kept {kept}");
        }
    }
    Ok(())
}

#[test]
fn a_fast_off_centre_hit_at_the_default_friction_turns_the_body_within_one_percent_of_the_closed_form()
-> Result<(), PhysicsError> {
    // Card 9-105: with friction in the push between two moving bodies the brake takes part of the
    // slide, so the spin is not the closed form of the frictionless push of the test above:
    // measured 0.34% off at 61 m/s (restitution 0, target first), within 1% at every case.
    let cases = [0.0_f32, 0.5, 1.0].into_iter().flat_map(|restitution| {
        [false, true].into_iter().flat_map(move |first| {
            [61.0, 100.0, 175.0].map(move |speed| (restitution, first, speed))
        })
    });
    for (restitution, shot_first, speed) in cases {
        let wanted = -(1.0 + restitution) * 1.8 / (1.0 / 0.008 + 1.0 + 0.54);
        let friction = physics::core::DEFAULT_FRICTION;
        let (spin, _) = off_centre_hit(speed, restitution, shot_first, friction)?;
        assert!(
            (spin - wanted).abs() <= 0.01 * wanted.abs(),
            "e {restitution}, {speed} m/s, first {shot_first}: spin {spin}, wanted {wanted}"
        );
    }
    Ok(())
}

#[test]
fn the_lever_of_a_spinning_unit_cube_at_a_point_of_its_face() -> Result<(), PhysicsError> {
    // Card 9-70: arm r = (-0.5, 0.3, 0), normal n = x, inverse inertia 6 per kg m2 (1 kg), spin
    // 2 rad/s about z: r x n = (0, 0, -0.3), so the turn is (0, 0, -1.8), the reach 0.3 * 1.8 and
    // the point moves along n at (w x r) . n = -0.3 * 2.
    let mut w = world(Vec3::ZERO)?;
    let mut desc = BodyDesc::new(BodyKind::Dynamic, Vec3::new(1.0, 2.0, 3.0), cube(0.5));
    desc.angular_velocity = Vec3::new(0.0, 0.0, 2.0);
    let handle = w.create_body(&desc)?;
    let point = Vec3::new(0.5, 2.3, 3.0);
    let lever = D3::lever(w.body(handle)?, point, Vec3::new(1.0, 0.0, 0.0));
    let lever = lever.ok_or(PhysicsError::Diverged)?;
    let near = |a: f32, b: f32| (a - b).abs() <= 1e-5;
    assert!(near(lever.turn.z, -1.8) && near(lever.turn.x, 0.0) && near(lever.turn.y, 0.0));
    assert!(near(lever.reach, 0.54), "{}", lever.reach);
    assert!(near(lever.spin_speed, -0.6), "{}", lever.spin_speed);
    Ok(())
}

/// Card 9-71: a rod of half size (1, 0.02, 0.2), lying along x at height 1.5 and turning about z
/// at `spin`, with no gravity, over a static wall of half size (2, 0.05, 2) at height 0.75 that
/// its tip sweeps through: the deepest the two go into each other after each of `steps` steps.
fn spinning_rod_over_a_wall(spin: f32, steps: u32) -> Result<f32, PhysicsError> {
    spinning_rod(spin, steps, false)
}

/// The rod of [`spinning_rod_over_a_wall`], held at its centre by a hinge about z to a small static
/// pivot when `hinged` (card 9-74: a body with a joint is followed for its turn too).
fn spinning_rod(spin: f32, steps: u32, hinged: bool) -> Result<f32, PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let wall = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, 0.75, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(2.0, 0.05, 2.0),
        },
    );
    let wall = w.create_body(&wall)?;
    let mut rod = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 1.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1.0, 0.02, 0.2),
        },
    );
    rod.angular_velocity = Vec3::new(0.0, 0.0, spin);
    let rod = w.create_body(&rod)?;
    if hinged {
        let pivot = BodyDesc::new(
            BodyKind::Static,
            Vec3::new(0.0, 1.5, 0.0),
            Shape3::Sphere { radius: 0.01 },
        );
        let pivot = w.create_body(&pivot)?;
        let hinge = HingeJoint3::new(Vec3::ZERO, Vec3::ZERO, Vec3::Z, Vec3::Z);
        w.create_joint(&JointDesc::new(pivot, rod, Joint3::Hinge(hinge)))?;
    }
    let mut deepest = 0.0_f32;
    for _ in 0..steps {
        w.step(DT)?;
        let depth = D3::depth(&w.body(rod)?.placed(), &w.body(wall)?.placed());
        deepest = deepest.max(depth);
    }
    Ok(deepest)
}

#[test]
fn a_rod_that_turns_its_tip_through_a_wall_faster_than_the_follow_limit_stays_out_of_it()
-> Result<(), PhysicsError> {
    // Card 9-71: the time of impact searched each path with the orientation of the end of the
    // step, so a rod whose tip swept through the wall in one step went 0.27 to 0.30 m into it (90
    // to 180 rad/s). It now turns the bodies along the search and follows a body whose corners
    // move more than the follow limit by turning (from about 60 rad/s here): 0 m. Below that the
    // rod was left to its contacts, which do not reach ahead of a turn (0.11 to 0.27 m at 20 to 60
    // rad/s); card 9-74 follows it too, see the next test.
    for spin in [90.0, 120.0, 150.0, 180.0] {
        let deepest = spinning_rod_over_a_wall(spin, 20)?;
        assert!(deepest < 0.01, "{spin} rad/s: {deepest} m into the wall");
    }
    Ok(())
}

#[test]
fn a_rod_that_turns_its_tip_through_a_wall_below_the_follow_limit_stays_out_of_it()
-> Result<(), PhysicsError> {
    // Card 9-74: below the follow limit the rod was left to its contacts, which reach ahead of a
    // move but not of a turn, so its tip went into the wall: 0.05, 0.15, 0.14, 0.27, 0.02 and
    // 0.11 m at 10, 20, 30, 40, 50 and 60 rad/s (40 steps). A body without a joint whose turn
    // moves a point farther than its own thinnest size in a step is now followed: 0 m.
    for spin in [10.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
        let deepest = spinning_rod_over_a_wall(spin, 40)?;
        assert!(deepest < 0.01, "{spin} rad/s: {deepest} m into the wall");
    }
    Ok(())
}

/// Card 9-74 (review): a plate of half size (1, 0.02, 1) dropped from 1.5 m with gravity, turning
/// about x at `spin`, onto a static box of `half_thickness` (top at 0): over 30 steps, the fastest
/// it moves up and along z.
fn tumbling_plate_landing(half_thickness: f32, spin: f32) -> Result<(f32, f32), PhysicsError> {
    let mut w = world(STANDARD_GRAVITY)?;
    let floor = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -half_thickness, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(20.0, half_thickness, 20.0),
        },
    );
    w.create_body(&floor)?;
    let mut plate = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 1.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(1.0, 0.02, 1.0),
        },
    );
    plate.angular_velocity = Vec3::new(spin, 0.0, 0.0);
    plate.restitution = 0.0;
    let plate = w.create_body(&plate)?;
    let (mut up, mut along) = (f32::MIN, 0.0_f32);
    for _ in 0..30 {
        w.step(DT)?;
        let velocity = w.body(plate)?.linear_velocity();
        up = up.max(velocity.y);
        along = along.max(velocity.z.abs());
    }
    Ok((up, along))
}

#[test]
fn a_tumbling_plate_that_lands_on_a_thick_floor_rolls_on_by_friction_and_does_not_bounce()
-> Result<(), PhysicsError> {
    // Card 9-74, independent review: with every turning thin body followed by the time of impact,
    // the plate was parted from the floor by the push, which then had no friction: it bounced up at
    // 1.43 m/s and kept its spin, with no speed along z. A turn reaches only through a shape
    // thinner than the turn, so a pair is searched for a turn alone only then; the floor is left
    // to its contact, whose friction turns the spin into 2.45 m/s along z (as before the card).
    let (up, along) = tumbling_plate_landing(0.5, 15.0)?;
    assert!(up < 0.2, "bounced up at {up} m/s");
    assert!(along > 2.0, "{along} m/s along z");
    Ok(())
}

#[test]
fn a_tumbling_plate_that_lands_on_a_slab_thinner_than_its_turn_hops_and_rolls_on_by_friction()
-> Result<(), PhysicsError> {
    // Card 9-74, independent review (loop 2): a slab of 2 to 20 cm is thinner than the plate's
    // swing, so the plate is followed and parted from it by the push of the time of impact; since
    // card 9-90 the push has friction, so the plate rolls on (2.28 m/s along z at 15 rad/s and 3.47
    // at 25, with the default friction; 0 before). It hops at the hit: the push stops its falling
    // edge, which tips its middle up. Card 9-92 parts it where it touches, as a rigid edge hit
    // would (0.687 m/s up at 15 rad/s and 2.676 at 25, against 1.431 and 3.799 parted where it was
    // held; `tests/d3_edge_hit.rs`), where the contact of a thick floor gives 0.07 and 1.01 for
    // this drop.
    for (spin, hop) in [(15.0, 0.687), (25.0, 2.676)] {
        for half_thickness in [0.01, 0.03, 0.1] {
            let (up, along) = tumbling_plate_landing(half_thickness, spin)?;
            assert!(
                (up - hop).abs() < 0.05,
                "{spin} rad/s, slab {half_thickness}: up at {up} m/s"
            );
            assert!(
                along > 2.0,
                "{spin} rad/s, slab {half_thickness}: {along} m/s along z"
            );
        }
    }
    Ok(())
}

/// Card 9-71 (review): a body of `shape` that moves along x at 30 m/s and turns about y at
/// `spin`, its lowest point `gap` above a wide static wall it never touches, with no gravity: how
/// far it goes in 30 steps (15 m free).
fn spinning_past_a_wall(
    shape: &Shape3,
    low: f32,
    gap: f32,
    spin: f32,
) -> Result<f32, PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let wall = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.05, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(40.0, 0.05, 40.0),
        },
    );
    w.create_body(&wall)?;
    let mut body = BodyDesc::new(BodyKind::Dynamic, Vec3::new(-7.5, low + gap, 0.0), *shape);
    body.linear_velocity = Vec3::new(30.0, 0.0, 0.0);
    body.angular_velocity = Vec3::new(0.0, spin, 0.0);
    body.friction = 0.0;
    let body = w.create_body(&body)?;
    for _ in 0..30 {
        w.step(DT)?;
    }
    Ok(w.body(body)?.position().x + 7.5)
}

#[test]
fn a_spinning_body_that_passes_a_wall_without_touching_it_is_not_held_back()
-> Result<(), PhysicsError> {
    // Card 9-71, independent review: the search of a turning pair that ran out of rounds held the
    // body where it got to, though it never came within the margin: a ball of radius 0.5 at 0.1 m
    // above a wall at 170 rad/s went 9.16 m of 15, at 0.05 m 4.07 m.
    let ball = Shape3::Sphere { radius: 0.5 };
    let cube = Shape3::Box {
        half_extents: Vec3::new(0.3, 0.3, 0.3),
    };
    let cases = [(ball, 0.5), (cube, 0.3)]
        .into_iter()
        .flat_map(|(shape, low)| [0.05, 0.1, 0.2].map(|gap| (shape, low, gap)))
        .flat_map(|(shape, low, gap)| [120.0, 170.0].map(|spin| (shape, low, gap, spin)));
    for (shape, low, gap, spin) in cases {
        let went = spinning_past_a_wall(&shape, low, gap, spin)?;
        assert!(
            (went - 15.0).abs() < 0.01,
            "{shape:?} {gap} {spin}: went {went} m"
        );
    }
    Ok(())
}

#[test]
fn a_turn_moves_no_point_of_a_sphere_and_the_corner_of_a_box_by_its_distance_from_the_centre() {
    // Card 9-71: the swing of a body is its turn times this reach.
    assert!(D3::reach(&Shape3::Sphere { radius: 0.5 }) <= 0.0);
    let corner = D3::reach(&cube(0.3));
    assert!((corner - 0.3 * 3.0_f32.sqrt()).abs() < 1e-6, "{corner}");
}

#[test]
fn a_turn_too_small_to_measure_keeps_the_end_orientation_exactly() {
    // Card 9-71 (review): 1e-4 rad is below what the angle of two quaternions resolves, so the
    // search keeps the end orientation, as before the card, instead of the start one.
    let end = Quat::from_axis_angle(Vec3::Z, 1.0e-4).unwrap_or(Quat::IDENTITY);
    assert!(D3::turn(Quat::IDENTITY, end) <= 0.0);
    assert_eq!(D3::turned(Quat::IDENTITY, end, 0.0), end);
}

/// Card 9-74 (mutation testing): a ball of radius 0.1 dropped at 120 m/s (2 m a step, followed for
/// its way) onto a free thin plate that turns about y at 6 rad/s (its corners swing 0.07 m a step,
/// more than its thickness of 0.02 but less than the ball's 0.2), with no gravity; `plate_first`
/// picks which body is made first. Returns the lowest height of the ball under the plate's centre.
fn fast_ball_onto_a_turning_plate(plate_first: bool) -> Result<f32, PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let mut plate = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::ZERO,
        Shape3::Box {
            half_extents: Vec3::new(0.5, 0.01, 0.5),
        },
    );
    plate.angular_velocity = Vec3::new(0.0, 6.0, 0.0);
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 3.0, 0.0),
        Shape3::Sphere { radius: 0.1 },
    );
    ball.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
    let (plate, ball) = if plate_first {
        let plate = w.create_body(&plate)?;
        (plate, w.create_body(&ball)?)
    } else {
        let ball = w.create_body(&ball)?;
        (w.create_body(&plate)?, ball)
    };
    let mut lowest = f32::MAX;
    for _ in 0..10 {
        w.step(DT)?;
        let above = w.body(ball)?.position().y - w.body(plate)?.position().y;
        lowest = lowest.min(above);
    }
    Ok(lowest)
}

#[test]
fn a_fast_ball_onto_a_thin_plate_that_turns_less_than_the_ball_is_thick_does_not_pass_through_it()
-> Result<(), PhysicsError> {
    // A pair with a body followed for its way is always searched, whatever the turn of the other.
    for plate_first in [true, false] {
        let lowest = fast_ball_onto_a_turning_plate(plate_first)?;
        assert!(
            lowest > 0.0,
            "plate made first: {plate_first}: the ball went {lowest} m past the plate's centre"
        );
    }
    Ok(())
}

#[test]
fn a_rod_on_a_hinge_that_turns_its_tip_through_a_wall_below_the_follow_limit_stays_out_of_it()
-> Result<(), PhysicsError> {
    // Card 9-74: a body with a joint is followed for its turn as any other (a door or a flail).
    for spin in [10.0, 20.0, 30.0, 40.0, 50.0, 60.0] {
        let deepest = spinning_rod(spin, 40, true)?;
        assert!(deepest < 0.01, "{spin} rad/s: {deepest} m into the wall");
    }
    Ok(())
}
