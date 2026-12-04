//! Body against body: a head-on collision against the closed form of the impulse, evaluated
//! independently in `f64`, momentum conservation, and a fast body against a thin wall.

use super::common::{DT, default_config, step_n, velocity, world, world_of};
use base::math::Vec2;
use physics::d2::{BodyDesc, BodyHandle, BodyKind, PhysicsError, Shape2, World};

/// Two circles on the x axis, 1 cm apart, flying at each other with no gravity.
fn head_on(
    radii: (f32, f32),
    speeds: (f32, f32),
    restitution: f32,
) -> Result<(World, BodyHandle, BodyHandle), PhysicsError> {
    let mut world = world(4, Vec2::ZERO)?;
    let gap = 0.01;
    let mut make = |radius: f32, x: f32, vx: f32| {
        let mut desc = BodyDesc::new(
            BodyKind::Dynamic,
            Vec2::new(x, 0.0),
            Shape2::Circle { radius },
        );
        desc.linear_velocity = Vec2::new(vx, 0.0);
        desc.restitution = restitution;
        world.create_body(&desc)
    };
    let left = make(radii.0, -(radii.0 + gap / 2.0), speeds.0)?;
    let right = make(radii.1, radii.1 + gap / 2.0, speeds.1)?;
    Ok((world, left, right))
}

/// The velocities after an impact in one dimension, from the impulse
/// `j = -(1 + e) v_rel / (1/m1 + 1/m2)`, in `f64`: independent of the solver.
fn closed_form(m: (f64, f64), v: (f64, f64), e: f64) -> (f64, f64) {
    let relative = v.1 - v.0;
    let impulse = -(1.0 + e) * relative / (1.0 / m.0 + 1.0 / m.1);
    (v.0 - impulse / m.0, v.1 + impulse / m.1)
}

fn mass_of(world: &World, body: BodyHandle) -> Result<f64, PhysicsError> {
    Ok(f64::from(world.body(body)?.mass()))
}

#[test]
fn a_head_on_collision_agrees_with_the_closed_form_for_any_restitution() -> Result<(), PhysicsError>
{
    for e in [0.0_f32, 0.25, 0.6, 1.0] {
        let (mut world, a, b) = head_on((0.5, 0.25), (2.0, -1.0), e)?;
        let masses = (mass_of(&world, a)?, mass_of(&world, b)?);
        step_n(&mut world, 30)?;
        let (va, vb) = (
            f64::from(velocity(&world, a)?.x),
            f64::from(velocity(&world, b)?.x),
        );
        let (ea, eb) = closed_form(masses, (2.0, -1.0), f64::from(e));
        let tolerance = if e == 0.0 { 0.03 } else { 1.0e-3 };
        assert!(
            (va - ea).abs() < tolerance && (vb - eb).abs() < tolerance,
            "e {e}: got ({va}, {vb}), closed form ({ea}, {eb})"
        );
    }
    Ok(())
}

#[test]
fn a_collision_conserves_momentum_and_makes_no_spin_for_a_centred_hit() -> Result<(), PhysicsError>
{
    let (mut world, a, b) = head_on((0.5, 0.25), (2.0, -1.0), 0.5)?;
    let (ma, mb) = (mass_of(&world, a)?, mass_of(&world, b)?);
    let before = ma * 2.0 - mb;
    step_n(&mut world, 30)?;
    let after = ma * f64::from(velocity(&world, a)?.x) + mb * f64::from(velocity(&world, b)?.x);
    assert!(
        (after - before).abs() < 1.0e-4 * before.abs(),
        "{before} -> {after}"
    );
    assert_eq!(velocity(&world, a)?.y.to_bits(), 0.0_f32.to_bits());
    assert!(world.body(a)?.angular_velocity().abs() < 1.0e-6);
    Ok(())
}

#[test]
fn equal_masses_exchange_their_velocities_in_an_elastic_collision() -> Result<(), PhysicsError> {
    let (mut world, a, b) = head_on((0.5, 0.5), (3.0, 0.0), 1.0)?;
    step_n(&mut world, 30)?;
    assert!(velocity(&world, a)?.x.abs() < 1.0e-3);
    assert!((velocity(&world, b)?.x - 3.0).abs() < 1.0e-3);
    Ok(())
}

/// A thin static wall at `x = 2` (10 cm thick) and a ball flying at it. Both margins are 0.5 m, so
/// the pair is a candidate and has a speculative contact before the ball can jump the wall.
fn wall_world() -> Result<World, PhysicsError> {
    let mut config = default_config(4, Vec2::ZERO);
    config.broadphase_margin = 0.5;
    config.speculative_margin = 0.5;
    world_of(config)
}

#[test]
fn a_fast_ball_does_not_tunnel_through_a_thin_wall_within_the_speculative_margin()
-> Result<(), PhysicsError> {
    // 20 m/s is 0.33 m per step, less than the 0.5 m margin, and ten wall thicknesses per 5 steps.
    let mut world = wall_world()?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec2::new(2.0, 0.0),
        Shape2::Box {
            half_extents: Vec2::new(0.05, 5.0),
        },
    ))?;
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec2::ZERO,
        Shape2::Circle { radius: 0.25 },
    );
    desc.linear_velocity = Vec2::new(20.0, 0.0);
    let ball = world.create_body(&desc)?;
    for _ in 0..60 {
        world.step(DT)?;
        let x = world.body(ball)?.position().x;
        assert!(
            x < 2.0 - 0.05 + 0.02,
            "the ball is inside or past the wall: x = {x}"
        );
    }
    Ok(())
}

#[test]
fn a_ball_flying_away_from_a_wall_is_not_held_back() -> Result<(), PhysicsError> {
    let mut world = wall_world()?;
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec2::new(2.0, 0.0),
        Shape2::Box {
            half_extents: Vec2::new(0.05, 5.0),
        },
    ))?;
    // The ball starts 5 mm from the wall (a contact exists) and moves away.
    let mut desc = BodyDesc::new(
        BodyKind::Dynamic,
        Vec2::new(1.695, 0.0),
        Shape2::Circle { radius: 0.25 },
    );
    desc.linear_velocity = Vec2::new(-5.0, 0.0);
    let ball = world.create_body(&desc)?;
    step_n(&mut world, 10)?;
    assert!((velocity(&world, ball)?.x + 5.0).abs() < 1.0e-4);
    Ok(())
}

/// Card 9-69: a box of half side 0.5 that falls flat on a plank of half size (1, 0.05) with the
/// given restitution (the plank static, or rising at the same speed): the largest parting speed
/// over 30 steps, the closing speed and the box's spin at the end.
fn flat_hit(
    speed: f32,
    restitution: f32,
    plank_moves: bool,
) -> Result<(f32, f32, f32), PhysicsError> {
    let mut world = world(4, Vec2::ZERO)?;
    let kind = if plank_moves {
        BodyKind::Dynamic
    } else {
        BodyKind::Static
    };
    let mut plank = BodyDesc::new(
        kind,
        Vec2::ZERO,
        Shape2::Box {
            half_extents: Vec2::new(1.0, 0.05),
        },
    );
    plank.restitution = restitution;
    if plank_moves {
        plank.linear_velocity = Vec2::new(0.0, speed);
    }
    let plank = world.create_body(&plank)?;
    let mut cube = BodyDesc::new(
        BodyKind::Dynamic,
        Vec2::new(0.0, 0.552),
        Shape2::Box {
            half_extents: Vec2::new(0.5, 0.5),
        },
    );
    cube.linear_velocity = Vec2::new(0.0, -speed);
    cube.restitution = restitution;
    let cube = world.create_body(&cube)?;
    let closing = if plank_moves { 2.0 * speed } else { speed };
    let mut parting = 0.0_f32;
    for _ in 0..30 {
        world.step(DT)?;
        parting = parting.max(velocity(&world, cube)?.y - velocity(&world, plank)?.y);
    }
    Ok((parting, closing, world.body(cube)?.angular_velocity().abs()))
}

#[test]
fn two_boxes_that_meet_flat_part_at_their_restitution_times_their_closing_speed()
-> Result<(), PhysicsError> {
    // Card 9-69 (as card 9-66 in 3D): with the bounce gone over the two points once, a box on a
    // static plank parted at 0.886 of the aim and turned (up to 0.23 rad/s per m/s of closing),
    // and on a moving plank at 1.031; two passes left 0.5% (the bound here is 0.1%). A residue of
    // spin, about 0.0016 rad/s per m/s of closing on a moving plank, is the sub-steps' own.
    let cases = [false, true]
        .into_iter()
        .flat_map(|moves| [0.5, 1.0].map(|e| (moves, e)))
        .flat_map(|(moves, e)| [2.0, 20.0, 50.0].map(|speed| (moves, e, speed)));
    for (plank_moves, restitution, speed) in cases {
        let (parting, closing, spin) = flat_hit(speed, restitution, plank_moves)?;
        let wanted = restitution * closing;
        let case = format!("moving plank {plank_moves}, e {restitution}, {speed} m/s");
        assert!(
            (parting - wanted).abs() <= 0.001 * wanted,
            "{case}: parted at {}, wanted 1",
            parting / wanted
        );
        assert!(spin < 0.01 * closing, "{case}: spin {spin}");
    }
    Ok(())
}
