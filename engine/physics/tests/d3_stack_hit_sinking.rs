//! Card 9-80: a stack of eight boxes hit from above presses its bottom box into the floor and lets
//! it back out within the run. Measured on 2026-12-04 (release, 240 steps, the lowest centre of a
//! body over the floor; it rests at 0.5 m, the floor's top is at 0). Cause, seen in traces and not
//! pinned by a test: after the hit the boxes of the column carry the downward speed for tens of
//! steps (100 to 200 m/s after a hit at 400 m/s) and the contact solver drains it slowly down a
//! column of nine bodies; it happens below the follow limit of the time of impact (60 m/s) too, so
//! it is the solver's convergence, not the time of impact. The owner's choice (option 1): no engine
//! change, the sinking is pinned and the settings are measured.
//!
//! The scene is chaotic: moving the hitter's start by a hundredth of a millimetre can change the
//! depth by 0.15 m. So every pin is the worst case over nine start points 0.05 mm apart
//! ([`STARTS`] each side). Measured over 41 points 0.01 mm apart from 30 to 200 m/s (worst deepest centre): by default
//! box 0.149, capsule 0.167, sphere 0.208; with 16 sub-steps 0.411, 0.446 and 0.313; with
//! `STIFF_CONTACTS` 0.426, 0.352 and 0.199. Both help the box and the capsule; neither helps the
//! sphere reliably (at 59 m/s its worst is 0.313 with 16 sub-steps and 0.280 with the preset against
//! 0.408 by default). Above 200 m/s no setting tried holds every form (card 9-88). These are
//! observations, not promises.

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
/// Hit speeds below which the sinking is pinned (m/s): from half the follow limit to 200.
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

fn sub_steps(count: u32) -> d3::SolverConfig {
    d3::SolverConfig {
        sub_steps: count,
        ..d3::SolverConfig::DEFAULT
    }
}

#[test]
fn by_default_a_stack_hit_at_100_m_s_presses_its_bottom_box_into_the_floor_and_lets_it_back_out()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): deepest 0.283 (box), 0.262 (capsule), 0.377 (sphere); at the end 0.490.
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
    // Measured (worst of 9): 0.149 (box at 200 m/s).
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
    // Measured (worst of 9): 0.422 (box at 200 m/s), 0.466 (capsule); by default 0.149, 0.167.
    let [the_box, capsule, _] = forms();
    for (name, hitter) in [the_box, capsule] {
        for speed in SLOW_HITS {
            let (deepest, _) = sinking(&hitter, speed, sub_steps(MANY_SUB_STEPS))?;
            assert!(deepest > 0.375, "{name} at {speed}: deepest {deepest}");
        }
    }
    Ok(())
}

#[test]
fn neither_more_sub_steps_nor_stiff_contacts_keep_a_stack_hit_by_a_sphere_at_59_m_s_up_better()
-> Result<(), PhysicsError> {
    // Measured (worst of 9): 0.408 by default, 0.317 with 16 sub-steps, 0.340 with the preset.
    let [_, _, (_, sphere)] = forms();
    let (default, _) = sinking(&sphere, 59.0, d3::SolverConfig::DEFAULT)?;
    let (more, _) = sinking(&sphere, 59.0, sub_steps(MANY_SUB_STEPS))?;
    let (stiff, _) = sinking(&sphere, 59.0, d3::SolverConfig::STIFF_CONTACTS)?;
    assert!(more < default, "16 sub-steps {more}, default {default}");
    assert!(stiff < default, "stiff {stiff}, default {default}");
    Ok(())
}
