//! Card 8-48: the collision scenes that `collision_speed_edge.rs` (card 8-47) did not try:
//! chains of three and four bodies, boxes, and contacts that carry spin. Measured on 2026-11-20 and
//! pinned here in 2D and 3D, as observations of a solver that resolves all contacts of a step
//! together (not as promises).
//!
//! What was found: a chain of spheres does not amplify a speed (the peak stays below twice the
//! starting speed, for three and four links); boxes are healthy up to the speeds and spins of a
//! normal scene, and are refused only at the top of the given range, where a box that spins at the
//! largest given spin hits a much lighter one at rest, or a short chain of boxes moves at the
//! largest given speed. Card 9-66 moved one pin in 3D: the heavy spinning box at 1000 m/s now steps a
//! hair under the spin bound (not pinned), and is refused from 4000. Card 9-69 did the same in 2D: the
//! heavy spinning box now steps there from 750 to 4750 m/s.
//!
//! Card 9-72 (the time of impact follows every speed, and a row no longer passes through itself)
//! moved the 3D rows: a chain of spheres now amplifies a speed as an elastic cascade does (the
//! heaviest first, each next lighter: up to `(2r/(r+1))` per link), never beyond it, and is refused
//! where that cascade would pass the speed bound; a row of four boxes at 1250 m/s is refused at its
//! second step for spin (an off-centre hit on the lightest box, card 9-70), and the chain of three
//! boxes at the largest given speed now steps in 3D, while the row of four is refused at once.

use base::math::{Vec2, Vec3};
use physics::core::PhysicsError;
use physics::{d2, d3};

const DT: f32 = 1.0 / 60.0;
const STEPS: u32 = 40;
/// Neighbours of radius or half side 0.5 whose centres are 0.9 apart overlap a little, so a
/// contact exists in the first step (the engine has no continuous collision detection).
const SPACING: f32 = 0.9;

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Round,
    Boxy,
}

/// A row of `links` bodies, the first moving right at `speed` with `spin`, each next one
/// `ratio` times lighter and at rest; all elastic.
#[derive(Clone, Copy)]
struct Row {
    form: Form,
    links: u32,
    ratio: f32,
    speed: f32,
    spin: f32,
}

/// What a run shows: the largest linear and angular speed seen after a successful step, and the
/// step that was refused, if any.
struct Seen {
    linear: f32,
    angular: f32,
    refused: Option<(u32, PhysicsError)>,
}

/// The density of the first, heaviest body: `ratio` to the power of `links - 1`, by repeated
/// multiplication (the power functions of `f32` are banned in this crate).
fn heaviest(row: Row) -> f32 {
    (1..row.links).fold(1.0, |density, _| density * row.ratio)
}

fn row2(row: Row) -> Result<d2::World, PhysicsError> {
    let mut world = d2::World::new(d2::WorldConfig {
        max_bodies: 8,
        gravity: Vec2::ZERO,
        max_pairs: 64,
        broadphase_margin: d2::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 0,
        speculative_margin: d2::DEFAULT_SPECULATIVE_MARGIN,
        solver: d2::SolverConfig::DEFAULT,
        sleep: d2::SleepConfig::DISABLED,
    })?;
    let (mut density, mut x) = (heaviest(row), 0.0);
    for link in 0..row.links {
        let first = link == 0;
        let shape = match row.form {
            Form::Round => d2::Shape2::Circle { radius: 0.5 },
            Form::Boxy => d2::Shape2::Box {
                half_extents: Vec2::new(0.5, 0.5),
            },
        };
        world.create_body(&d2::BodyDesc {
            linear_velocity: Vec2::new(if first { row.speed } else { 0.0 }, 0.0),
            angular_velocity: if first { row.spin } else { 0.0 },
            density,
            restitution: 1.0,
            ..d2::BodyDesc::new(d2::BodyKind::Dynamic, Vec2::new(x, 0.0), shape)
        })?;
        density /= row.ratio;
        x += SPACING;
    }
    Ok(world)
}

fn row3(row: Row) -> Result<d3::World, PhysicsError> {
    let mut world = d3::World::new(d3::WorldConfig {
        max_bodies: 8,
        gravity: Vec3::ZERO,
        max_pairs: 64,
        broadphase_margin: d3::DEFAULT_BROADPHASE_MARGIN,
        max_manifolds: 64,
        max_joints: 0,
        speculative_margin: d3::DEFAULT_SPECULATIVE_MARGIN,
        solver: d3::SolverConfig::DEFAULT,
        sleep: d3::SleepConfig::DISABLED,
    })?;
    let (mut density, mut x) = (heaviest(row), 0.0);
    for link in 0..row.links {
        let first = link == 0;
        let shape = match row.form {
            Form::Round => d3::Shape3::Sphere { radius: 0.5 },
            Form::Boxy => d3::Shape3::Box {
                half_extents: Vec3::new(0.5, 0.5, 0.5),
            },
        };
        world.create_body(&d3::BodyDesc {
            linear_velocity: Vec3::new(if first { row.speed } else { 0.0 }, 0.0, 0.0),
            angular_velocity: Vec3::new(0.0, 0.0, if first { row.spin } else { 0.0 }),
            density,
            restitution: 1.0,
            ..d3::BodyDesc::new(d3::BodyKind::Dynamic, Vec3::new(x, 0.0, 0.0), shape)
        })?;
        density /= row.ratio;
        x += SPACING;
    }
    Ok(world)
}

fn run2(row: Row) -> Result<Seen, PhysicsError> {
    let mut world = row2(row)?;
    let mut seen = Seen {
        linear: 0.0,
        angular: 0.0,
        refused: None,
    };
    for step in 0..STEPS {
        if let Err(error) = world.step(DT) {
            seen.refused = Some((step, error));
            break;
        }
        for (_, body) in world.iter() {
            seen.linear = seen.linear.max(body.linear_velocity().length());
            seen.angular = seen.angular.max(body.angular_velocity().abs());
        }
    }
    Ok(seen)
}

fn run3(row: Row) -> Result<Seen, PhysicsError> {
    let mut world = row3(row)?;
    let mut seen = Seen {
        linear: 0.0,
        angular: 0.0,
        refused: None,
    };
    for step in 0..STEPS {
        if let Err(error) = world.step(DT) {
            seen.refused = Some((step, error));
            break;
        }
        for (_, body) in world.iter() {
            seen.linear = seen.linear.max(body.linear_velocity().length());
            seen.angular = seen.angular.max(body.angular_velocity().length());
        }
    }
    Ok(seen)
}

/// The same row in 2D and in 3D.
fn both(row: Row) -> Result<[Seen; 2], PhysicsError> {
    Ok([run2(row)?, run3(row)?])
}

fn row(form: Form, links: u32, ratio: f32, speed: f32) -> Row {
    Row {
        form,
        links,
        ratio,
        speed,
        spin: 0.0,
    }
}

const CHAINS: [(u32, f32); 4] = [(3, 3.0), (3, 10.0), (4, 3.0), (4, 10.0)];

/// The peak speed an elastic row of `links` spheres, each `ratio` times lighter than the one
/// before it, can reach from `speed`: one two-body bounce per link, `2 ratio / (ratio + 1)` each.
fn cascade(links: u32, ratio: f32, speed: f32) -> f32 {
    (1..links).fold(speed, |reached, _| reached * 2.0 * ratio / (ratio + 1.0))
}

#[test]
fn a_chain_of_spheres_amplifies_a_speed_no_more_than_an_elastic_cascade() -> Result<(), PhysicsError>
{
    // Card 9-72 replaced `a_chain_of_spheres_does_not_amplify_a_speed_beyond_a_two_body_bounce`:
    // in 3D the row now carries the cascade, so the peak passed twice the starting speed (2.55 at
    // three links, ratio 10, 1250 m/s; the cascade is 3.31). 2D is as it was.
    for (links, ratio) in CHAINS {
        let flat = run2(row(Form::Round, links, ratio, d2::MAX_GIVEN_SPEED))?;
        assert!(flat.refused.is_none(), "2D {links} links, ratio {ratio}");
        assert!(
            flat.linear < 2.0 * d2::MAX_GIVEN_SPEED,
            "2D {links}, {ratio}"
        );
    }
    let cases = CHAINS.into_iter().flat_map(|(links, ratio)| {
        [1250.0, d2::MAX_GIVEN_SPEED].map(|speed| (links, ratio, speed))
    });
    for (links, ratio, speed) in cases {
        let most = cascade(links, ratio, speed);
        let seen = run3(row(Form::Round, links, ratio, speed))?;
        assert!(
            seen.linear <= most,
            "{links}, {ratio}, {speed}: {} of {most}",
            seen.linear
        );
        assert!(
            seen.refused.is_none() || most > d2::MAX_SPEED,
            "{links} links, ratio {ratio}, {speed} m/s: refused below the bound ({most})"
        );
    }
    Ok(())
}

#[test]
fn chains_of_boxes_at_ordinary_fast_speeds_step_in_2d_and_in_3d_but_four_at_ratio_3()
-> Result<(), PhysicsError> {
    // Card 9-72 moved the row of four boxes, ratio 3, in 3D: refused at its second step, for spin
    // beyond the bound after the third box hits the lightest off its centre (speeds below 2207 m/s
    // and 76 rad/s before it). The others step, as before.
    for (links, ratio) in CHAINS {
        let [flat, solid] = both(row(Form::Boxy, links, ratio, 1250.0))?;
        assert!(flat.refused.is_none(), "2D {links} links, ratio {ratio}");
        let expected = ((links, ratio) == (4, 3.0)).then_some((1, PhysicsError::Diverged));
        assert_eq!(solid.refused, expected, "3D {links} links, ratio {ratio}");
    }
    Ok(())
}

#[test]
fn a_chain_of_three_boxes_at_the_largest_given_speed_is_refused_at_the_second_step_in_2d()
-> Result<(), PhysicsError> {
    // Card 9-72: in 3D the chain of three now steps (peak 8951 m/s, below the bound) and the row
    // of four is refused at once.
    let [flat, solid] = both(row(Form::Boxy, 3, 3.0, d2::MAX_GIVEN_SPEED))?;
    assert_eq!(flat.refused, Some((1, PhysicsError::Diverged)));
    assert!(
        flat.linear < d2::MAX_SPEED,
        "the step before: {}",
        flat.linear
    );
    assert_eq!(solid.refused, None);
    assert!(solid.linear < d2::MAX_SPEED, "3D peak {}", solid.linear);
    let four = run3(row(Form::Boxy, 4, 3.0, d2::MAX_GIVEN_SPEED))?;
    assert_eq!(four.refused, Some((0, PhysicsError::Diverged)));
    Ok(())
}

#[test]
fn a_heavy_box_spinning_at_half_the_largest_given_spin_hits_a_light_one_and_steps()
-> Result<(), PhysicsError> {
    let spin = d2::MAX_GIVEN_SPIN / 2.0;
    for ratio in [100.0, 1000.0] {
        let hit = Row {
            spin,
            ..row(Form::Boxy, 2, ratio, 1000.0)
        };
        for seen in both(hit)? {
            assert!(seen.refused.is_none(), "ratio {ratio}");
        }
    }
    Ok(())
}

/// The other way round (a ratio below one makes each next body heavier): a light box spinning at
/// the largest given spin that hits a far heavier one at rest steps at every speed tried.
#[test]
fn a_light_box_spinning_at_the_largest_given_spin_hits_a_heavy_one_at_rest_and_steps()
-> Result<(), PhysicsError> {
    for speed in [500.0, 1000.0, 2500.0] {
        let hit = Row {
            spin: d2::MAX_GIVEN_SPIN,
            ..row(Form::Boxy, 2, 0.001, speed)
        };
        for seen in both(hit)? {
            assert!(seen.refused.is_none(), "speed {speed}");
        }
    }
    Ok(())
}

#[test]
fn a_heavy_box_spinning_at_the_largest_given_spin_hits_a_light_one_steps_in_2d_and_is_refused_in_3d_at_5000()
-> Result<(), PhysicsError> {
    // Card 9-66 (the 3D bounce goes over the contact points four times, 2026-12-02): at 1000 m/s
    // the 3D scene now steps with its fastest spin a hair under the bound (1998 of 2000), a knife
    // edge that is not pinned; in the scan (250 to 5000) 3D is refused at 500, steps from 1000 to
    // 3000 and is refused at 4000 and 5000. Card 9-69 (the same in 2D): in the scan (250 to 5000,
    // steps of 250) 2D is refused only at 500 and 5000, single points that are not pinned; it
    // steps from 750 to 4750 (before card 9-69 it was refused at 1000).
    let hit = |speed| Row {
        spin: d2::MAX_GIVEN_SPIN,
        ..row(Form::Boxy, 2, 1000.0, speed)
    };
    for speed in [1000.0, 2500.0] {
        let [flat, _] = both(hit(speed))?;
        assert!(flat.refused.is_none(), "2D at {speed}");
    }
    let [_, solid] = both(hit(d3::MAX_GIVEN_SPEED))?;
    assert_eq!(
        solid.refused.map(|(_, error)| error),
        Some(PhysicsError::Diverged),
        "3D at the largest given speed"
    );
    Ok(())
}

#[test]
fn spheres_that_spin_at_the_largest_given_spin_do_not_gain_spin_from_a_hit()
-> Result<(), PhysicsError> {
    let hit = Row {
        spin: d2::MAX_GIVEN_SPIN,
        ..row(Form::Round, 2, 1000.0, 2500.0)
    };
    for seen in both(hit)? {
        assert!(seen.refused.is_none());
        let spin = d2::MAX_GIVEN_SPIN;
        assert!(
            seen.angular > 0.9 * spin && seen.angular < 1.01 * spin,
            "{}",
            seen.angular
        );
    }
    Ok(())
}

/// Which body is destroyed matters: the error names none. In the refused chain of three boxes the
/// fast first body is not the cure (the other two already carry the speed and meet), the middle
/// one is. In 3D the row is four boxes at 1250 m/s (card 9-72: the chain of three now steps there),
/// refused when the third box spins the fourth: either of those is the cure, the first is not.
fn after_destroying2(which: usize) -> Result<Result<(), PhysicsError>, PhysicsError> {
    let mut world = row2(row(Form::Boxy, 3, 3.0, d2::MAX_GIVEN_SPEED))?;
    assert_eq!(world.step(DT), Ok(()));
    assert_eq!(world.step(DT), Err(PhysicsError::Diverged));
    let victim = world
        .iter()
        .map(|(handle, _)| handle)
        .nth(which)
        .ok_or(PhysicsError::StaleHandle)?;
    world.destroy_body(victim)?;
    Ok(world.step(DT))
}

fn after_destroying3(which: usize) -> Result<Result<(), PhysicsError>, PhysicsError> {
    let mut world = row3(row(Form::Boxy, 4, 3.0, 1250.0))?;
    assert_eq!(world.step(DT), Ok(()));
    assert_eq!(world.step(DT), Err(PhysicsError::Diverged));
    let victim = world
        .iter()
        .map(|(handle, _)| handle)
        .nth(which)
        .ok_or(PhysicsError::StaleHandle)?;
    world.destroy_body(victim)?;
    Ok(world.step(DT))
}

#[test]
fn destroying_a_body_of_the_offending_contact_lets_the_world_step_again() -> Result<(), PhysicsError>
{
    assert_eq!(after_destroying2(1)?, Ok(()));
    assert_eq!(after_destroying3(2)?, Ok(()));
    assert_eq!(after_destroying2(2)?, Ok(()));
    assert_eq!(after_destroying3(3)?, Ok(()));
    Ok(())
}

#[test]
fn destroying_the_fast_first_body_does_not_cure_the_refusal() -> Result<(), PhysicsError> {
    assert_eq!(after_destroying2(0)?, Err(PhysicsError::Diverged));
    assert_eq!(after_destroying3(0)?, Err(PhysicsError::Diverged));
    Ok(())
}

/// Card 9-72: in the 3D row, the first body that passed through the one ahead of it in
/// [`STEPS`] steps (the two changed order along the row and their centres came closer than one
/// metre on the way, where two of these unit balls or cubes touch whatever their turn), and whether
/// a step was refused. Bodies that change order while passing beside each other are not counted.
fn passes_through(row: Row) -> Result<(Option<usize>, bool), PhysicsError> {
    let mut world = row3(row)?;
    let mut before: Vec<Vec3> = world.iter().map(|(_, body)| body.position()).collect();
    for _ in 0..STEPS {
        if world.step(DT).is_err() {
            return Ok((None, true));
        }
        let now: Vec<Vec3> = world.iter().map(|(_, body)| body.position()).collect();
        let through = (1..now.len()).find(|&i| {
            now[i].x < now[i - 1].x && closest(before[i - 1], now[i - 1], before[i], now[i]) < 1.0
        });
        if through.is_some() {
            return Ok((through, false));
        }
        before = now;
    }
    Ok((None, false))
}

/// The closest two centres come while moving in a straight line from `a0` to `a1` and from `b0`
/// to `b1` in the same time.
fn closest(a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3) -> f32 {
    let (start, change) = (a0 - b0, (a1 - b1) - (a0 - b0));
    let along = change.dot(change);
    let t = if along > 0.0 {
        (-start.dot(change) / along).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (start + change * t).length()
}

#[test]
fn no_body_of_a_row_passes_through_the_one_ahead_of_it_at_any_followed_speed()
-> Result<(), PhysicsError> {
    // Card 9-72 (owner, 2026-12-03: fix the chains in this card): rows of four boxes passed through
    // themselves from 100 m/s with the cap of 180 m/s, longer rows from 60 m/s, and a row of three
    // from 450 once the cap was lifted. Four causes: a pair that began its step inside each other
    // was left to its contact; a later round did not search a body whose way ran across the
    // shortened path of one held back before it; a slow pair that began apart was left to a
    // contact made from the speeds at the start of the step; four rounds were too few for rows of
    // six to eight.
    let cases = [Form::Boxy, Form::Round]
        .into_iter()
        .flat_map(|form| (3..=8).map(move |links| (form, links)))
        .flat_map(|(form, links)| [1.0, 2.0, 3.0, 10.0].map(|ratio| (form, links, ratio)))
        .flat_map(|(form, links, ratio)| {
            [60.0, 100.0, 150.0, 250.0, 450.0, 1000.0, 2500.0]
                .map(|speed| (form, links, ratio, speed))
        });
    // A refused row ends its run, so it shows little; 18 of the 336 are refused within three
    // steps, all at 1000 m/s and above (independent review), so every slower row ran its 40 steps.
    for (form, links, ratio, speed) in cases {
        let (through, refused) = passes_through(row(form, links, ratio, speed))?;
        assert!(
            through.is_none(),
            "{links} links, ratio {ratio}, {speed} m/s: body {through:?} passed through"
        );
        assert!(
            !refused || speed >= 1000.0,
            "{links}, {ratio}, {speed} m/s: refused"
        );
    }
    Ok(())
}
