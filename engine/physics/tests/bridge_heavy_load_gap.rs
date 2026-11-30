//! Card 8-65: why a bridge of ten planks under a heavy load has twice the joint gap with
//! `SolverConfig::STIFF_CONTACTS` as with the default (0.43 m against 0.20 m,
//! `stiff_preset_shapes_joints.rs`). Measured on 2026-11-30, Windows x86-64, 3D, release and dev
//! profiles: planks of 1 m between two static posts at the same height, hinged at both ends and
//! to each other, a unit box `load` times as dense as the planks that starts resting on the middle
//! plank (its bottom face touches the plank), 300 steps of 1/60 s. The gap is the largest distance
//! between the two anchors of any joint over the run; the sag is the lowest height (not the fall)
//! of the middle plank, which starts at 5.4.
//!
//! What the numbers say: with the preset the contacts are stiffer (120 Hz) while the joints keep
//! the default 60 Hz, and from seven planks on the largest joint gap is 1.7 to 2.2 times the
//! default's; with the joints at 90 or 120 Hz it is no worse than the default. The reading that
//! the load falls with the plank until the chain catches it (at about 5 m/s), pulls it into a V
//! and that the joints open by the extra length of the V is an inference from the traces, not
//! from the solver equations. These are observations of one scene, not promises: a pin
//! that moves is a finding to report, not a bound to loosen.

use base::math::Vec3;
use physics::core::{PhysicsError, SolverConfig};
use physics::d3;

const DT: f32 = 1.0 / 60.0;
const STEPS: u32 = 300;
const DEFAULT: SolverConfig = SolverConfig::DEFAULT;
const STIFF: SolverConfig = SolverConfig::STIFF_CONTACTS;

/// The gap and the sag of one run.
struct Seen {
    gap: f32,
    sag: f32,
}

#[derive(Clone, Copy)]
struct Bridge {
    solver: SolverConfig,
    planks: u8,
    load: f32,
    ball: bool,
}

impl Bridge {
    fn new(solver: SolverConfig, planks: u8, load: f32) -> Self {
        Self {
            solver,
            planks,
            load,
            ball: false,
        }
    }

    fn joint(self, anchor_a: Vec3, anchor_b: Vec3) -> d3::Joint3 {
        if self.ball {
            d3::Joint3::Ball(d3::BallJoint3::new(anchor_a, anchor_b))
        } else {
            d3::Joint3::Hinge(d3::HingeJoint3::new(anchor_a, anchor_b, Vec3::Z, Vec3::Z))
        }
    }

    fn run(self) -> Result<Seen, PhysicsError> {
        let mut world = d3::World::new(d3::WorldConfig {
            max_bodies: 64,
            gravity: d3::STANDARD_GRAVITY,
            max_pairs: 512,
            broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 512,
            max_joints: 64,
            speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
            solver: self.solver,
            sleep: d3::SleepConfig::DISABLED,
        })?;
        world.create_body(&d3::BodyDesc::new(
            d3::BodyKind::Static,
            Vec3::new(0.0, -0.5, 0.0),
            d3::Shape3::Box {
                half_extents: Vec3::new(200.0, 0.5, 200.0),
            },
        ))?;
        let (links, middle) = self.build(&mut world)?;
        let (mut gap, mut sag) = (0.0_f32, f32::MAX);
        for _ in 0..STEPS {
            world.step(DT)?;
            gap = gap.max(worst_gap(&world, &links)?);
            sag = sag.min(world.body(middle)?.position().y);
        }
        Ok(Seen { gap, sag })
    }

    /// Posts, planks, joints and the load; the joints as links and the middle plank.
    fn build(self, world: &mut d3::World) -> Result<(Vec<Link>, d3::BodyHandle), PhysicsError> {
        let post = |x: f32| {
            d3::BodyDesc::new(
                d3::BodyKind::Static,
                Vec3::new(x, 5.0, 0.0),
                d3::Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            )
        };
        let left = world.create_body(&post(-0.5))?;
        let right = world.create_body(&post(f32::from(self.planks) + 0.5))?;
        let (mut previous, mut anchor_a) = (left, Vec3::new(0.5, 0.4, 0.0));
        let (mut links, mut planks) = (Vec::new(), Vec::new());
        for index in 0..self.planks {
            let plank = world.create_body(&d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                Vec3::new(0.5 + f32::from(index), 5.4, 0.0),
                d3::Shape3::Box {
                    half_extents: Vec3::new(0.5, 0.1, 0.5),
                },
            ))?;
            let anchor_b = Vec3::new(-0.5, 0.0, 0.0);
            let desc = d3::JointDesc::new(previous, plank, self.joint(anchor_a, anchor_b));
            world.create_joint(&desc)?;
            links.push((previous, anchor_a, plank, anchor_b));
            (previous, anchor_a) = (plank, Vec3::new(0.5, 0.0, 0.0));
            planks.push(plank);
        }
        // `planks` is at least 1 in every test, so the fallback to the left post is not reached.
        let middle = planks
            .get(usize::from(self.planks / 2))
            .copied()
            .unwrap_or(left);
        let anchor_b = Vec3::new(-0.5, 0.4, 0.0);
        let desc = d3::JointDesc::new(previous, right, self.joint(anchor_a, anchor_b));
        world.create_joint(&desc)?;
        links.push((previous, anchor_a, right, anchor_b));
        world.create_body(&d3::BodyDesc {
            density: self.load,
            ..d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                Vec3::new(0.5 + f32::from(self.planks / 2), 6.0, 0.0),
                d3::Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            )
        })?;
        Ok((links, middle))
    }
}

type Link = (d3::BodyHandle, Vec3, d3::BodyHandle, Vec3);

fn anchor_gap(world: &d3::World, (a, anchor_a, b, anchor_b): Link) -> Result<f32, PhysicsError> {
    let (first, second) = (world.body(a)?, world.body(b)?);
    let at_a = first.position() + first.rotation().rotate(anchor_a);
    let at_b = second.position() + second.rotation().rotate(anchor_b);
    Ok((at_a - at_b).length())
}

/// The largest gap of any of the joints.
fn worst_gap(world: &d3::World, links: &[Link]) -> Result<f32, PhysicsError> {
    links.iter().try_fold(0.0_f32, |worst, &link| {
        anchor_gap(world, link).map(|gap| worst.max(gap))
    })
}

fn with_joints(solver: SolverConfig, hertz: f32) -> SolverConfig {
    SolverConfig {
        joint_hertz: hertz,
        ..solver
    }
}

#[test]
fn ten_planks_under_a_load_of_100_stretch_twice_as_far_with_the_preset_as_with_the_default()
-> Result<(), PhysicsError> {
    let default = Bridge::new(DEFAULT, 10, 100.0).run()?;
    let stiff = Bridge::new(STIFF, 10, 100.0).run()?;
    assert!(
        (0.15..0.3).contains(&default.gap),
        "default gap {}",
        default.gap
    );
    assert!(
        (0.35..0.55).contains(&stiff.gap),
        "preset gap {}",
        stiff.gap
    );
    assert!(
        stiff.gap > 1.7 * default.gap,
        "{} against {}",
        default.gap,
        stiff.gap
    );
    assert!(default.sag > 3.0, "default sag {}", default.sag);
    assert!(stiff.sag < 2.7, "preset sag {}", stiff.sag);
    Ok(())
}

#[test]
fn the_preset_stretches_a_bridge_of_six_planks_or_fewer_less_and_one_of_seven_or_more_further()
-> Result<(), PhysicsError> {
    let both = |planks| -> Result<(f32, f32), PhysicsError> {
        Ok((
            Bridge::new(DEFAULT, planks, 100.0).run()?.gap,
            Bridge::new(STIFF, planks, 100.0).run()?.gap,
        ))
    };
    for planks in [4, 6] {
        let (default, stiff) = both(planks)?;
        assert!(stiff < 0.8 * default, "{planks}: {default} {stiff}");
    }
    for planks in [7, 10, 14] {
        let (default, stiff) = both(planks)?;
        assert!(stiff > 1.4 * default, "{planks}: {default} {stiff}");
    }
    Ok(())
}

#[test]
fn ball_joints_do_the_same_as_hinges() -> Result<(), PhysicsError> {
    let ball = |solver| {
        Bridge {
            ball: true,
            ..Bridge::new(solver, 10, 100.0)
        }
        .run()
    };
    let (default, stiff) = (ball(DEFAULT)?, ball(STIFF)?);
    assert!(
        default.gap < 0.3 && stiff.gap > 0.35,
        "{} {}",
        default.gap,
        stiff.gap
    );
    Ok(())
}

#[test]
fn the_preset_is_better_under_a_load_of_30_and_much_worse_under_300() -> Result<(), PhysicsError> {
    let both = |load| -> Result<(f32, f32), PhysicsError> {
        Ok((
            Bridge::new(DEFAULT, 10, load).run()?.gap,
            Bridge::new(STIFF, 10, load).run()?.gap,
        ))
    };
    let (default, stiff) = both(30.0)?;
    assert!(stiff < 0.7 * default, "30: {default} {stiff}");
    let (default, stiff) = both(300.0)?;
    assert!(stiff > 2.0 * default, "300: {default} {stiff}");
    Ok(())
}

#[test]
fn the_joint_stiffness_of_the_preset_is_the_lever_and_90_or_120_hertz_remove_the_extra_stretch()
-> Result<(), PhysicsError> {
    let at = |hertz| Bridge::new(with_joints(STIFF, hertz), 10, 100.0).run();
    let (soft, sixty, ninety, stiff) = (at(30.0)?, at(60.0)?, at(90.0)?, at(120.0)?);
    assert!(soft.gap > 0.7, "30 Hz: {}", soft.gap);
    assert!(
        ninety.gap < 0.6 * sixty.gap,
        "90 Hz: {} against {}",
        ninety.gap,
        sixty.gap
    );
    assert!(stiff.gap < 0.15, "120 Hz: {}", stiff.gap);
    assert!(stiff.sag > 3.3, "120 Hz sag {}", stiff.sag);
    // The contact stiffness is the other half: the preset with contacts at 30 Hz is as good as
    // the default.
    let contacts = SolverConfig {
        contact_hertz: DEFAULT.contact_hertz,
        ..STIFF
    };
    assert!(Bridge::new(contacts, 10, 100.0).run()?.gap < 0.25);
    Ok(())
}

#[test]
fn at_four_sub_steps_the_joint_stiffness_is_capped_so_raising_it_changes_nothing()
-> Result<(), PhysicsError> {
    // The cap is a quarter of the sub-step rate: 60 Hz at 4 sub-steps of 60 Hz steps.
    let plain = Bridge::new(DEFAULT, 10, 100.0).run()?;
    let raised = Bridge::new(with_joints(DEFAULT, 120.0), 10, 100.0).run()?;
    assert_eq!(plain.gap.to_bits(), raised.gap.to_bits());
    assert_eq!(plain.sag.to_bits(), raised.sag.to_bits());
    Ok(())
}
