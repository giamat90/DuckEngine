//! A thin body that turns as it hits a fixed body is parted by the push of the time of impact as
//! a rigid edge hit at the pose where they touch would part it (card 9-92).

use base::dmath::{atan2, sin_cos};
use base::math::{Quat, Vec3};
use physics::core::PhysicsError;
use physics::d3::{
    BodyDesc, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, Shape3, SleepConfig,
    SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;

/// The speed up and the spin about x a plate leaves a hit with.
type Leaving = (f32, f32);
const HALF: Vec3 = Vec3::new(1.0, 0.02, 1.0);

fn world(gravity: f32) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::new(0.0, gravity, 0.0),
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })
}

/// The lowest point of the plate turned by `angle` about x, below its middle, and its arm along z.
fn lowest(angle: f32) -> (f32, f32) {
    let (sin, cos) = sin_cos(angle);
    [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)]
        .into_iter()
        .map(|(sy, sz)| {
            let y = sy * HALF.y * cos - sz * HALF.z * sin;
            (-y, sy * HALF.y * sin + sz * HALF.z * cos)
        })
        .fold((f32::MIN, 0.0), |best, corner| {
            if corner.0 > best.0 { corner } else { best }
        })
}

/// The speed up and the spin about x after a rigid hit with no bounce and no friction of the plate
/// (middle at `height`, turned by `angle`, moving at `down` along y and spinning at `spin` about x)
/// on a floor whose top is at 0, at the pose where its lowest edge first touches it.
fn edge_hit(height: f32, angle: f32, down: f32, spin: f32, gravity: f32) -> Option<(f32, f32)> {
    // The engine moves a body through a step at the speed it ends the step with.
    let down = down + gravity * DT;
    let below = |t: f32| height + down * t - lowest(angle + spin * t).0;
    // The first touch within two steps: the first of 400 samples at or below the floor, then
    // halving between it and the sample before.
    let first = (1..=400_u16).find(|&n| below(2.0 * DT * f32::from(n) / 400.0) <= 0.0)?;
    let (mut low, mut high) = (
        2.0 * DT * f32::from(first - 1) / 400.0,
        2.0 * DT * f32::from(first) / 400.0,
    );
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if below(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let arm = lowest(angle + spin * high).1;
    let inertia_per_mass = (HALF.y * HALF.y + HALF.z * HALF.z) / 3.0;
    let closing = down - spin * arm;
    let push = -closing / (1.0 + arm * arm / inertia_per_mass);
    Some((down + push, spin - arm * push / inertia_per_mass))
}

/// Drops the plate (turned by `angle`, spinning at `spin`, falling at `down`) from 1 m onto a
/// static slab 2 cm thick with no friction and no bounce: in the step it hits, the engine's speed up
/// and spin after the step, and the closed form of [`edge_hit`] from the state the step began with.
fn plate_hit(
    (angle, spin, down): (f32, f32, f32),
    (height, gravity): (f32, f32),
) -> Result<(Leaving, Leaving), PhysicsError> {
    let mut w = world(gravity)?;
    let mut slab = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.01, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(20.0, 0.01, 20.0),
        },
    );
    slab.friction = 0.0;
    slab.restitution = 0.0;
    w.create_body(&slab)?;
    let mut plate = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, height, 0.0),
        Shape3::Box { half_extents: HALF },
    );
    plate.rotation =
        Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), angle).unwrap_or(Quat::IDENTITY);
    plate.angular_velocity = Vec3::new(spin, 0.0, 0.0);
    plate.linear_velocity = Vec3::new(0.0, down, 0.0);
    plate.friction = 0.0;
    plate.restitution = 0.0;
    let plate = w.create_body(&plate)?;
    for _ in 0..120 {
        let body = w.body(plate)?;
        let rotation = body.rotation();
        let before = (
            body.position().y,
            2.0 * atan2(rotation.x, rotation.w),
            body.linear_velocity().y,
            body.angular_velocity().x,
        );
        w.step(DT)?;
        let after = w.body(plate)?;
        if after.linear_velocity().y > before.2 + 1e-3 {
            let expected = edge_hit(before.0, before.1, before.2, before.3, gravity)
                .unwrap_or((f32::NAN, f32::NAN));
            return Ok((
                (after.linear_velocity().y, after.angular_velocity().x),
                expected,
            ));
        }
    }
    Ok(((f32::NAN, f32::NAN), (f32::NAN, f32::NAN)))
}

#[test]
fn a_tumbling_plate_that_lands_on_a_thin_slab_leaves_it_as_a_rigid_edge_hit_where_it_touches()
-> Result<(), PhysicsError> {
    // Card 9-92: the plate is followed for its turn (card 9-74) and held up to 90% of the margin
    // above the slab; parted there, it left the slab at 1.431 m/s (15 rad/s, 1.5 m) where a rigid
    // edge hit at the pose where it touches gives 0.670, and at 3.799 and 2.500 (25 rad/s, 1.5 and
    // 2 m) for 2.621 and 1.035. Parted where it touches, at the points of the touching edge, it
    // keeps within 0.1 m/s of the closed form (0.687, 2.676, 1.105 measured). The closed form
    // moves the plate through a step at the speed it ends the step with, as the engine does.
    for (spin, height) in [
        (15.0, 1.3),
        (15.0, 1.5),
        (15.0, 2.0),
        (25.0, 1.3),
        (25.0, 1.5),
        (25.0, 2.0),
        (30.0, 1.5),
    ] {
        let ((up, turn), (want_up, want_turn)) = plate_hit((0.0, spin, 0.0), (height, -9.80665))?;
        assert!(
            (up - want_up).abs() < 0.1 && (turn - want_turn).abs() < 0.2,
            "{spin} rad/s from {height} m: up {up} spin {turn}, closed form {want_up} and {want_turn}"
        );
    }
    Ok(())
}
