//! Card 9-166: the headless core of the astronaut flight.

use app_space_courier::eva::{DT, Eva, GOAL, Outcome, Start};
use app_space_courier::hold::rotation_vector;
use app_space_courier::thrusters::{Command, EXHAUST_SPEED, Keys, PUSH_FORCE, TURN_TORQUE, Tank};
use base::alloc::{CountingAllocator, count_allocations};
use base::math::{Quat, Vec3};
use physics::d3::PhysicsError;
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

const GAS: f32 = 12.0;

fn start() -> Start {
    Start {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        gas: GAS,
    }
}

fn push_x() -> Keys {
    Keys {
        push: [1, 0, 0],
        turn: [0, 0, 0],
    }
}

fn run(eva: &mut Eva, keys: Keys, steps: u32) -> Result<(), PhysicsError> {
    for _ in 0..steps {
        eva.step(keys)?;
    }
    Ok(())
}

#[test]
fn the_astronaut_weighs_150_kilograms_and_starts_flying_with_a_full_tank()
-> Result<(), PhysicsError> {
    let eva = Eva::new(&start())?;
    assert!((eva.mass() - 150.0).abs() < 0.5, "mass {}", eva.mass());
    assert!((eva.gas() - GAS).abs() < f32::EPSILON);
    assert_eq!(eva.outcome(), Outcome::Flying);
    Ok(())
}

#[test]
fn a_second_of_the_push_key_gives_force_over_mass() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&start())?;
    run(&mut eva, push_x(), 60)?;
    let v = eva.velocity();
    assert!(
        (v.x - PUSH_FORCE / eva.mass()).abs() < 1.0e-3,
        "speed {v:?}"
    );
    Ok(())
}

#[test]
fn the_keys_push_along_the_body_axes_not_the_world_axes() -> Result<(), PhysicsError> {
    let turned = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::FRAC_PI_2)
        .unwrap_or(Quat::IDENTITY);
    let mut eva = Eva::new(&Start {
        rotation: turned,
        ..start()
    })?;
    eva.set_hold(false);
    run(&mut eva, push_x(), 60)?;
    let v = eva.velocity();
    assert!(v.y > 0.05 && v.x.abs() < 1.0e-3, "speed {v:?}");
    Ok(())
}

#[test]
fn a_second_of_the_turn_key_gives_torque_over_inertia() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&start())?;
    eva.set_hold(false);
    let keys = Keys {
        push: [0, 0, 0],
        turn: [0, 1, 0],
    };
    run(&mut eva, keys, 60)?;
    // About the long axis of the capsule the inertia is the smallest: 0.5 m wide, 150 kg.
    let spin = eva.spin().y;
    assert!(
        spin > 0.5 && spin < 5.0,
        "spin {spin} (torque {TURN_TORQUE} N m)"
    );
    Ok(())
}

#[test]
fn the_attitude_hold_stops_a_tumble_within_ten_seconds() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        spin: Vec3::new(0.3, 0.3, 0.2),
        ..start()
    })?;
    run(&mut eva, Keys::default(), 600)?;
    assert!(eva.spin().length() < 0.02, "spin {:?}", eva.spin());
    Ok(())
}

#[test]
fn without_the_hold_the_tumble_goes_on() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        spin: Vec3::new(0.3, 0.3, 0.2),
        ..start()
    })?;
    eva.set_hold(false);
    run(&mut eva, Keys::default(), 600)?;
    assert!(eva.spin().length() > 0.3, "spin {:?}", eva.spin());
    Ok(())
}

#[test]
fn pushing_burns_the_gas_of_the_exhaust_impulse() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&start())?;
    run(&mut eva, push_x(), 60)?;
    let burnt = GAS - eva.gas();
    let expected = PUSH_FORCE * 1.0 / EXHAUST_SPEED;
    assert!(
        (burnt - expected).abs() < 0.01,
        "burnt {burnt}, expected {expected}"
    );
    Ok(())
}

#[test]
fn an_empty_tank_gives_no_more_thrust_and_the_astronaut_is_lost() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        gas: 0.05,
        ..start()
    })?;
    run(&mut eva, push_x(), 120)?;
    let v = eva.velocity().x;
    run(&mut eva, push_x(), 120)?;
    assert!(eva.gas() < f32::EPSILON);
    assert!((eva.velocity().x - v).abs() < 1.0e-6, "still accelerating");
    assert_eq!(eva.outcome(), Outcome::Lost);
    Ok(())
}

/// Push for 10 s, coast 18.5 s, push back for 10 s: 19 m in 38.5 s, as a player would key it.
fn delivery_script(step: u32) -> Keys {
    match step {
        0..600 => push_x(),
        1710..2310 => Keys {
            push: [-1, 0, 0],
            turn: [0, 0, 0],
        },
        _ => Keys::default(),
    }
}

fn fly_the_script() -> Result<Eva, PhysicsError> {
    let mut eva = Eva::new(&start())?;
    for step in 0..2400 {
        eva.step(delivery_script(step))?;
    }
    Ok(eva)
}

#[test]
fn a_keyed_push_coast_and_brake_delivers_the_parcel() -> Result<(), PhysicsError> {
    let eva = fly_the_script()?;
    assert!(
        eva.distance_to_goal() <= 0.5,
        "distance {}",
        eva.distance_to_goal()
    );
    assert!(eva.velocity().length() <= 0.1, "speed {:?}", eva.velocity());
    assert_eq!(eva.outcome(), Outcome::Delivered);
    assert!((GOAL.x - eva.position().x).abs() <= 0.5);
    Ok(())
}

#[test]
fn the_same_keys_give_the_same_hash() -> Result<(), PhysicsError> {
    assert_eq!(
        fly_the_script()?.state_hash(),
        fly_the_script()?.state_hash()
    );
    assert_ne!(
        fly_the_script()?.state_hash(),
        Eva::new(&start())?.state_hash()
    );
    Ok(())
}

#[test]
fn a_step_makes_no_allocator_call_in_free_flight_in_contact_and_with_an_empty_tank()
-> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        spin: Vec3::new(0.3, 0.3, 0.2),
        ..start()
    })?;
    // Free flight with the hold, then a turn key, then into the dock and on pressing against it.
    run(&mut eva, push_x(), 10)?;
    let (result, free) = count_allocations(|| run(&mut eva, push_x(), 60));
    result?;
    let turn = Keys {
        push: [0, 0, 0],
        turn: [0, 1, 0],
    };
    let (result, turning) = count_allocations(|| run(&mut eva, turn, 30));
    result?;
    run(&mut eva, push_x(), 3000)?;
    let (result, touching) = count_allocations(|| run(&mut eva, push_x(), 120));
    result?;
    assert!(
        eva.position().x > 19.0,
        "not at the dock: {:?}",
        eva.position()
    );
    let mut dry = Eva::new(&Start {
        gas: 0.01,
        ..start()
    })?;
    run(&mut dry, push_x(), 30)?;
    let (result, empty) = count_allocations(|| run(&mut dry, push_x(), 60));
    result?;
    for counts in [free, turning, touching, empty] {
        assert_eq!(counts.allocations, 0, "{counts:?}");
    }
    Ok(())
}

#[test]
fn the_hold_brings_the_attitude_back_not_only_the_spin() -> Result<(), PhysicsError> {
    let turned = Quat::from_axis_angle(
        Vec3::new(1.0, 1.0, 0.0)
            .normalized()
            .unwrap_or(Vec3::new(1.0, 0.0, 0.0)),
        0.8,
    )
    .unwrap_or(Quat::IDENTITY);
    let mut eva = Eva::new(&Start {
        rotation: turned,
        spin: Vec3::new(0.3, -0.2, 0.2),
        ..start()
    })?;
    run(&mut eva, Keys::default(), 1800)?;
    let off = rotation_vector(eva.rotation().conjugate() * turned).length();
    assert!(off < 0.05, "attitude off by {off} rad");
    assert!(eva.spin().length() < 0.02, "spin {:?}", eva.spin());
    Ok(())
}

#[test]
fn after_a_turn_key_is_let_go_the_hold_stops_the_spin_it_made() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&start())?;
    let turn = Keys {
        push: [0, 0, 0],
        turn: [0, 1, 0],
    };
    run(&mut eva, turn, 30)?;
    assert!(eva.spin().length() > 0.1, "no spin: {:?}", eva.spin());
    run(&mut eva, Keys::default(), 900)?;
    assert!(eva.spin().length() < 0.02, "spin {:?}", eva.spin());
    Ok(())
}

#[test]
fn a_fast_pass_through_the_goal_is_not_a_delivery() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        position: Vec3::new(17.5, 0.0, 0.0),
        ..start()
    })?;
    let mut steps = 0;
    while eva.distance_to_goal() > 0.5 && steps < 1200 {
        eva.step(push_x())?;
        steps += 1;
    }
    assert!(eva.distance_to_goal() <= 0.5, "never reached the goal");
    assert!(eva.velocity().length() > 0.1, "speed {:?}", eva.velocity());
    assert_eq!(eva.outcome(), Outcome::Flying);
    Ok(())
}

#[test]
fn a_stop_too_far_from_the_goal_is_not_a_delivery() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&Start {
        position: Vec3::new(18.0, 0.0, 0.0),
        ..start()
    })?;
    run(&mut eva, Keys::default(), 60)?;
    assert!(eva.velocity().length() < 0.01);
    assert_eq!(eva.outcome(), Outcome::Flying);
    Ok(())
}

#[test]
fn too_far_from_the_goal_is_lost_and_a_delivery_stays_a_delivery() -> Result<(), PhysicsError> {
    let far = Eva::new(&Start {
        position: Vec3::new(-200.0, 0.0, 0.0),
        ..start()
    })?;
    assert_eq!(far.outcome(), Outcome::Lost);
    let mut eva = fly_the_script()?;
    run(&mut eva, push_x(), 600)?;
    assert_eq!(eva.outcome(), Outcome::Delivered);
    Ok(())
}

#[test]
fn keys_beyond_one_count_as_one_and_a_nan_command_burns_nothing() -> Result<(), PhysicsError> {
    let mut big = Eva::new(&start())?;
    let mut one = Eva::new(&start())?;
    let keys = |n: i8| Keys {
        push: [n, -n, 0],
        turn: [0, 0, 0],
    };
    run(&mut big, keys(100), 30)?;
    run(&mut one, keys(1), 30)?;
    assert_eq!(big.state_hash(), one.state_hash());
    let mut tank = Tank::new(1.0);
    let nan = Command {
        push: Vec3::new(f32::NAN, 0.0, 0.0),
        turn: Vec3::ZERO,
    };
    assert_eq!(tank.burn(nan, DT), Command::default());
    assert!((tank.gas() - 1.0).abs() < f32::EPSILON);
    Ok(())
}

#[test]
fn a_dock_is_in_the_way_beyond_the_goal() -> Result<(), PhysicsError> {
    let mut eva = Eva::new(&start())?;
    run(&mut eva, push_x(), 3000)?;
    // 50 s at full push would carry the astronaut through 80 m; the dock stops it first.
    assert!(
        eva.position().x < 20.0,
        "went through the dock: {:?}",
        eva.position()
    );
    Ok(())
}
