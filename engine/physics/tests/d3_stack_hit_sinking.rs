//! Card 9-80: a stack of eight boxes hit from above presses its bottom box into the floor and lets
//! it back out within the run. Measured on 2026-12-04 (release, 240 steps, the lowest centre of a
//! body over the floor; it rests at 0.5 m, the floor's top is at 0). Cause, seen in traces and not
//! pinned by a test: after the hit the boxes of the column carry the downward speed for tens of
//! steps (100 to 200 m/s after a hit at 400 m/s) and the contact solver drains it slowly down a
//! column of nine bodies; it happens at speeds the time of impact does not follow too, so it is the
//! solver's convergence. The owner's choice (option 1): no engine change for that, the sinking is
//! pinned and the settings are measured. Card 9-128 followed the bodies from 30 m/s, which stops
//! the other way down: a column that passed the boxes under it with no contact.
//!
//! The scene is chaotic: moving the hitter's start by a hundredth of a millimetre can change the
//! depth by 0.15 m. So every pin is the worst case over nine start points 0.05 mm apart
//! ([`STARTS`] each side). Measured after card 9-128 over 41 points 0.01 mm apart at 30, 59, 100
//! and 200 m/s (worst deepest centre): by default box 0.134, capsule 0.297, sphere 0.278; with 16
//! sub-steps 0.471, 0.360 and 0.315; with `STIFF_CONTACTS` 0.423, 0.403 and 0.312. Both help the
//! box and the capsule; for the sphere it depends on the speed (at 59 m/s its worst is 0.315 with
//! 16 sub-steps and 0.437 with the preset against 0.341 by default; after card 9-134, over the nine
//! start points of the pin below: 0.381 with 16 sub-steps, 0.437 with the preset, 0.344 by default). Card 9-88 found no setting
//! that holds every form above 200 m/s; its cases were not measured again, and the wide sample
//! below covers only the box and the capsule up to 300 m/s. These are observations, not promises.

use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3;

const DT: f32 = 1.0 / 60.0;
const STEPS: u32 = 240;
const MAX_PAIRS: u32 = 256;
const FLOOR_HALF_WIDTH: f32 = 20.0;
const LEVELS: u8 = 8;
/// The hitting body: its density, and where it starts (a little off the column's axis).
const HITTER_DENSITY: f32 = 5.0;
const HITTER_HEIGHT: f32 = 8.95;
/// Where a box resting on the floor has its centre.
const AT_REST: f32 = 0.5;
/// Hit speeds below which the sinking is pinned (m/s).
const SLOW_HITS: [f32; 4] = [30.0, 59.0, 100.0, 200.0];
/// Sub-steps measured against the default four.
const MANY_SUB_STEPS: u32 = 16;
/// Start points of the hitter: `STARTS` points `START_STEP` apart around `START_SIDE` (0.2 mm).
const STARTS: i8 = 4;
const START_STEP: f32 = 0.000_05;
const START_SIDE: f32 = 0.05;

fn forms() -> [(&'static str, d3::Shape3); 3] {
    [
        (
            "box",
            d3::Shape3::Box {
                half_extents: Vec3::splat(0.5),
            },
        ),
        (
            "capsule",
            d3::Shape3::Capsule {
                half_height: 0.5,
                radius: 0.5,
            },
        ),
        ("sphere", d3::Shape3::Sphere { radius: 0.5 }),
    ]
}

/// Eight unit boxes on a static floor, gravity on, and `hitter` of density five above them moving
/// down at `speed`.
fn stack(
    hitter: &d3::Shape3,
    side: f32,
    speed: f32,
    solver: d3::SolverConfig,
) -> Result<d3::World, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies: 16,
        gravity: d3::STANDARD_GRAVITY,
        max_pairs: MAX_PAIRS,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: MAX_PAIRS,
        max_joints: 0,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver,
        sleep: d3::SleepConfig::DISABLED,
    })?;
    world.create_body(&d3::BodyDesc::new(
        d3::BodyKind::Static,
        Vec3::new(0.0, -1.0, 0.0),
        d3::Shape3::Box {
            half_extents: Vec3::new(FLOOR_HALF_WIDTH, 1.0, FLOOR_HALF_WIDTH),
        },
    ))?;
    for level in 0..LEVELS {
        world.create_body(&d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(0.0, AT_REST + f32::from(level), 0.0),
            d3::Shape3::Box {
                half_extents: Vec3::splat(0.5),
            },
        ))?;
    }
    world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(0.0, -speed, 0.0),
        density: HITTER_DENSITY,
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(side, HITTER_HEIGHT, 0.0),
            *hitter,
        )
    })?;
    Ok(world)
}

/// The lowest centre of a dynamic body over the floor.
fn lowest(world: &d3::World) -> f32 {
    world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic)
        .map(|(_, body)| body.position())
        .filter(|at| at.x.abs() < FLOOR_HALF_WIDTH && at.z.abs() < FLOOR_HALF_WIDTH)
        .map(|at| at.y)
        .fold(f32::MAX, f32::min)
}

/// [`stack`] run for 240 steps: the deepest lowest centre over all steps and the lowest centre at
/// the end.
fn sinking_from(
    hitter: &d3::Shape3,
    side: f32,
    speed: f32,
    solver: d3::SolverConfig,
) -> Result<(f32, f32), PhysicsError> {
    let mut world = stack(hitter, side, speed, solver)?;
    let mut deepest = f32::MAX;
    for _ in 0..STEPS {
        world.step(DT)?;
        deepest = deepest.min(lowest(&world));
    }
    Ok((deepest, lowest(&world)))
}

/// The worst case of [`sinking_from`] over the start points: the deepest centre and the lowest
/// centre at the end.
fn sinking(
    hitter: &d3::Shape3,
    speed: f32,
    solver: d3::SolverConfig,
) -> Result<(f32, f32), PhysicsError> {
    let mut worst = (f32::MAX, f32::MAX);
    for k in -STARTS..=STARTS {
        let side = START_SIDE + START_STEP * f32::from(k);
        let (deepest, end) = sinking_from(hitter, side, speed, solver)?;
        worst = (worst.0.min(deepest), worst.1.min(end));
    }
    Ok(worst)
}

/// Hit speeds of the wide sample of card 9-128 (m/s).
const WIDE_SPEEDS: [f32; 8] = [150.0, 175.0, 190.0, 200.0, 210.0, 225.0, 250.0, 300.0];
/// Starts of the wide sample each side of [`START_SIDE`], 1 mm apart.
const WIDE_STARTS: i8 = 20;

/// The deepest centre of [`sinking_from`] over the wide starts at `speed`, by default.
fn deepest_of_the_wide_sample(hitter: &d3::Shape3, speed: f32) -> Result<f32, PhysicsError> {
    let mut worst = f32::MAX;
    for k in -WIDE_STARTS..=WIDE_STARTS {
        let side = START_SIDE + 0.001 * f32::from(k);
        let (deepest, _) = sinking_from(hitter, side, speed, d3::SolverConfig::DEFAULT)?;
        worst = worst.min(deepest);
    }
    Ok(worst)
}

#[test]
fn no_start_of_a_wide_sample_puts_a_stack_hit_by_a_box_or_a_capsule_through_the_floor()
-> Result<(), PhysicsError> {
    // Card 9-128, 41 starts 1 mm apart at each speed. Before the card the capsule went through
    // the floor at 190 (9 starts), 200, 210, 250 and 300 m/s and the box at 225 (1 start): a body
    // between 30 and 60 m/s, not followed then, passed the boxes under it with no contact. Observations of
    // this scene, not a promise: the lowest centre measured is 0.05 (box at 190 m/s).
    let [the_box, capsule, _] = forms();
    for (name, hitter) in [the_box, capsule] {
        for speed in WIDE_SPEEDS {
            let deepest = deepest_of_the_wide_sample(&hitter, speed)?;
            assert!(deepest > 0.0, "{name} at {speed}: {deepest}");
        }
    }
    Ok(())
}

fn sub_steps(count: u32) -> d3::SolverConfig {
    d3::SolverConfig {
        sub_steps: count,
        ..d3::SolverConfig::DEFAULT
    }
}

#[test]
fn by_default_a_stack_hit_at_100_m_s_presses_its_bottom_box_into_the_floor_and_lets_it_back_out()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): deepest 0.344 (box), 0.362 (capsule), 0.357 (sphere); at the end 0.498.
    for (name, hitter) in forms() {
        let (deepest, end) = sinking(&hitter, 100.0, d3::SolverConfig::DEFAULT)?;
        assert!(deepest < 0.4, "{name}: deepest {deepest}");
        assert!(end > AT_REST - 0.05, "{name}: at the end {end}");
    }
    Ok(())
}

#[test]
fn by_default_a_stack_hit_up_to_200_m_s_keeps_its_bottom_box_above_the_floor()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): 0.134 (box at 200 m/s).
    for (name, hitter) in forms() {
        for speed in SLOW_HITS {
            let (deepest, _) = sinking(&hitter, speed, d3::SolverConfig::DEFAULT)?;
            assert!(deepest > 0.1, "{name} at {speed}: deepest {deepest}");
        }
    }
    Ok(())
}

#[test]
fn sixteen_sub_steps_keep_a_stack_hit_by_a_box_or_a_capsule_up_to_200_m_s_near_rest()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): 0.471 (box at 200 m/s), 0.360 (capsule); by default 0.134, 0.297.
    let [the_box, capsule, _] = forms();
    for (name, hitter) in [the_box, capsule] {
        for speed in SLOW_HITS {
            let (deepest, _) = sinking(&hitter, speed, sub_steps(MANY_SUB_STEPS))?;
            assert!(deepest > 0.35, "{name} at {speed}: deepest {deepest}");
        }
    }
    Ok(())
}

#[test]
fn at_59_m_s_stiff_contacts_keep_a_stack_hit_by_a_sphere_up_better_than_the_default_or_16_sub_steps()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): 0.344 by default, 0.381 with 16 sub-steps, 0.437 with the preset. Before
    // card 9-134 (equal points of a face contact merged) 16 sub-steps gave 0.315, under the default.
    let [_, _, (_, sphere)] = forms();
    let (default, _) = sinking(&sphere, 59.0, d3::SolverConfig::DEFAULT)?;
    let (more, _) = sinking(&sphere, 59.0, sub_steps(MANY_SUB_STEPS))?;
    let (stiff, _) = sinking(&sphere, 59.0, d3::SolverConfig::STIFF_CONTACTS)?;
    assert!(stiff > default, "stiff {stiff}, default {default}");
    assert!(stiff > more, "stiff {stiff}, 16 sub-steps {more}");
    Ok(())
}
