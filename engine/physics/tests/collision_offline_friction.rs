//! Card 8-92: why friction moves the speed edge of a box hit 0.4 m off the line (1850 m/s with no
//! friction, 2450 with friction 0.5, `collision_forms_edge.rs`). Measured on 2026-11-30 in 3D
//! (release, ratio 1, restitution 1, bodies 0.9 m apart, so 0.1 m overlapped, no gravity).
//!
//! What the numbers say: the refusal is the spin bound of the struck body (card 8-66 found the
//! same head-on); the spin the first step gives it is proportional to the speed, so the edge is
//! `MAX_SPIN` over that rate; friction lowers the rate by about 22% (the torque of the friction
//! impulses opposes the torque of the off-centre normal impulses), so the edge moves up by about a
//! third; friction does nothing in a solve with no sweep after the first normal impulse, and its
//! effect is the same from friction 0.5 to 3 (not the cone). The hit and its mirror do not give
//! the same spin (the order of the contact points, card 8-91). These are observations of one scene,
//! not promises: a pin that moves is a finding to report, not a bound to loosen.

use base::math::Vec3;
use physics::core::{MAX_SPEED, MAX_SPIN, PhysicsError};
use physics::d3;

const DT: f32 = 1.0 / 60.0;
const GAP: f32 = 0.9;
const OFFSET: f32 = 0.4;
const STEPS: u32 = 30;
const PROBE_SPEED: f32 = 1000.0;

/// A box thrown at `speed` along x at an equal box (density 1, restitution 1) 0.9 m away and
/// `offset` metres off the line, in y and in z.
#[derive(Clone, Copy)]
struct Hit {
    speed: f32,
    friction: f32,
    offset: (f32, f32),
    sub_steps: u32,
    relax_iterations: u32,
}

impl Hit {
    fn new(speed: f32, friction: f32) -> Self {
        Self {
            speed,
            friction,
            offset: (OFFSET, 0.0),
            sub_steps: d3::SolverConfig::DEFAULT.sub_steps,
            relax_iterations: d3::SolverConfig::DEFAULT.relax_iterations,
        }
    }

    fn world(self) -> Result<(d3::World, [d3::BodyHandle; 2]), PhysicsError> {
        let mut world = d3::World::new(d3::WorldConfig {
            max_bodies: 4,
            gravity: Vec3::ZERO,
            max_pairs: 16,
            broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 16,
            max_joints: 0,
            speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
            solver: d3::SolverConfig {
                sub_steps: self.sub_steps,
                relax_iterations: self.relax_iterations,
                ..d3::SolverConfig::DEFAULT
            },
            sleep: d3::SleepConfig::DISABLED,
        })?;
        let shape = d3::Shape3::Box {
            half_extents: Vec3::splat(0.5),
        };
        let thrown = world.create_body(&d3::BodyDesc {
            linear_velocity: Vec3::new(self.speed, 0.0, 0.0),
            friction: self.friction,
            restitution: 1.0,
            ..d3::BodyDesc::new(d3::BodyKind::Dynamic, Vec3::ZERO, shape)
        })?;
        let struck = world.create_body(&d3::BodyDesc {
            friction: self.friction,
            restitution: 1.0,
            ..d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                Vec3::new(GAP, self.offset.0, self.offset.1),
                shape,
            )
        })?;
        Ok((world, [thrown, struck]))
    }

    /// The first refused step, if any, with the bodies the world names.
    fn refusal(self) -> Result<Option<(u32, Vec<d3::BodyHandle>)>, PhysicsError> {
        let (mut world, _) = self.world()?;
        let refused = (0..STEPS).find(|_| world.step(DT).is_err());
        Ok(refused.map(|step| (step, world.diverged_bodies().to_vec())))
    }

    /// The speed and the spin of the thrown and of the struck body after one step.
    fn after_one_step(self) -> Result<[(f32, f32); 2], PhysicsError> {
        let (mut world, handles) = self.world()?;
        world.step(DT)?;
        let read = |handle| -> Result<(f32, f32), PhysicsError> {
            let body = world.body(handle)?;
            Ok((
                body.linear_velocity().length(),
                body.angular_velocity().length(),
            ))
        };
        Ok([read(handles[0])?, read(handles[1])?])
    }

    /// The spin of the struck body after one step, per metre per second of the throw.
    fn spin_per_speed(self) -> Result<f32, PhysicsError> {
        Ok(self.after_one_step()?[1].1 / self.speed)
    }
}

#[test]
fn the_refusal_is_the_spin_bound_of_the_struck_body_with_and_without_friction()
-> Result<(), PhysicsError> {
    // (friction, a speed that steps, a speed that is refused): the edges are 1850 and 2450.
    for (friction, below, above) in [(0.0, 1800.0, 1900.0), (0.5, 2400.0, 2500.0)] {
        let [thrown, struck] = Hit::new(below, friction).after_one_step()?;
        assert!(
            struck.1 > 0.9 * MAX_SPIN,
            "friction {friction}: spin {}",
            struck.1
        );
        assert!(
            struck.1 <= MAX_SPIN,
            "friction {friction}: spin {}",
            struck.1
        );
        // The worst case measured is 21% of the linear bound.
        assert!(
            thrown.0.max(struck.0) < 0.25 * MAX_SPEED,
            "friction {friction}: linear"
        );
        assert!(
            thrown.1 < MAX_SPIN,
            "friction {friction}: the thrown body's spin"
        );
        assert!(Hit::new(below, friction).refusal()?.is_none());
        let (_, handles) = Hit::new(above, friction).world()?;
        let named = Hit::new(above, friction).refusal()?;
        assert_eq!(named, Some((0, vec![handles[1]])), "friction {friction}");
    }
    Ok(())
}

#[test]
fn the_spin_is_proportional_to_the_speed_and_friction_lowers_the_rate_by_about_a_fifth()
-> Result<(), PhysicsError> {
    let rate = |speed, friction| Hit::new(speed, friction).spin_per_speed();
    for friction in [0.0, 0.5] {
        let slow = rate(500.0, friction)?;
        let fast = rate(1500.0, friction)?;
        assert!(
            (slow / fast - 1.0).abs() < 0.03,
            "friction {friction}: {slow} and {fast}"
        );
    }
    let (frictionless, rough) = (rate(PROBE_SPEED, 0.0)?, rate(PROBE_SPEED, 0.5)?);
    assert!((1.05..1.12).contains(&frictionless), "rate {frictionless}");
    assert!(
        (0.74..0.82).contains(&(rough / frictionless)),
        "ratio {}",
        rough / frictionless
    );
    // The edge is the speed at which the rate reaches the bound; the scan found 1850 and 2450.
    assert!((MAX_SPIN / frictionless / 1850.0 - 1.0).abs() < 0.05);
    assert!((MAX_SPIN / rough / 2450.0 - 1.0).abs() < 0.05);
    Ok(())
}

#[test]
fn the_rate_falls_with_friction_up_to_about_0_4_and_then_stays_the_same() -> Result<(), PhysicsError>
{
    let rate = |friction| Hit::new(PROBE_SPEED, friction).spin_per_speed();
    let [none, tenth, fifth, two_fifths] = [0.0, 0.1, 0.2, 0.4].map(rate);
    let steps = [none?, tenth?, fifth?, two_fifths?];
    assert!(
        steps.windows(2).all(|pair| pair[1] < pair[0] - 0.02),
        "{steps:?}"
    );
    let (half, large) = (rate(0.5)?, rate(3.0)?);
    assert!((half / large - 1.0).abs() < 0.01, "{half} and {large}");
    let two_fifths = steps[3];
    assert!(
        (two_fifths / large - 1.0).abs() < 0.02,
        "{two_fifths} and {large}"
    );
    Ok(())
}

#[test]
fn friction_acts_only_in_a_sweep_after_the_first_normal_impulse() -> Result<(), PhysicsError> {
    // One sub-step and no relax pass: the only friction solve comes before the first normal
    // impulse, when the cone is zero (no normal impulse yet) and the points do not slide yet (the
    // spin comes from that impulse), so friction changes nothing at all (the same bits). Which of
    // the two matters was not separated: a cone that ignores the normal impulse also passes.
    let alone = |friction| {
        Hit {
            sub_steps: 1,
            relax_iterations: 0,
            ..Hit::new(PROBE_SPEED, friction)
        }
        .spin_per_speed()
    };
    assert_eq!(alone(0.0)?.to_bits(), alone(0.5)?.to_bits());
    assert_eq!(alone(0.0)?.to_bits(), alone(3.0)?.to_bits());
    // One relax pass is a second sweep: friction now acts, and more passes or sub-steps add
    // little (the rate stays within 3%).
    let rate = |sub_steps, relax_iterations| {
        Hit {
            sub_steps,
            relax_iterations,
            ..Hit::new(PROBE_SPEED, 0.5)
        }
        .spin_per_speed()
    };
    let one_pass = rate(1, 1)?;
    assert!(one_pass < 0.85 * alone(0.0)?, "{one_pass}");
    for (sub_steps, relax_iterations) in [(4, 1), (8, 1), (8, 4)] {
        let more = rate(sub_steps, relax_iterations)?;
        assert!(
            (more / one_pass - 1.0).abs() < 0.03,
            "{sub_steps} {relax_iterations}: {more}"
        );
    }
    Ok(())
}

#[test]
fn a_hit_and_its_mirror_give_the_struck_body_different_spins_with_no_friction()
-> Result<(), PhysicsError> {
    // Finding (consistent with card 8-91, the points of a manifold are solved in order; the order
    // was not permuted here): mirrored in y the scene is the same one reflected, yet the spin of
    // the struck body is 1.085 per m/s one way and 0.879 the other (the thrown body gets the other
    // value in the probe, not asserted); in z the first refused speed is 1850 and 1600. If a symmetric solve is made, this test must fail and be replaced by an equality.
    let rate = |offset| {
        Hit {
            offset,
            ..Hit::new(PROBE_SPEED, 0.0)
        }
        .spin_per_speed()
    };
    let (up, down) = (rate((OFFSET, 0.0))?, rate((-OFFSET, 0.0))?);
    assert!(up > 1.15 * down, "{up} and {down}");
    let refused = |z| {
        Hit {
            offset: (0.0, z),
            ..Hit::new(1700.0, 0.0)
        }
        .refusal()
    };
    assert!(refused(-OFFSET)?.is_some(), "z -0.4 at 1700 is refused");
    assert!(refused(OFFSET)?.is_none(), "z +0.4 at 1700 steps");
    Ok(())
}
