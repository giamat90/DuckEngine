//! Card 9-128: how far a body may move in a straight line in one step before the time of impact
//! follows it. A unit box thrown at another one closes less than its own size, so no contact
//! reaches ahead of it (card 9-54); only the time of impact can stop it at the surface.

use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3;

const DT: f32 = 1.0 / 60.0;
/// The side of the unit boxes: the distance between their centres when they touch.
const SIDE: f32 = 1.0;

/// The distance between the centres of two unit boxes one step after one of them, `gap` short of
/// the other (a static one), flies at it at `speed`.
fn centres_after_one_step(speed: f32, gap: f32) -> Result<f32, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies: 2,
        gravity: Vec3::ZERO,
        max_pairs: 4,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 4,
        max_joints: 0,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver: d3::SolverConfig::DEFAULT,
        sleep: d3::SleepConfig::DISABLED,
    })?;
    let unit = d3::Shape3::Box {
        half_extents: Vec3::splat(0.5),
    };
    world.create_body(&d3::BodyDesc::new(d3::BodyKind::Static, Vec3::ZERO, unit))?;
    let flying = world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(speed, 0.0, 0.0),
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(-(SIDE + gap), 0.0, 0.0),
            unit,
        )
    })?;
    world.step(DT)?;
    Ok(-world.body(flying)?.position().x)
}

#[test]
fn a_box_that_moves_over_half_a_metre_in_a_step_is_stopped_at_the_box_it_flies_at()
-> Result<(), PhysicsError> {
    // 36 m/s is 0.6 m a step: without the time of impact the box ends 0.3 m inside the other.
    let centres = centres_after_one_step(36.0, 0.3)?;
    assert!(centres > SIDE - d3::DEFAULT_SPECULATIVE_MARGIN, "{centres}");
    Ok(())
}

#[test]
fn a_box_that_moves_under_half_a_metre_in_a_step_is_left_to_its_contacts()
-> Result<(), PhysicsError> {
    // An observation of the limit, not a promise: 27 m/s is 0.45 m a step, nothing reaches ahead
    // of it, and it ends the step 0.25 m inside the other box.
    let centres = centres_after_one_step(27.0, 0.2)?;
    assert!((0.74..0.76).contains(&centres), "{centres}");
    Ok(())
}
