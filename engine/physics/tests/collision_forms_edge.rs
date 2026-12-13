//! Card 8-58: the speed edge on what cards 8-51 and 8-52 left untried: hits between different
//! forms, a hull of 32 corners and an irregular hull, spin about x and y, friction at a hull, taller
//! stacks, and a cell whose edge is not monotone. Measured on 2026-11-21 in 3D (release scan,
//! steps of 50 m/s and 50 rad/s, bodies 0.9 m apart, 30 steps) and pinned at a few points as
//! observations, not promises; every pinned speed keeps 100 m/s or more from the first refused one
//! in the scan. The exact edge of a cell may differ on another machine; a pin that moves is a
//! finding to report, not a bound to loosen. Card 8-94: the prisms were first scanned in a frame
//! that `Hull::new` had chosen by rounding; they are now in the frame of their points (a corner
//! faces the other body) and the pins of the 24- and 32-corner prisms are re-measured there.
//! Card 9-66 (the bounce goes over the contact points four times, 2026-12-02) moved four pins,
//! scanned again in the same steps: the prisms are refused head-on from 1200 and 1550 with no
//! friction and 2450 and 3250 with friction 0.5; the hull of eight corners is refused by spin
//! about y only in narrow windows near the largest given spin; the capsules at 30 degrees step at
//! 2000 (refused only at 1350 in a scan from 900 to 2500 in steps of 25); the box hit off the line
//! is refused from
//! 2100 with no friction and 2850 with friction 0.5 (36% apart). The 13 to 25% below is the
//! finding of card 8-58 and was not measured again after card 9-66.
//!
//! What the numbers say: hits between different forms are refused from 900 to 4900 m/s (never in
//! some cells), the lowest 900 at ratio 1000 (not pinned: a knife edge, card 8-96); the prisms of 24 and 32 corners are refused head-on
//! with no friction from 1200 and 1550 m/s, the box is not; spin about x or y does not refuse a
//! capsule or a box, and refuses the hull of the 8 corners of a box about y only in windows from
//! 925 rad/s (a square prism turned 45 degrees is not refused by spin at all); friction moves the
//! edge of a hit off the line by 13 to 25%; stacks of 12 and 16 are never refused.

use base::dmath::sin_cos;
use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3;

const DT: f32 = 1.0 / 60.0;
const STEPS: u32 = 30;
const GAP: f32 = 0.9;
const FRICTION: f32 = 0.5;
const OFFSET: f32 = 0.4;
const HEAVY: f32 = 1000.0;
const FRICTIONS: [f32; 3] = [0.0, 0.5, 3.0];
const MAX_PAIRS: u32 = 256;
/// The stack scene: steps run, floor half width, side offset of the thrown body, clamp limits.
const STACK_STEPS: u32 = 240;
const FLOOR_HALF_WIDTH: f32 = 20.0;
const STACK_SIDE: f32 = 0.05;
const CLAMP_LINEAR: f32 = 500.0;
const CLAMP_ANGULAR: f32 = 50.0;

#[derive(Clone, Copy, Debug)]
enum Form {
    Sphere,
    Box,
    Capsule,
    /// A hull of 8 corners (a box shape).
    Hull8,
    /// A square prism turned 45 degrees about y (its corners on the axes), 8 corners.
    Diamond,
    /// A 12-sided prism: 24 corners.
    Prism12,
    /// A 16-sided prism: 32 corners, the most a hull has.
    Prism16,
    /// A hull of 11 points of no symmetry.
    Irregular,
}

const FORMS: [Form; 8] = [
    Form::Sphere,
    Form::Box,
    Form::Capsule,
    Form::Hull8,
    Form::Diamond,
    Form::Prism12,
    Form::Prism16,
    Form::Irregular,
];

const IRREGULAR: [[f32; 3]; 11] = [
    [-0.6, -0.4, -0.3],
    [0.7, -0.5, -0.2],
    [0.5, -0.3, 0.6],
    [-0.5, -0.5, 0.5],
    [-0.3, 0.6, -0.1],
    [0.2, 0.5, 0.3],
    [0.0, 0.8, 0.0],
    [0.6, 0.1, 0.0],
    [-0.7, 0.0, 0.1],
    [0.1, -0.7, 0.1],
    [0.3, 0.0, -0.6],
];

/// The corners of a prism of height one with `sides` sides of circumradius `radius`.
fn prism(sides: u8, radius: f32) -> Vec<Vec3> {
    let mut points = Vec::new();
    for side in 0..sides {
        let (sin, cos) = sin_cos(f32::from(side) * std::f32::consts::TAU / f32::from(sides));
        for y in [-0.5, 0.5] {
            points.push(Vec3::new(radius * cos, y, radius * sin));
        }
    }
    points
}

/// The 8 corners of the unit box.
fn unit_box_corners() -> Vec<Vec3> {
    let mut points = Vec::new();
    for x in [-0.5, 0.5] {
        for y in [-0.5, 0.5] {
            points.extend([-0.5, 0.5].map(|z| Vec3::new(x, y, z)));
        }
    }
    points
}

fn hull(points: &[Vec3]) -> Result<d3::Shape3, PhysicsError> {
    d3::Hull::new(points).map(d3::Shape3::Hull)
}

fn shape(form: Form) -> Result<d3::Shape3, PhysicsError> {
    match form {
        Form::Sphere => Ok(d3::Shape3::Sphere { radius: 0.5 }),
        Form::Box => Ok(d3::Shape3::Box {
            half_extents: Vec3::splat(0.5),
        }),
        Form::Capsule => Ok(d3::Shape3::Capsule {
            half_height: 0.5,
            radius: 0.5,
        }),
        Form::Hull8 => hull(&unit_box_corners()),
        Form::Diamond => hull(&prism(4, 0.7)),
        Form::Prism12 => hull(&prism(12, 0.5)),
        Form::Prism16 => hull(&prism(16, 0.5)),
        Form::Irregular => {
            let points: Vec<Vec3> = IRREGULAR
                .iter()
                .map(|p| Vec3::new(p[0], p[1], p[2]))
                .collect();
            hull(&points)
        }
    }
}

fn world(max_bodies: u32, gravity: Vec3, clamp: bool) -> Result<d3::World, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies,
        gravity,
        max_pairs: MAX_PAIRS,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: MAX_PAIRS,
        max_joints: 0,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver: d3::SolverConfig::DEFAULT,
        sleep: d3::SleepConfig::DISABLED,
    })?;
    if clamp {
        world.set_speed_policy(d3::SpeedPolicy::Clamp {
            linear: CLAMP_LINEAR,
            angular: CLAMP_ANGULAR,
        })?;
    }
    Ok(world)
}

/// A body of `thrown` form and density `ratio` thrown at `speed` along x at a body of `target`
/// form 0.9 m away and `offset` metres off the line. `spin` is the angular velocity of the thrown
/// body.
#[derive(Clone, Copy)]
struct Hit {
    thrown: Form,
    target: Form,
    ratio: f32,
    speed: f32,
    offset: f32,
    spin: Vec3,
    friction: f32,
}

impl Hit {
    fn new(thrown: Form, target: Form, ratio: f32, speed: f32) -> Self {
        Self {
            thrown,
            target,
            ratio,
            speed,
            offset: 0.0,
            spin: Vec3::ZERO,
            friction: FRICTION,
        }
    }

    /// Whether the world steps 30 times without a refusal.
    fn steps(self) -> Result<bool, PhysicsError> {
        let mut world = world(4, Vec3::ZERO, false)?;
        world.create_body(&d3::BodyDesc {
            linear_velocity: Vec3::new(self.speed, 0.0, 0.0),
            angular_velocity: self.spin,
            density: self.ratio,
            friction: self.friction,
            restitution: 1.0,
            ..d3::BodyDesc::new(d3::BodyKind::Dynamic, Vec3::ZERO, shape(self.thrown)?)
        })?;
        world.create_body(&d3::BodyDesc {
            friction: self.friction,
            restitution: 1.0,
            ..d3::BodyDesc::new(
                d3::BodyKind::Dynamic,
                Vec3::new(GAP, self.offset, 0.0),
                shape(self.target)?,
            )
        })?;
        Ok((0..STEPS).all(|_| world.step(DT).is_ok()))
    }
}

#[test]
fn every_pair_of_forms_steps_at_700_metres_per_second_head_on_and_off_the_line()
-> Result<(), PhysicsError> {
    // The four cells: ratio 1 or 1000, on the line or 0.4 off.
    let cells = [(1.0, 0.0), (1.0, OFFSET), (HEAVY, 0.0), (HEAVY, OFFSET)];
    let pairs = FORMS.into_iter().flat_map(|a| FORMS.map(|b| (a, b)));
    for ((thrown, target), (ratio, offset)) in pairs.flat_map(|p| cells.map(|c| (p, c))) {
        let hit = Hit {
            offset,
            ..Hit::new(thrown, target, ratio, 700.0)
        };
        assert!(
            hit.steps()?,
            "{thrown:?} at {target:?}, ratio {ratio}, {offset} off"
        );
    }
    Ok(())
}

#[test]
fn the_edges_between_forms_that_hold_over_variants_are_950_to_1250_at_ratio_1000()
-> Result<(), PhysicsError> {
    // The capsule at the hull of 32 corners (first refused 900 head-on as built) is not pinned: it
    // is a knife edge, with the corners of the prism multiplied by 1 +- 1e-6 it is not refused up to
    // 2000 (card 8-93, 6 of 6 draws; card 8-96). First refused speed in the scan: an irregular hull at
    // a turned square prism 1150 (900 before card 8-94, in the frame that rounding had chosen), a
    // sphere at a hull of 24 corners 0.4 off 950, an irregular hull at itself 1250.
    let refused = |thrown, target, offset, speed| -> Result<bool, PhysicsError> {
        let hit = Hit {
            offset,
            ..Hit::new(thrown, target, HEAVY, speed)
        };
        Ok(!hit.steps()?)
    };
    assert!(refused(Form::Irregular, Form::Diamond, 0.0, 1300.0)?);
    assert!(refused(Form::Sphere, Form::Prism12, OFFSET, 1100.0)?);
    assert!(refused(Form::Irregular, Form::Irregular, 0.0, 1400.0)?);
    Ok(())
}

#[test]
fn a_sphere_head_on_at_ratio_1_is_never_refused_by_a_sphere_a_box_or_a_capsule()
-> Result<(), PhysicsError> {
    for target in [Form::Sphere, Form::Box, Form::Capsule] {
        let hit = Hit::new(Form::Sphere, target, 1.0, 4900.0);
        assert!(hit.steps()?, "at {target:?}");
    }
    let capsules = Hit::new(Form::Capsule, Form::Capsule, HEAVY, 4500.0);
    assert!(capsules.steps()?, "two capsules at ratio 1000, 4500");
    Ok(())
}

/// Whether a head-on hit at 2500 m/s with ratio 1000 and the given spin is refused.
fn spinning_is_refused(form: Form, spin: Vec3, friction: f32) -> Result<bool, PhysicsError> {
    let hit = Hit {
        spin,
        friction,
        ..Hit::new(form, form, HEAVY, 2500.0)
    };
    Ok(!hit.steps()?)
}

#[test]
fn spin_of_1000_about_x_or_y_does_not_refuse_a_capsule_or_a_box() -> Result<(), PhysicsError> {
    // The hull of 24 corners was in this list; with a corner facing the other body (card 8-94) the
    // hit at 2500 m/s alone refuses it with no friction (from 1250), so spin says nothing there.
    let spins = [Vec3::X * 1000.0, Vec3::Y * 1000.0];
    for form in [Form::Capsule, Form::Box] {
        for (friction, spin) in FRICTIONS.into_iter().flat_map(|f| spins.map(|s| (f, s))) {
            assert!(
                !spinning_is_refused(form, spin, friction)?,
                "{form:?}, {spin:?}, friction {friction}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_hull_of_eight_corners_steps_with_a_spin_of_850_about_y_and_1000_about_x()
-> Result<(), PhysicsError> {
    // Scan in steps of 25 (card 9-66; before it refused about y from about 750 at every friction):
    // about y it is refused only from 925 to 975 with no friction, at 1000 with friction 3 and not
    // at all with friction 0.5, so the refusals are knife edges near the largest given spin and
    // are not pinned; about x nothing is refused. The pin keeps three scan steps from 925.
    let about =
        |axis: Vec3, turn: f32, friction| spinning_is_refused(Form::Hull8, axis * turn, friction);
    for friction in FRICTIONS {
        assert!(
            !about(Vec3::Y, 850.0, friction)?,
            "y 850, friction {friction}"
        );
        assert!(
            !about(Vec3::X, 1000.0, friction)?,
            "x 1000, friction {friction}"
        );
    }
    Ok(())
}

#[test]
fn the_prisms_of_24_and_32_corners_are_refused_head_on_at_2300_with_no_friction_and_not_with_friction_half()
-> Result<(), PhysicsError> {
    // Edge in the scan, ratio 1000, a corner facing the other body (card 9-66): with friction 0
    // 1200 (24 corners) and 1550 (32 corners), with friction 0.5 2450 and 3250; the box is not
    // refused head-on at any friction. Card 8-94 found 1250, 1600, 2650 and 3400 and pinned 2500,
    // which the prism of 24 corners with friction 0.5 now passes; before card 8-94 the prism of 24
    // corners was not refused and that of 32 corners was refused from 2050: the frame `Hull::new`
    // chose (reviews/8-67.md).
    let refused = |form, friction| -> Result<bool, PhysicsError> {
        Ok(!Hit {
            friction,
            ..Hit::new(form, form, HEAVY, 2300.0)
        }
        .steps()?)
    };
    for form in [Form::Prism12, Form::Prism16] {
        assert!(refused(form, 0.0)?, "{form:?}");
        assert!(!refused(form, FRICTION)?, "{form:?}, friction {FRICTION}");
    }
    assert!(!refused(Form::Box, 0.0)?);
    Ok(())
}

#[test]
fn friction_moves_the_edge_of_a_box_hit_off_the_line_from_about_2100_to_about_2850()
-> Result<(), PhysicsError> {
    // The edges were 1850 and 2450 before card 9-66 (scanned again in `collision_offline_friction`).
    // Why: card 8-92, `collision_offline_friction.rs` (the spin of the struck body, which friction lowers).
    let off_the_line = |friction| Hit {
        offset: OFFSET,
        friction,
        ..Hit::new(Form::Box, Form::Box, 1.0, 2200.0)
    };
    assert!(!off_the_line(0.0).steps()?, "friction 0 at 2200");
    assert!(off_the_line(FRICTION).steps()?, "friction 0.5 at 2200");
    Ok(())
}

/// A capsule of density 1000 thrown at 30 degrees at a capsule that moves against it, 0.4 off the
/// line (both at `speed`).
fn capsules_at_an_angle(speed: f32) -> Result<bool, PhysicsError> {
    let mut world = world(4, Vec3::ZERO, false)?;
    let (sin, cos) = sin_cos(30.0_f32.to_radians());
    world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(speed * cos, speed * sin, 0.0),
        density: HEAVY,
        friction: FRICTION,
        restitution: 1.0,
        ..d3::BodyDesc::new(d3::BodyKind::Dynamic, Vec3::ZERO, shape(Form::Capsule)?)
    })?;
    world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(-speed, 0.0, 0.0),
        friction: FRICTION,
        restitution: 1.0,
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(GAP, OFFSET, 0.0),
            shape(Form::Capsule)?,
        )
    })?;
    Ok((0..STEPS).all(|_| world.step(DT).is_ok()))
}

#[test]
fn two_capsules_at_30_degrees_step_at_1000_2000_and_2500() -> Result<(), PhysicsError> {
    // In the scan from 900 to 2500 in steps of 25 (card 9-66) this cell is refused at 1350 only.
    // Before card 9-66 it was refused at 1350, stepped from 1375 to 1425 and was refused again
    // from 1450, so 2000 was a refused pin. The single refused point is a knife edge, not pinned.
    for speed in [1000.0, 2000.0, 2500.0] {
        assert!(capsules_at_an_angle(speed)?, "{speed}");
    }
    Ok(())
}

/// `boxes` boxes on a floor, a body of density five of `form` on top moving down at `speed`. The
/// lowest height of any dynamic body after 240 steps, or `None` when a step was refused or a body
/// is not finite (`f32::min` would skip a NaN).
fn stack_hit(boxes: u8, form: Form, speed: f32, clamp: bool) -> Result<Option<f32>, PhysicsError> {
    let mut world = stack_scene(boxes, form, speed, clamp)?;
    for _ in 0..STACK_STEPS {
        if world.step(DT).is_err() {
            return Ok(None);
        }
    }
    let heights: Vec<f32> = world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic)
        .map(|(_, body)| body.position().y)
        .collect();
    let lowest = heights.iter().copied().fold(f32::MAX, f32::min);
    Ok(heights.iter().all(|y| y.is_finite()).then_some(lowest))
}

/// `boxes` boxes on a floor, a body of density five on top moving down at `speed`.
fn stack_scene(boxes: u8, form: Form, speed: f32, clamp: bool) -> Result<d3::World, PhysicsError> {
    let mut world = world(32, d3::STANDARD_GRAVITY, clamp)?;
    world.create_body(&d3::BodyDesc::new(
        d3::BodyKind::Static,
        Vec3::new(0.0, -1.0, 0.0),
        d3::Shape3::Box {
            half_extents: Vec3::new(FLOOR_HALF_WIDTH, 1.0, FLOOR_HALF_WIDTH),
        },
    ))?;
    for level in 0..boxes {
        world.create_body(&d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(0.0, 0.5 + f32::from(level), 0.0),
            shape(Form::Box)?,
        ))?;
    }
    world.create_body(&d3::BodyDesc {
        linear_velocity: Vec3::new(0.0, -speed, 0.0),
        density: 5.0,
        ..d3::BodyDesc::new(
            d3::BodyKind::Dynamic,
            Vec3::new(STACK_SIDE, f32::from(boxes) + 0.95, 0.0),
            shape(form)?,
        )
    })?;
    Ok(world)
}

/// The lowest centre of a dynamic body of `world` that is over the floor (a body knocked beyond
/// the edge of the floor falls past it and is not counted), or `None` when a body is not finite.
fn lowest_over_the_floor(world: &d3::World) -> Option<f32> {
    let centres = world
        .iter()
        .filter(|(_, body)| body.kind() == d3::BodyKind::Dynamic)
        .map(|(_, body)| body.position());
    centres
        .map(|at| (at.x.is_finite() && at.y.is_finite() && at.z.is_finite()).then_some(at))
        .try_fold(f32::MAX, |lowest, at| {
            let at = at?;
            let over = at.x.abs() < FLOOR_HALF_WIDTH && at.z.abs() < FLOOR_HALF_WIDTH;
            Some(if over { lowest.min(at.y) } else { lowest })
        })
}

/// [`stack_scene`] run for 240 steps: the lowest centre of a body over the floor at the end of any
/// step, or `None` when a step is refused or a body is not finite. A body wholly inside the floor
/// has its centre below -0.5.
fn deepest_in_the_floor(
    boxes: u8,
    form: Form,
    speed: f32,
    clamp: bool,
) -> Result<Option<f32>, PhysicsError> {
    let mut world = stack_scene(boxes, form, speed, clamp)?;
    let mut deepest = f32::MAX;
    for _ in 0..STACK_STEPS {
        if world.step(DT).is_err() {
            return Ok(None);
        }
        let Some(lowest) = lowest_over_the_floor(&world) else {
            return Ok(None);
        };
        deepest = deepest.min(lowest);
    }
    Ok(Some(deepest))
}

const STACK_FORMS: [Form; 5] = [
    Form::Box,
    Form::Capsule,
    Form::Prism12,
    Form::Prism16,
    Form::Irregular,
];

#[test]
fn stacks_of_12_and_16_boxes_are_never_refused_when_hit_at_any_speed() -> Result<(), PhysicsError> {
    let cases = [12, 16]
        .into_iter()
        .flat_map(|n| STACK_FORMS.map(|f| (n, f)));
    for (boxes, form) in cases {
        for speed in [10.0, 400.0, 1000.0, 4900.0] {
            assert!(
                stack_hit(boxes, form, speed, false)?.is_some(),
                "{boxes} boxes, {form:?} at {speed}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_stack_of_12_or_16_hit_at_10_metres_per_second_stays_on_the_floor() -> Result<(), PhysicsError>
{
    for boxes in [12, 16] {
        for form in STACK_FORMS {
            let lowest = stack_hit(boxes, form, 10.0, false)?;
            assert!(
                lowest.is_some_and(|y| y > 0.4),
                "{boxes}, {form:?}: {lowest:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_taller_stack_hit_at_4900_ends_tens_of_metres_below_the_floor_at_most_and_the_clamp_bounds_the_fall()
-> Result<(), PhysicsError> {
    // Card 9-72 replaced `a_taller_stack_hit_at_4900_ends_far_below_the_floor_and_the_clamp_bounds_
    // the_fall`: with the time of impact following the hitting body, the lowest body ends 67.8 m
    // (box), 53.6 m (prism of 16) and 106.8 m (irregular hull) below the floor, where all three
    // ended 19666 m below before; under the clamp every body stays above it (2061 m below before).
    // A body below the floor now has been knocked beyond its edge and falls past it (card 9-75:
    // none goes through it, `no_body_of_a_taller_stack_hit_at_any_speed_is_ever_wholly_in_the_floor`).
    // Card 9-90: with friction in the push that parts the hitting body from the floor, under the
    // clamp a body of the prism of 16 and one of the irregular hull are knocked beyond the edge
    // too and end 23.3 and 23.6 m below it (at z = 39.0 and 45.9, the floor reaches 20), so under
    // the clamp every body over the floor stays above it at every step (lowest centres 0.058 and
    // 0.396 m, 0.085 and 0.500 m before the card).
    for form in [Form::Box, Form::Prism16, Form::Irregular] {
        let free = stack_hit(12, form, 4900.0, false)?;
        let clamped = stack_hit(12, form, 4900.0, true)?;
        let over = deepest_in_the_floor(12, form, 4900.0, true)?;
        assert!(free.is_some_and(|y| y > -200.0), "{form:?} free {free:?}");
        assert!(
            clamped.is_some_and(|y| y > -200.0),
            "{form:?} clamped {clamped:?}"
        );
        assert!(
            over.is_some_and(|y| y > 0.0),
            "{form:?} clamped, over the floor {over:?}"
        );
    }
    Ok(())
}

#[test]
fn no_body_of_a_taller_stack_hit_at_any_speed_is_ever_wholly_in_the_floor()
-> Result<(), PhysicsError> {
    // Card 9-75: the bodies that end below the floor were knocked beyond its edge. Over the floor
    // a body sinks into it at most to its centre 0.04 m below the top (a prism of 16 on 12 boxes at
    // 400 m/s) and 0.31 m below under the clamp (a box on 12 boxes at 400 m/s), and comes back out
    // (card 9-80); none is ever wholly in it (centre below -0.5). A refused step or a body that is
    // not finite fails the test.
    let cases = [12, 16]
        .into_iter()
        .flat_map(|n| STACK_FORMS.map(|f| (n, f)))
        .flat_map(|(n, f)| [400.0, 1000.0, 4900.0].map(|speed| (n, f, speed)));
    for (boxes, form, speed) in cases {
        for clamp in [false, true] {
            let deepest = deepest_in_the_floor(boxes, form, speed, clamp)?;
            assert!(
                deepest.is_some_and(|y| y > -0.5),
                "{boxes}, {form:?} at {speed}, clamp {clamp}: centre {deepest:?}"
            );
        }
    }
    Ok(())
}
