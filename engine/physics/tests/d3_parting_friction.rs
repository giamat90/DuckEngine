//! The push that parts two bodies held back to their time of impact has friction (card 9-90): the
//! slide of the point where they meet is braked as the contact solver brakes it, by at most the
//! friction of the pair times the push along the normal.

use base::math::{Vec2, Vec3};
use physics::core::{Dim, PhysicsError};
use physics::d2::D2;
use physics::d3::{
    BallJoint3, BodyDesc, BodyKind, D3, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    Joint3, JointDesc, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;

fn world() -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::ZERO,
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 1,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })
}

/// A ball of radius 0.5 with `friction` and no bounce, 1.5 m above a static floor, moving at 100
/// m/s along x and down (2.4 m a step, followed by its time of impact), with no gravity: its speed
/// along x and its spin about z after the step in which it hits.
fn ball_hitting_a_floor(friction: f32) -> Result<(f32, f32), PhysicsError> {
    let mut w = world()?;
    let mut floor = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(100.0, 0.5, 100.0),
        },
    );
    floor.friction = friction;
    w.create_body(&floor)?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 2.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(100.0, -100.0, 0.0);
    ball.friction = friction;
    ball.restitution = 0.0;
    let ball = w.create_body(&ball)?;
    w.step(DT)?;
    let body = w.body(ball)?;
    Ok((body.linear_velocity().x, body.angular_velocity().z))
}

#[test]
fn a_ball_that_hits_a_floor_with_friction_leaves_the_hit_rolling() -> Result<(), PhysicsError> {
    // Closed form of one push with friction 1 (the slide stops): the ball keeps 5/7 of its speed
    // along the floor, 71.4 m/s, and rolls, its spin times its radius that speed. The push acts
    // at the middle of the gap the search stops in, 7 mm below the ball, so it keeps 72.0 m/s and
    // rolls about that point: within 1% of the speed and 2% of the spin.
    let (along, spin) = ball_hitting_a_floor(1.0)?;
    assert!((along - 500.0 / 7.0).abs() < 0.75, "{along} m/s along x");
    assert!(
        (spin * 0.5 + along).abs() < 1.5,
        "spin {spin} rad/s at {along} m/s"
    );
    Ok(())
}

#[test]
fn a_ball_that_hits_a_floor_with_little_friction_slides_on_braked_by_the_friction_alone()
-> Result<(), PhysicsError> {
    // Friction 0.1 cannot stop the slide: the push along the floor is 0.1 times the push of 100
    // m/s that stops the fall, so the ball keeps 90 m/s along x and spins up to 50 rad/s (its moment of inertia is 0.1 of its mass).
    let (along, spin) = ball_hitting_a_floor(0.1)?;
    assert!((along - 90.0).abs() < 0.5, "{along} m/s along x");
    assert!((spin + 50.0).abs() < 1.0, "spin {spin} rad/s");
    Ok(())
}

#[test]
fn a_ball_that_hits_a_floor_without_friction_keeps_its_speed_along_it() -> Result<(), PhysicsError>
{
    let (along, spin) = ball_hitting_a_floor(0.0)?;
    assert!((along - 100.0).abs() < 1e-3, "{along} m/s along x");
    assert!(spin.abs() < 1e-3, "spin {spin} rad/s");
    Ok(())
}

#[test]
fn a_spinning_ball_held_by_a_joint_that_hits_a_floor_is_not_shoved_along_it()
-> Result<(), PhysicsError> {
    // Card 9-90, independent review: a body of a joint group is parted with its group, without a
    // turn, so a braking push could not stop a slide that comes from its spin and gave the whole
    // group speed along the floor instead (87.7 m/s here, its energy more than doubled in a probe
    // of the review). The slide of a body of a group is left to its contacts: 2.3 m/s, as before
    // the card.
    let mut w = world()?;
    let mut floor = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(100.0, 0.5, 100.0),
        },
    );
    floor.friction = 1.0;
    w.create_body(&floor)?;
    let ball = |height: f32, spin: f32| {
        let mut ball = BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(0.0, height, 0.0),
            Shape3::Sphere { radius: 0.5 },
        );
        ball.linear_velocity = Vec3::new(0.0, -120.0, 0.0);
        ball.angular_velocity = Vec3::new(0.0, 0.0, spin);
        ball.friction = 1.0;
        ball.restitution = 0.5;
        ball
    };
    let lower = w.create_body(&ball(2.0, -800.0))?;
    let upper = w.create_body(&ball(3.0, 0.0))?;
    let joint = BallJoint3::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, -0.5, 0.0));
    w.create_joint(&JointDesc::new(lower, upper, Joint3::Ball(joint)))?;
    w.step(DT)?;
    let along = w.body(lower)?.linear_velocity().x;
    assert!(along.abs() < 5.0, "{along} m/s along x");
    Ok(())
}

#[test]
fn a_fast_ball_that_hits_a_free_ball_off_its_centre_turns_both() -> Result<(), PhysicsError> {
    // Card 9-90: friction acted only against a body that cannot move, since between two moving
    // bodies braking the slide turned a row of eight boxes hit head-on at 450 m/s until one passed
    // through the next (card 9-91: the normal of the search is not the cause), so a fast ball that
    // hit a free one off its centre turned neither. Card 9-105 gave the push between moving
    // bodies its friction (undone when it would leave a body beyond the bounds): both balls turn.
    let mut w = world()?;
    let mut target = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(3.0, 0.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    target.friction = 1.0;
    let target = w.create_body(&target)?;
    let mut shot = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 0.5, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    shot.linear_velocity = Vec3::new(150.0, 0.0, 0.0);
    shot.friction = 1.0;
    let shot = w.create_body(&shot)?;
    w.step(DT)?;
    let spin =
        w.body(target)?.angular_velocity().length() + w.body(shot)?.angular_velocity().length();
    assert!(spin > 100.0, "spin {spin} rad/s");
    Ok(())
}

#[test]
fn the_slide_of_two_bodies_is_their_relative_speed_at_the_point_less_its_part_along_the_normal()
-> Result<(), PhysicsError> {
    // Card 9-90: each body's speed at the point is its own plus its spin times its arm to the
    // point. First: (1, 2, 3) + (0, 0, 4) x (1, 2, 0) = (-7, 6, 3). Second: (-1, 0.5, 2) + (2, 0,
    // 0) x (-2, 1, 0) = (-1, 0.5, 4). Relative (-6, 5.5, -1), less its part along y: (-6, 0, -1).
    let mut w = world()?;
    let mut first = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, -1.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    first.linear_velocity = Vec3::new(1.0, 2.0, 3.0);
    first.angular_velocity = Vec3::new(0.0, 0.0, 4.0);
    let first = w.create_body(&first)?;
    let mut second = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(3.0, 0.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    second.linear_velocity = Vec3::new(-1.0, 0.5, 2.0);
    second.angular_velocity = Vec3::new(2.0, 0.0, 0.0);
    let second = w.create_body(&second)?;
    let slide = D3::slide(
        w.body(first)?,
        w.body(second)?,
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    );
    assert_eq!(slide, Some(Vec3::new(-6.0, 0.0, -1.0)));
    Ok(())
}

#[test]
fn a_planar_world_has_no_slide_so_its_bodies_part_without_friction() -> Result<(), PhysicsError> {
    // Card 9-90: a dimension without a slide (2D, whose bodies are never held back to their time
    // of impact) gives none, not a slide of zero.
    let mut w = physics::d2::World::new(physics::d2::WorldConfig {
        max_bodies: 2,
        gravity: Vec2::ZERO,
        max_pairs: 4,
        broadphase_margin: physics::d2::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 4,
        max_joints: 0,
        speculative_margin: physics::d2::DEFAULT_SPECULATIVE_MARGIN,
        solver: physics::d2::SolverConfig::DEFAULT,
        sleep: physics::d2::SleepConfig::DISABLED,
    })?;
    let mut desc = physics::d2::BodyDesc::new(
        BodyKind::Dynamic,
        Vec2::ZERO,
        physics::d2::Shape2::Circle { radius: 0.5 },
    );
    desc.linear_velocity = Vec2::new(1.0, 0.0);
    let body = w.create_body(&desc)?;
    let slide = D2::slide(
        w.body(body)?,
        w.body(body)?,
        Vec2::new(0.0, 1.0),
        Vec2::new(0.0, 1.0),
    );
    assert_eq!(slide, None);
    Ok(())
}

#[test]
fn a_ball_that_falls_straight_onto_a_floor_with_friction_is_not_pushed_along_it()
-> Result<(), PhysicsError> {
    // Card 9-90: with no slide there is no way to brake it along, and the ball keeps still.
    let mut w = world()?;
    let mut floor = BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(100.0, 0.5, 100.0),
        },
    );
    floor.friction = 1.0;
    w.create_body(&floor)?;
    let mut ball = BodyDesc::new(
        BodyKind::Dynamic,
        Vec3::new(0.0, 2.0, 0.0),
        Shape3::Sphere { radius: 0.5 },
    );
    ball.linear_velocity = Vec3::new(0.0, -100.0, 0.0);
    ball.friction = 1.0;
    ball.restitution = 0.0;
    let ball = w.create_body(&ball)?;
    w.step(DT)?;
    let body = w.body(ball)?;
    let (along, spin) = (body.linear_velocity(), body.angular_velocity());
    assert!(
        along.x == 0.0 && along.z == 0.0 && spin.length() == 0.0,
        "velocity {along:?}, spin {spin:?}"
    );
    Ok(())
}
