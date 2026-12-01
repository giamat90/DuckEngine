//! Card 9-51: a hull that lands on a static box fast enough to be deep in it at the first step of
//! contact (more than about 5% of its reach) came to rest 9 to 33 cm inside the box. The contact was
//! deep, so the clip took only the corner that EPA named and not the other corners of the hull's
//! lowest face: one point per step, hopping between corners, and a push-out that never won against
//! the fall. Found with the physics hulls of the Kenney Platformer Kit (card 9-50); the fence below
//! is the 16 corners of `fence-straight` (CC0), the slabs are plain boxes.

use base::math::{Quat, Vec3};
use physics::core::PhysicsError;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, Hull,
    STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

/// The fixed step of every scene: 60 Hz.
const DT: f32 = 1.0 / 60.0;

/// The steps of a drop (10 s): long enough to fall, settle and sleep.
const STEPS: usize = 600;

/// How far into the floor a body at rest may be: the contact margin and the solver's slop.
const REST_DEPTH: f32 = 0.01;

/// The eight corners of `fence-straight`, and the same eight mirrored in x.
fn fence() -> Vec<Vec3> {
    let half = [
        (0.45, 0.4, 0.35),
        (0.45, 0.4, 0.45),
        (0.45, 0.0, 0.35),
        (0.45, 0.0, 0.45),
        (0.5, 0.1, 0.45),
        (0.5, 0.1, 0.49),
        (0.5, 0.35, 0.45),
        (0.5, 0.35, 0.49),
    ];
    [1.0_f32, -1.0]
        .into_iter()
        .flat_map(|side| half.map(|(x, y, z)| Vec3::new(x * side, y, z)))
        .collect()
}

/// The eight corners of a box of half sides `half`.
fn slab(half: Vec3) -> Vec<Vec3> {
    (0..8)
        .map(|k| {
            let sign = |bit: u32| if (k >> bit) & 1 == 1 { 1.0 } else { -1.0 };
            Vec3::new(half.x * sign(0), half.y * sign(1), half.z * sign(2))
        })
        .collect()
}

/// A drop: where it starts and how it is turned.
#[derive(Clone, Copy)]
struct Drop {
    height: f32,
    axis: Vec3,
    angle: f32,
}

/// The lowest world height of the hull's corners and the speed of the body, after the drop of a hull
/// of `points` onto a static box floor whose top is at height 0.
fn rest_after(points: &[Vec3], drop: Drop) -> Result<(f32, f32), PhysicsError> {
    let hull = Hull::new(points)?;
    let mut world = World::new(WorldConfig {
        max_bodies: 8,
        gravity: STANDARD_GRAVITY,
        max_pairs: 256,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 256,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DEFAULT,
    })?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(10.0, 0.5, 10.0),
        },
    ))?;
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, drop.height, 0.0),
        Shape3::Hull(hull),
    );
    desc.rotation = Quat::from_axis_angle(drop.axis.normalized().unwrap_or(Vec3::Y), drop.angle)
        .unwrap_or(Quat::IDENTITY);
    let handle = world.create_body(&desc)?;
    for _ in 0..STEPS {
        world.step(DT)?;
    }
    let body = world.body(handle)?;
    let (at, turn) = (body.position(), body.rotation());
    let lowest = hull
        .vertices()
        .iter()
        .map(|v| (at + turn.rotate(*v)).y)
        .fold(f32::INFINITY, f32::min);
    Ok((lowest, body.linear_velocity().length()))
}

fn assert_rests_on_the_floor(points: &[Vec3], drop: Drop, what: &str) -> Result<(), PhysicsError> {
    let (lowest, speed) = rest_after(points, drop)?;
    assert!(
        (-REST_DEPTH..=REST_DEPTH).contains(&lowest),
        "{what}: the lowest corner rests at {lowest}"
    );
    assert!(speed < 0.01, "{what}: it was still moving at {speed} m/s");
    Ok(())
}

#[test]
fn the_fence_dropped_from_five_metres_rests_on_the_floor() -> Result<(), PhysicsError> {
    // It ended 0.16 m inside the floor.
    assert_rests_on_the_floor(
        &fence(),
        Drop {
            height: 5.0,
            axis: Vec3::new(0.2, 1.0, 0.7),
            angle: 2.9,
        },
        "fence",
    )
}

#[test]
fn a_thick_slab_dropped_on_its_edge_rests_on_the_floor() -> Result<(), PhysicsError> {
    // Half sides 0.45, 0.2, 0.05: 0.178 m inside the floor.
    assert_rests_on_the_floor(
        &slab(Vec3::new(0.45, 0.2, 0.05)),
        Drop {
            height: 2.0,
            axis: Vec3::new(1.0, 1.0, 0.0),
            angle: 4.7,
        },
        "slab",
    )
}

#[test]
fn a_small_slab_dropped_from_eight_metres_rests_on_the_floor() -> Result<(), PhysicsError> {
    // Half sides 0.3, 0.1, 0.2: 0.08 m inside the floor.
    assert_rests_on_the_floor(
        &slab(Vec3::new(0.3, 0.1, 0.2)),
        Drop {
            height: 8.0,
            axis: Vec3::new(0.2, 1.0, 0.7),
            angle: 0.6,
        },
        "small slab",
    )
}

#[test]
fn a_thin_plate_dropped_from_five_metres_in_many_turns_never_rests_inside_the_floor()
-> Result<(), PhysicsError> {
    let plate = slab(Vec3::new(0.5, 0.05, 0.5));
    let mut rests = Vec::new();
    for k in 0..20 {
        for axis in [Vec3::X, Vec3::new(0.2, 1.0, 0.7)] {
            let angle = 0.15 * f32::from(u8::try_from(k + 1).unwrap_or(1));
            let drop = Drop {
                height: 5.0,
                axis,
                angle,
            };
            rests.push((angle, axis.x, rest_after(&plate, drop)?.0));
        }
    }
    let sunk: Vec<_> = rests.iter().filter(|r| r.2 < -REST_DEPTH).collect();
    assert!(sunk.is_empty(), "rested inside the floor: {sunk:?}");
    Ok(())
}
