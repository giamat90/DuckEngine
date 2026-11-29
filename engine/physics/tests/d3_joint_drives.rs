//! Card 8-20: the hinge motor and the spring of the distance joint in 3D. The expected values come
//! from the physics: a motor that reaches its speed and no more, a torque-limited spin-up that is
//! proportional to the torque, a spring that oscillates at its frequency whatever the mass, one that
//! settles at the stretch gravity gives it, and one that is stopped by its limits.

use base::dmath::atan2;
use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3::{
    AngleLimits, BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN,
    DEFAULT_SPECULATIVE_MARGIN, DistanceJoint3, HingeJoint3, Joint3, JointDesc, LengthLimits,
    Motor, STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, Spring, World, WorldConfig,
};

/// The fixed step of every scene: 60 Hz.
const DT: f32 = 1.0 / 60.0;

fn world(gravity: Vec3) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 16,
        gravity,
        max_pairs: 64,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 8,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver: SolverConfig::DEFAULT,
        sleep: SleepConfig::DISABLED,
    })
}

fn pin(world: &mut World, at: Vec3) -> Result<BodyHandle, PhysicsError> {
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        at,
        Shape3::Sphere { radius: 0.05 },
    ))
}

fn ball(world: &mut World, at: Vec3, radius: f32) -> Result<BodyHandle, PhysicsError> {
    world.create_body(&BodyDesc::new(
        BodyKind::Dynamic,
        at,
        Shape3::Sphere { radius },
    ))
}

fn join(
    world: &mut World,
    first: BodyHandle,
    second: BodyHandle,
    shape: Joint3,
) -> Result<(), PhysicsError> {
    world
        .create_joint(&JointDesc::new(first, second, shape))
        .map(|_| ())
}

fn spin_about_z(world: &World, body: BodyHandle) -> Result<f32, PhysicsError> {
    Ok(world.body(body)?.angular_velocity().z)
}

/// A wheel on a pin at the origin that turns about z, with `motor`.
fn motorised_wheel(world: &mut World, motor: Motor) -> Result<BodyHandle, PhysicsError> {
    let axle = pin(world, Vec3::ZERO)?;
    let wheel = ball(world, Vec3::ZERO, 0.5)?;
    let hinge = HingeJoint3 {
        motor: Some(motor),
        ..HingeJoint3::new(Vec3::ZERO, Vec3::ZERO, Vec3::Z, Vec3::Z)
    };
    join(world, axle, wheel, Joint3::Hinge(hinge))?;
    Ok(wheel)
}

#[test]
fn a_motor_with_enough_torque_brings_the_wheel_to_its_speed_and_holds_it()
-> Result<(), PhysicsError> {
    for target in [2.0_f32, -3.0] {
        let mut w = world(Vec3::ZERO)?;
        let wheel = motorised_wheel(
            &mut w,
            Motor {
                max_torque: 1000.0,
                speed: target,
            },
        )?;
        for _ in 0..120 {
            w.step(DT)?;
        }
        let spin = spin_about_z(&w, wheel)?;
        assert!(
            (spin - target).abs() < 0.02 * target.abs(),
            "target {target}, spin {spin}"
        );
    }
    Ok(())
}

#[test]
fn a_motor_without_enough_torque_spins_the_wheel_up_in_proportion_to_the_torque()
-> Result<(), PhysicsError> {
    let spin_after = |torque: f32| -> Result<f32, PhysicsError> {
        let mut w = world(Vec3::ZERO)?;
        let wheel = motorised_wheel(
            &mut w,
            Motor {
                max_torque: torque,
                speed: 1000.0,
            },
        )?;
        for _ in 0..30 {
            w.step(DT)?;
        }
        spin_about_z(&w, wheel)
    };
    let (one, two) = (spin_after(0.2)?, spin_after(0.4)?);
    // Angular speed = torque x time / inertia: twice the torque, twice the speed; and the speed
    // is the torque-limited one, far below the target of 1,000.
    assert!(one > 0.0 && one < 10.0, "spin {one}");
    assert!(
        (two / one - 2.0).abs() < 0.02,
        "spin {one} for the torque, {two} for twice the torque"
    );
    Ok(())
}

#[test]
fn a_motor_with_no_torque_does_nothing() -> Result<(), PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let wheel = motorised_wheel(
        &mut w,
        Motor {
            max_torque: 0.0,
            speed: 5.0,
        },
    )?;
    for _ in 0..60 {
        w.step(DT)?;
    }
    assert!(spin_about_z(&w, wheel)?.abs() < 1e-4);
    Ok(())
}

#[test]
fn the_limits_win_over_a_motor_that_pushes_into_them() -> Result<(), PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let axle = pin(&mut w, Vec3::ZERO)?;
    let wheel = ball(&mut w, Vec3::ZERO, 0.5)?;
    let hinge = HingeJoint3 {
        limits: Some(AngleLimits {
            lower: -0.5,
            upper: 0.5,
        }),
        motor: Some(Motor {
            max_torque: 1000.0,
            speed: 2.0,
        }),
        ..HingeJoint3::new(Vec3::ZERO, Vec3::ZERO, Vec3::Z, Vec3::Z)
    };
    join(&mut w, axle, wheel, Joint3::Hinge(hinge))?;
    let mut widest = 0.0_f32;
    for _ in 0..240 {
        w.step(DT)?;
        let turned = w.body(wheel)?.rotation().rotate(Vec3::X);
        widest = widest.max(atan2(turned.y, turned.x));
    }
    assert!(widest > 0.45, "the motor never reached the limit: {widest}");
    assert!(
        widest < 0.53,
        "the wheel went {widest} rad, past the limit of 0.5"
    );
    // At the limit the wheel is at rest: the motor and the limit balance.
    assert!(spin_about_z(&w, wheel)?.abs() < 0.2);
    Ok(())
}

#[test]
fn a_motor_swings_a_door_about_its_hinge_and_keeps_the_hinge_together() -> Result<(), PhysicsError>
{
    let mut w = world(Vec3::ZERO)?;
    let frame = pin(&mut w, Vec3::ZERO)?;
    // A body 1 m from the hinge point, held to it at its own minus x side.
    let door = ball(&mut w, Vec3::new(1.0, 0.0, 0.0), 0.2)?;
    let hinge = HingeJoint3 {
        motor: Some(Motor {
            max_torque: 1000.0,
            speed: 1.5,
        }),
        ..HingeJoint3::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), Vec3::Z, Vec3::Z)
    };
    join(&mut w, frame, door, Joint3::Hinge(hinge))?;
    let mut apart = 0.0_f32;
    for _ in 0..90 {
        w.step(DT)?;
        let at = w.body(door)?.position();
        apart = apart.max((at.length() - 1.0).abs());
    }
    let spin = spin_about_z(&w, door)?;
    assert!(
        (spin - 1.5).abs() < 0.03,
        "the door turns at {spin}, not 1.5"
    );
    assert!(apart < 0.02, "the hinge came apart by {apart} m");
    Ok(())
}

#[test]
fn a_motor_at_speed_zero_holds_an_arm_against_gravity() -> Result<(), PhysicsError> {
    let mut w = world(STANDARD_GRAVITY)?;
    let frame = pin(&mut w, Vec3::ZERO)?;
    let arm = ball(&mut w, Vec3::new(1.0, 0.0, 0.0), 0.1)?;
    let hinge = HingeJoint3 {
        motor: Some(Motor {
            max_torque: 1000.0,
            speed: 0.0,
        }),
        ..HingeJoint3::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), Vec3::Z, Vec3::Z)
    };
    join(&mut w, frame, arm, Joint3::Hinge(hinge))?;
    for _ in 0..120 {
        w.step(DT)?;
    }
    // Free, the arm would have swung down 90 degrees in half a second; held it has drooped little.
    let at = w.body(arm)?.position();
    assert!(at.y > -0.1, "the arm fell to y = {}", at.y);
    // A motor with torque too small for the weight lets it fall.
    let mut weak = world(STANDARD_GRAVITY)?;
    let frame = pin(&mut weak, Vec3::ZERO)?;
    let arm = ball(&mut weak, Vec3::new(1.0, 0.0, 0.0), 0.1)?;
    let hinge = HingeJoint3 {
        motor: Some(Motor {
            max_torque: 0.001,
            speed: 0.0,
        }),
        ..HingeJoint3::new(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), Vec3::Z, Vec3::Z)
    };
    join(&mut weak, frame, arm, Joint3::Hinge(hinge))?;
    for _ in 0..120 {
        weak.step(DT)?;
    }
    assert!(weak.body(arm)?.position().y < -0.5);
    Ok(())
}

/// A bob 2.5 m from a pin on the x axis, on a spring of rest length 2.
fn springy_bob(
    world: &mut World,
    mass_radius: f32,
    spring: Spring,
    limits: Option<LengthLimits>,
) -> Result<BodyHandle, PhysicsError> {
    let anchor = pin(world, Vec3::ZERO)?;
    let bob = ball(world, Vec3::new(2.5, 0.0, 0.0), mass_radius)?;
    let rod = DistanceJoint3 {
        spring: Some(spring),
        limits,
        ..DistanceJoint3::new(Vec3::ZERO, Vec3::ZERO, 2.0)
    };
    join(world, anchor, bob, Joint3::Distance(rod))?;
    Ok(bob)
}

/// The times, in seconds, at which the bob's length crosses the rest length going up.
fn upward_crossings(
    world: &mut World,
    bob: BodyHandle,
    steps: u32,
) -> Result<Vec<f32>, PhysicsError> {
    let mut crossings = Vec::new();
    let mut before = world.body(bob)?.position().length() - 2.0;
    for step in 1..=steps {
        world.step(DT)?;
        let now = world.body(bob)?.position().length() - 2.0;
        if before < 0.0 && now >= 0.0 {
            let fraction = -before / (now - before);
            crossings.push((f32::from(u16::try_from(step).unwrap_or(0)) - 1.0 + fraction) * DT);
        }
        before = now;
    }
    Ok(crossings)
}

#[test]
fn a_spring_oscillates_at_its_frequency_whatever_the_mass() -> Result<(), PhysicsError> {
    for radius in [0.05_f32, 0.3] {
        let mut w = world(Vec3::ZERO)?;
        let bob = springy_bob(
            &mut w,
            radius,
            Spring {
                hertz: 1.0,
                damping_ratio: 0.0,
            },
            None,
        )?;
        let crossings = upward_crossings(&mut w, bob, 240)?;
        assert!(crossings.len() >= 3, "crossings {crossings:?}");
        // Released at 0.5 m past rest, undamped: period 1 / hertz = 1 s.
        let period = (crossings[crossings.len() - 1] - crossings[0])
            / f32::from(u16::try_from(crossings.len() - 1).unwrap_or(1));
        assert!(
            (period - 1.0).abs() < 0.05,
            "radius {radius}: period {period} s, expected 1 s"
        );
    }
    Ok(())
}

#[test]
fn a_critically_damped_spring_comes_back_without_crossing() -> Result<(), PhysicsError> {
    let mut w = world(Vec3::ZERO)?;
    let bob = springy_bob(
        &mut w,
        0.1,
        Spring {
            hertz: 2.0,
            damping_ratio: 1.0,
        },
        None,
    )?;
    let mut lowest = f32::MAX;
    for _ in 0..240 {
        w.step(DT)?;
        lowest = lowest.min(w.body(bob)?.position().length() - 2.0);
    }
    assert!(
        lowest > -0.01,
        "overshoot to {lowest} m below the rest length"
    );
    let left = (w.body(bob)?.position().length() - 2.0).abs();
    assert!(left < 0.02, "still {left} m from the rest length after 4 s");
    Ok(())
}

#[test]
fn a_hanging_spring_settles_at_the_stretch_gravity_gives_it() -> Result<(), PhysicsError> {
    // Stiffness k = m (2 pi f)^2, so the stretch m g / k = g / (2 pi f)^2 whatever the mass.
    for radius in [0.1_f32, 0.25] {
        let mut w = world(STANDARD_GRAVITY)?;
        let anchor = pin(&mut w, Vec3::ZERO)?;
        let bob = ball(&mut w, Vec3::new(0.0, -2.0, 0.0), radius)?;
        let rod = DistanceJoint3 {
            spring: Some(Spring {
                hertz: 2.0,
                damping_ratio: 0.5,
            }),
            ..DistanceJoint3::new(Vec3::ZERO, Vec3::ZERO, 2.0)
        };
        join(&mut w, anchor, bob, Joint3::Distance(rod))?;
        for _ in 0..360 {
            w.step(DT)?;
        }
        let omega = std::f32::consts::TAU * 2.0;
        let expected = 2.0 + 9.81 / (omega * omega);
        let length = w.body(bob)?.position().length();
        assert!(
            (length - expected).abs() < 0.01,
            "radius {radius}: length {length}, expected {expected}"
        );
    }
    Ok(())
}

#[test]
fn stops_hold_a_weak_spring_that_gravity_would_stretch_far() -> Result<(), PhysicsError> {
    let mut w = world(STANDARD_GRAVITY)?;
    let anchor = pin(&mut w, Vec3::ZERO)?;
    let bob = ball(&mut w, Vec3::new(0.0, -2.0, 0.0), 0.1)?;
    let rod = DistanceJoint3 {
        spring: Some(Spring {
            hertz: 0.5,
            damping_ratio: 0.5,
        }),
        limits: Some(LengthLimits { min: 1.5, max: 2.3 }),
        ..DistanceJoint3::new(Vec3::ZERO, Vec3::ZERO, 2.0)
    };
    join(&mut w, anchor, bob, Joint3::Distance(rod))?;
    let mut longest = 0.0_f32;
    for _ in 0..360 {
        w.step(DT)?;
        longest = longest.max(w.body(bob)?.position().length());
    }
    // The spring alone would stretch 1 m (g / (2 pi 0.5)^2); the stop holds it at 2.3.
    assert!(longest > 2.25, "the stop was never reached: {longest}");
    assert!(
        longest < 2.33,
        "the stretch went to {longest} m, past the stop of 2.3"
    );
    Ok(())
}

/// A scene with a motor, a spring and a stopped spring, for the checks of determinism.
fn drives_scene() -> Result<World, PhysicsError> {
    let mut w = world(STANDARD_GRAVITY)?;
    let wheel = motorised_wheel(
        &mut w,
        Motor {
            max_torque: 50.0,
            speed: 2.0,
        },
    )?;
    let anchor = pin(&mut w, Vec3::new(5.0, 0.0, 0.0))?;
    let bob = ball(&mut w, Vec3::new(5.0, -2.5, 0.0), 0.2)?;
    let spring = DistanceJoint3 {
        spring: Some(Spring {
            hertz: 1.5,
            damping_ratio: 0.2,
        }),
        limits: Some(LengthLimits { min: 1.0, max: 3.0 }),
        ..DistanceJoint3::new(Vec3::ZERO, Vec3::ZERO, 2.0)
    };
    join(&mut w, anchor, bob, Joint3::Distance(spring))?;
    let _ = wheel;
    Ok(w)
}

#[test]
fn a_scene_with_motors_and_springs_replays_to_the_same_state() -> Result<(), PhysicsError> {
    let run = || -> Result<u64, PhysicsError> {
        let mut w = drives_scene()?;
        for _ in 0..300 {
            w.step(DT)?;
        }
        Ok(w.state_hash())
    };
    assert_eq!(run()?, run()?);
    Ok(())
}
