//! Card 9-105: friction in the push of the time of impact between two bodies that both move (card
//! 9-90 gave it only to a pair with a body that cannot move), and the push undone when it would
//! leave either body beyond the bounds of motion.
//!
//! Two balls in free space, no gravity: a heavy one thrown along x at a light one at rest, the
//! light one `offset` metres off the line of centres. Before the card the push of the time of
//! impact parted the two along the normal only, so two balls left with no spin; with friction the
//! brake stops part of the slide at the point of contact, and the balls turn.

use base::math::Vec3;
use physics::core::{MAX_GIVEN_SPIN, MAX_SPIN, PhysicsError};
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN, Shape3,
    SleepConfig, SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;
const RADIUS: f32 = 0.5;
/// A scale for the tolerance of the conservation test: the angular momentum of the thrown ball about
/// the hit ball's centre in `scene(1.0, 100.0, 0.5, _)` (mass 0.5236 kg, 100 m/s, 0.5 m). The total
/// about the origin is about zero there, so the pair must keep it to a thousandth of this scale.
const ORBITAL: f32 = 26.18;

/// The two balls after the steps: the thrown one and the one it hit.
struct Hit {
    world: World,
    thrown: BodyHandle,
    struck: BodyHandle,
}

fn ball(position: Vec3, velocity: Vec3, density: f32, friction: f32) -> BodyDesc {
    BodyDesc {
        linear_velocity: velocity,
        density,
        friction,
        restitution: 0.0,
        ..BodyDesc::new(
            BodyKind::Dynamic,
            position,
            Shape3::Sphere { radius: RADIUS },
        )
    }
}

/// A ball of density `ratio` thrown at `speed` along x at a ball of density 1 at rest, its centre
/// `offset` metres off the line of centres, 0.9 m ahead (the balls overlap by 0.1 m at the
/// start unless `offset` is large).
fn scene(ratio: f32, speed: f32, offset: f32, friction: f32) -> Result<Hit, PhysicsError> {
    let mut world = World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::ZERO,
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })?;
    let thrown = world.create_body(&ball(
        Vec3::new(-3.0, 0.0, 0.0),
        Vec3::new(speed, 0.0, 0.0),
        ratio,
        friction,
    ))?;
    let struck = world.create_body(&ball(
        Vec3::new(0.0, offset, 0.0),
        Vec3::ZERO,
        1.0,
        friction,
    ))?;
    Ok(Hit {
        world,
        thrown,
        struck,
    })
}

impl Hit {
    fn run(&mut self, steps: u32) -> Result<(), PhysicsError> {
        (0..steps).try_for_each(|_| self.world.step(DT))
    }

    fn spin(&self, handle: BodyHandle) -> Result<f32, PhysicsError> {
        Ok(self.world.body(handle)?.angular_velocity().z)
    }

    /// The angular momentum about the origin along z: the orbital part of each ball and its spin.
    fn momentum(&self) -> Result<f32, PhysicsError> {
        let mut sum = 0.0;
        for handle in [self.thrown, self.struck] {
            let body = self.world.body(handle)?;
            let (position, velocity) = (body.position(), body.linear_velocity());
            let mass = body.mass();
            let inertia = 0.4 * mass * RADIUS * RADIUS;
            sum += mass * (position.x * velocity.y - position.y * velocity.x)
                + inertia * body.angular_velocity().z;
        }
        Ok(sum)
    }
}

#[test]
fn a_fast_hit_between_two_moving_balls_turns_both_through_the_friction_of_the_push()
-> Result<(), PhysicsError> {
    // Equal balls, 100 m/s, the hit ball 0.5 m off the line of centres: the time of impact acts
    // (it follows every body from 30 m/s). The contact point is off the line of the speed, so the
    // balls slide past each other there and the friction of the push turns them: the two
    // turn the same way (equal and opposite impulses at opposite arms).
    let mut hit = scene(1.0, 100.0, 0.5, 0.5)?;
    hit.run(8)?;
    let (thrown, struck) = (hit.spin(hit.thrown)?, hit.spin(hit.struck)?);
    assert!(thrown.abs() > 1.0, "the thrown ball spins: {thrown}");
    assert!(struck.abs() > 1.0, "the hit ball spins: {struck}");
    assert!(
        thrown * struck > 0.0,
        "both turn the same way: {thrown} {struck}"
    );
    Ok(())
}

#[test]
fn the_friction_of_the_push_keeps_the_angular_momentum_of_the_pair() -> Result<(), PhysicsError> {
    let mut hit = scene(1.0, 100.0, 0.5, 0.5)?;
    let before = hit.momentum()?;
    hit.run(8)?;
    let after = hit.momentum()?;
    assert!(
        (after - before).abs() <= 1.0e-3 * ORBITAL,
        "before {before}, after {after}"
    );
    Ok(())
}

#[test]
fn a_hit_with_no_friction_leaves_the_balls_with_no_spin() -> Result<(), PhysicsError> {
    let mut hit = scene(1.0, 100.0, 0.5, 0.0)?;
    hit.run(8)?;
    assert!(hit.spin(hit.thrown)?.abs() < 1.0e-3);
    assert!(hit.spin(hit.struck)?.abs() < 1.0e-3);
    Ok(())
}

#[test]
fn a_heavy_ball_off_centre_at_2400_m_s_steps_and_the_light_one_stays_within_the_spin_bound()
-> Result<(), PhysicsError> {
    // Ratio 1000, 0.65 m off centre: the slide is 1537 m/s and the brake of the whole slide would
    // give the light ball about 2150 rad/s, above the bound of 2000; the push is undone then, so
    // the step is not refused and no body is beyond the bounds.
    let mut hit = scene(1000.0, 2400.0, 0.65, 0.5)?;
    hit.run(8)?;
    for handle in [hit.thrown, hit.struck] {
        let body = hit.world.body(handle)?;
        assert!(body.angular_velocity().length() <= MAX_SPIN);
    }
    Ok(())
}

/// The cells of the sweep of card 9-100: offsets 0.1 to 0.7 m and speeds 2000 to 2500 m/s.
fn sweep() -> impl Iterator<Item = (f32, f32)> {
    (0..9_u8).flat_map(|offset| {
        (0..11_u8).map(move |speed| {
            (
                0.1 + 0.075 * f32::from(offset),
                2000.0 + 50.0 * f32::from(speed),
            )
        })
    })
}

#[test]
fn no_cell_of_the_sweep_of_offsets_and_speeds_is_refused_at_ratio_1000_or_10()
-> Result<(), PhysicsError> {
    for ratio in [1000.0, 10.0] {
        for (offset, speed) in sweep() {
            scene(ratio, speed, offset, 0.5)?.run(4)?;
        }
    }
    Ok(())
}

/// A ball of density `density` thrown at a static floor: `along` m/s across it and `down` m/s into
/// it, starting 0.6 m above (the ball overlaps nothing at the start), friction 0.5.
fn floor_hit(density: f32, along: f32, down: f32) -> Result<(World, BodyHandle), PhysicsError> {
    let mut world = World::new(WorldConfig {
        max_bodies: 4,
        gravity: Vec3::ZERO,
        max_pairs: 16,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 16,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })?;
    world.create_body(&BodyDesc {
        friction: 0.5,
        ..BodyDesc::new(
            BodyKind::Static,
            Vec3::new(0.0, -1.0, 0.0),
            Shape3::Box {
                half_extents: Vec3::new(50.0, 1.0, 50.0),
            },
        )
    })?;
    let ball = world.create_body(&BodyDesc {
        linear_velocity: Vec3::new(along, -down, 0.0),
        density,
        friction: 0.5,
        restitution: 0.0,
        ..BodyDesc::new(
            BodyKind::Dynamic,
            Vec3::new(0.0, RADIUS + 0.1, 0.0),
            Shape3::Sphere { radius: RADIUS },
        )
    })?;
    Ok((world, ball))
}

#[test]
fn a_ball_hitting_a_floor_fast_and_sideways_is_not_refused_and_leaves_turning_as_fast_as_it_may_be_given()
-> Result<(), PhysicsError> {
    // Card 9-114 (1): a floor is a pair too, so the undo of card 9-105 applies to it. At 2400 m/s
    // down and across the brake of the whole slide would give the ball more spin than the bound
    // and the step diverged without the undo (the three densities below). Card 9-120: the brake
    // that fits is kept, the most that leaves the ball within the spin a body may be given (1000
    // rad/s), instead of none; measured 1000 rad/s in every cell, and 2203 m/s across for 2400 (2803 for 3000).
    let cells = [0.001_f32, 1.0, 100.0]
        .into_iter()
        .flat_map(|density| [(density, 2400.0, 2400.0), (density, 3000.0, 1000.0)]);
    for (density, along, down) in cells {
        let (mut world, ball) = floor_hit(density, along, down)?;
        for _ in 0..4 {
            world.step(DT)?;
        }
        let body = world.body(ball)?;
        let spin = body.angular_velocity().length();
        assert!(
            spin > 0.99 * MAX_GIVEN_SPIN && spin <= MAX_GIVEN_SPIN,
            "{density}, {along} {down}: spin {spin}"
        );
        assert!(
            body.linear_velocity().x < 0.95 * along,
            "{density}, {along} {down}: across {}",
            body.linear_velocity().x
        );
        assert!(
            body.position().y >= RADIUS - 0.05,
            "{density}, {along} {down}: sunk"
        );
    }
    Ok(())
}

#[test]
fn a_ball_hitting_a_floor_at_1500_m_s_sideways_is_braked_and_turns() -> Result<(), PhysicsError> {
    // Card 9-90 still holds below the bound: the brake of the push turns the ball.
    let (mut world, ball) = floor_hit(1.0, 1500.0, 200.0)?;
    for _ in 0..4 {
        world.step(DT)?;
    }
    let spin = world.body(ball)?.angular_velocity().length();
    assert!(spin > 100.0 && spin <= MAX_SPIN, "spin {spin}");
    Ok(())
}
