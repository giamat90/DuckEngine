//! Card 9-132: the energy two elastic boxes gain in one step, and what `block_contacts` does to it.
//!
//! Two unit boxes of density 1 (restitution 1, no gravity) meet in one step of 1/60 s: A at
//! 152 m/s with a spin of 190 rad/s, B at 74 m/s ahead of it, A turned to 85 poses (5 to 85
//! degrees about five axes). The solver does not conserve energy exactly: the sub-steps take the
//! speed out of the hit and the bounce puts it back from the speeds at the start of the step, and
//! when the points of a face approach at different speeds the bounce goes point by point and
//! overshoots (cards 9-115, 9-122 and 9-131). Measured on 2026-12-11 and pinned here as
//! observations of the solver (not as promises): a change that adds energy to these scenes shows
//! as a bound that is crossed, and a change that removes some shows as a bound that is not
//! reached (move the pin with the number, in the review).

use base::math::{Quat, Vec3};
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    PhysicsError, STANDARD_GRAVITY, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

const DT: f32 = 1.0 / 60.0;

/// The default solver with the option on.
const BLOCK: SolverConfig = SolverConfig {
    block_contacts: true,
    ..SolverConfig::DEFAULT
};

/// Where box B starts, in front of A: deep and offset, deep and head-on, shallow and offset.
const STARTS: [Vec3; 3] = [
    Vec3::new(0.676, 0.4, 0.4),
    Vec3::new(0.676, 0.0, 0.0),
    Vec3::new(0.95, 0.4, 0.4),
];

const AXES: [Vec3; 5] = [
    Vec3::X,
    Vec3::Y,
    Vec3::Z,
    Vec3::new(1.0, 1.0, 1.0),
    Vec3::new(1.0, 1.0, 0.0),
];

fn world(solver: SolverConfig, gravity: Vec3) -> Result<World, PhysicsError> {
    World::new(WorldConfig {
        max_bodies: 64,
        gravity,
        max_pairs: 512,
        broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 512,
        max_joints: 0,
        speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
        solver,
        sleep: SleepConfig::DISABLED,
    })
}

fn unit_box(at: Vec3) -> BodyDesc {
    BodyDesc::new(
        BodyKind::Dynamic,
        at,
        Shape3::Box {
            half_extents: Vec3::splat(0.5),
        },
    )
}

/// The energy change of one step of the pair, in percent: A turned by `degrees` about `axis`.
fn change(
    (solver, spin, friction): (SolverConfig, f32, f32),
    at: Vec3,
    (axis, degrees): (Vec3, f32),
) -> Result<f32, PhysicsError> {
    let mut w = world(solver, Vec3::ZERO)?;
    let turn = Quat::from_axis_angle(axis, degrees.to_radians()).ok_or(PhysicsError::NotFinite)?;
    let a = w.create_body(&BodyDesc {
        rotation: turn,
        linear_velocity: Vec3::new(152.0, 0.0, 0.0),
        angular_velocity: Vec3::new(0.0, 0.0, spin),
        restitution: 1.0,
        friction,
        ..unit_box(Vec3::ZERO)
    })?;
    let b = w.create_body(&BodyDesc {
        linear_velocity: Vec3::new(74.0, 0.0, 0.0),
        restitution: 1.0,
        friction,
        ..unit_box(at)
    })?;
    let before = energy(&w, [a, b])?;
    w.step(DT)?;
    Ok((energy(&w, [a, b])? / before - 1.0) * 100.0)
}

/// Linear plus rotational energy of two unit boxes of density 1 (a unit cube turns with
/// 1/6 kg m2 about every axis).
fn energy(w: &World, bodies: [BodyHandle; 2]) -> Result<f32, PhysicsError> {
    let mut total = 0.0;
    for handle in bodies {
        let body = w.body(handle)?;
        let (v, o) = (body.linear_velocity(), body.angular_velocity());
        total += 0.5 * v.dot(v) + o.dot(o) / 12.0;
    }
    Ok(total)
}

/// The largest change over the 85 poses of A, for one start of B.
fn largest_at(variant: (SolverConfig, f32, f32), at: Vec3) -> Result<f32, PhysicsError> {
    let mut largest = f32::MIN;
    for axis in AXES {
        let axis = axis.normalized().ok_or(PhysicsError::NotFinite)?;
        for step in 1..=17_u8 {
            let gain = change(variant, at, (axis, f32::from(step) * 5.0))?;
            largest = largest.max(gain);
        }
    }
    Ok(largest)
}

/// The largest change over the 85 poses, for each of the three starts.
fn largest(variant: (SolverConfig, f32, f32)) -> Result<[f32; 3], PhysicsError> {
    Ok([
        largest_at(variant, STARTS[0])?,
        largest_at(variant, STARTS[1])?,
        largest_at(variant, STARTS[2])?,
    ])
}

/// A column of `count` unit boxes on a static floor, 300 steps on: the fastest speed and how far
/// the top sank.
fn column(solver: SolverConfig, count: u8) -> Result<(f32, f32), PhysicsError> {
    let mut world = world(solver, STANDARD_GRAVITY)?;
    floor(&mut world, 5.0)?;
    for level in 0..count {
        world.create_body(&unit_box(Vec3::new(0.0, 0.5 + f32::from(level), 0.0)))?;
    }
    settle(world, count)
}

/// A pyramid of `rows` rows of unit boxes (1.05 apart) on a static floor, 300 steps on.
fn pyramid(solver: SolverConfig, rows: u8) -> Result<(f32, f32), PhysicsError> {
    let mut world = world(solver, STANDARD_GRAVITY)?;
    floor(&mut world, 20.0)?;
    for row in 0..rows {
        for index in 0..(rows - row) {
            let x = f32::from(index) * 1.05 + f32::from(row) * 0.525;
            world.create_body(&unit_box(Vec3::new(x, 0.5 + f32::from(row), 0.0)))?;
        }
    }
    settle(world, rows)
}

fn floor(world: &mut World, half: f32) -> Result<(), PhysicsError> {
    world.create_body(&BodyDesc::new(
        BodyKind::Static,
        Vec3::new(0.0, -0.5, 0.0),
        Shape3::Box {
            half_extents: Vec3::new(half, 0.5, half),
        },
    ))?;
    Ok(())
}

/// Steps 300 times; the fastest speed at the end and how far the highest box sank from its start.
fn settle(mut world: World, height: u8) -> Result<(f32, f32), PhysicsError> {
    for _ in 0..300 {
        world.step(DT)?;
    }
    let (mut speed, mut top) = (0.0_f32, 0.0_f32);
    for (_, body) in world.iter().filter(|(_, b)| b.kind() == BodyKind::Dynamic) {
        speed = speed.max(body.linear_velocity().length());
        top = top.max(body.position().y);
    }
    Ok((speed, f32::from(height) - 0.5 - top))
}

/// Each of the three largest changes lies in its range (in percent, ends not included; the ranges are a hundredth of a percent wider than the numbers measured, for rounding on other machines).
fn assert_between(seen: [f32; 3], ranges: [(f32, f32); 3]) {
    for (value, (low, high)) in seen.into_iter().zip(ranges) {
        assert!(value > low && value < high, "{seen:?} against {ranges:?}");
    }
}

#[test]
fn by_default_the_elastic_pair_gains_up_to_two_and_a_half_percent_in_a_step()
-> Result<(), PhysicsError> {
    // Card 9-132, the numbers of card 9-115: deep and offset, deep and head-on, shallow and offset.
    let seen = largest((SolverConfig::DEFAULT, 190.0, 0.0))?;
    assert_between(seen, [(1.41, 1.44), (2.37, 2.40), (1.82, 1.85)]);
    Ok(())
}

#[test]
fn with_block_contacts_the_elastic_pair_gains_a_third_of_that_or_less() -> Result<(), PhysicsError>
{
    let default = largest((SolverConfig::DEFAULT, 190.0, 0.0))?;
    let seen = largest((BLOCK, 190.0, 0.0))?;
    // Card 9-134: the head-on start was 0.76 to 0.79 before equal points of a face contact were
    // merged (0.22 and 0.50 for the others, as then). Card 9-139: a face where only some points
    // bounce takes the block bounce too: the deep offset start falls from 0.22 to 0.05, the
    // shallow one stays, the head-on start rises from 0.52 to 0.73 (a point that separates at the
    // start of the step takes an impulse after the body has turned).
    assert_between(seen, [(0.04, 0.07), (0.72, 0.75), (0.49, 0.52)]);
    for (block, default) in seen.into_iter().zip(default) {
        assert!(block * 3.0 < default, "{seen:?} against {default:?}");
    }
    Ok(())
}

#[test]
fn with_block_contacts_the_gain_falls_with_the_spin_and_is_none_for_the_head_on_start_without_it()
-> Result<(), PhysicsError> {
    // Card 9-122: a tenth of the spin leaves almost nothing of the gain of the three starts (the
    // face's points approach more alike; card 9-139, before it 12%, 29% and 28%); at no spin the
    // head-on and the shallow start gain nothing and the deep offset one keeps 0.03% (card 9-139,
    // before it the shallow one kept 0.12%).
    assert_between(
        largest((BLOCK, 19.0, 0.0))?,
        [(0.02, 0.03), (-0.01, 0.01), (-0.01, 0.02)],
    );
    assert_between(
        largest((BLOCK, 0.0, 0.0))?,
        [(0.02, 0.04), (-0.01, 0.01), (-0.01, 0.01)],
    );
    Ok(())
}

#[test]
fn with_friction_0_6_the_default_gains_a_third_of_a_percent_and_block_contacts_gain_nothing()
-> Result<(), PhysicsError> {
    // Card 9-121 found the gain with friction 0.6 (the head-on start loses 1.19% either way).
    assert_between(
        largest((SolverConfig::DEFAULT, 190.0, 0.6))?,
        [(0.31, 0.34), (-1.20, -1.17), (0.04, 0.07)],
    );
    assert_between(
        largest((BLOCK, 190.0, 0.6))?,
        [(-0.60, -0.57), (-1.20, -1.17), (-1.11, -1.08)],
    );
    Ok(())
}

#[test]
fn stacks_stand_with_the_option_on_and_off_and_a_pyramid_of_six_is_calmer_with_it()
-> Result<(), PhysicsError> {
    // Card 9-132: 300 steps; the fastest speed at the end and how far the top sank. Both settings
    // hold the column of eight and the pyramid of ten still; the default's pyramid of six is
    // still moving at 0.07 m/s, the option's is at rest.
    for solver in [SolverConfig::DEFAULT, BLOCK] {
        let (speed, sank) = column(solver, 8)?;
        assert!(
            speed < 0.001 && (0.0..0.05).contains(&sank),
            "{speed} {sank}"
        );
        let (speed, sank) = pyramid(solver, 10)?;
        assert!(
            speed < 0.001 && (0.0..0.05).contains(&sank),
            "{speed} {sank}"
        );
    }
    let (default, _) = pyramid(SolverConfig::DEFAULT, 6)?;
    let (block, _) = pyramid(BLOCK, 6)?;
    assert!((0.05..0.08).contains(&default), "{default}");
    assert!(block < 0.001, "{block}");
    Ok(())
}
