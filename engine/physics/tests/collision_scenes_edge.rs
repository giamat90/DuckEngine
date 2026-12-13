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

use base::math::{Quat, Vec2, Vec3};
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
    /// The distance between the centres of two bodies of the row at the start ([`SPACING`]).
    spacing: f32,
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
        x += row.spacing;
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
        x += row.spacing;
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
        spacing: SPACING,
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
fn chains_of_boxes_at_ordinary_fast_speeds_step_in_2d_and_in_3d() -> Result<(), PhysicsError> {
    // Card 9-72 moved the row of four boxes, ratio 3, in 3D: refused at its second step, for spin
    // beyond the bound after the third box hits the lightest off its centre. Card 9-105 (friction
    // in the push between moving bodies) cured it: it steps, as the others do.
    for (links, ratio) in CHAINS {
        let [flat, solid] = both(row(Form::Boxy, links, ratio, 1250.0))?;
        assert!(flat.refused.is_none(), "2D {links} links, ratio {ratio}");
        assert_eq!(solid.refused, None, "3D {links} links, ratio {ratio}");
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
/// one is. (In 3D the row of four boxes at 1250 m/s was refused when the third box spun the
/// fourth, and either of those was the cure; since card 9-105 it steps, see
/// `chains_of_boxes_at_ordinary_fast_speeds_step_in_2d_and_in_3d`.)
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

#[test]
fn destroying_a_body_of_the_offending_contact_lets_the_world_step_again() -> Result<(), PhysicsError>
{
    assert_eq!(after_destroying2(1)?, Ok(()));
    assert_eq!(after_destroying2(2)?, Ok(()));
    Ok(())
}

#[test]
fn destroying_the_fast_first_body_does_not_cure_the_refusal() -> Result<(), PhysicsError> {
    assert_eq!(after_destroying2(0)?, Err(PhysicsError::Diverged));
    Ok(())
}

/// Card 9-72: in the 3D row, the first body that passed through the one ahead of it in
/// [`STEPS`] steps (the two changed order along the row and their shapes overlapped on the way),
/// and whether a step was refused. Bodies that change order while passing beside each other are
/// not counted. Card 9-77 made the test of the overlap use the exact shapes: two balls overlap when their centres
/// come closer than one metre; two cubes when no axis of the separating-axis test parts them at
/// one of [`SAMPLES`] poses along the step (card 9-72 took one metre for both, which misses cubes
/// that touch corner first with their centres up to 1.73 m apart). Card 9-129: an overlap counts
/// from [`PASS_DEPTH`] deep (a pair that rests 12 mm into each other after tumbling beside its
/// neighbour is a contact). The cubes are sampled, so an overlap shorter than a step over
/// [`SAMPLES`] can be missed.
fn passes_through(row: Row) -> Result<(Option<usize>, bool), PhysicsError> {
    let mut world = row3(row)?;
    let mut before = poses(&world);
    for _ in 0..STEPS {
        if world.step(DT).is_err() {
            return Ok((None, true));
        }
        let now = poses(&world);
        let through = (1..now.len()).find(|&i| {
            now[i].0.x < now[i - 1].0.x
                && overlapped(row.form, [before[i - 1], now[i - 1]], [before[i], now[i]])
        });
        if through.is_some() {
            return Ok((through, false));
        }
        before = now;
    }
    Ok((None, false))
}

/// Where every body of `world` is and how it is turned, in body order.
fn poses(world: &d3::World) -> Vec<(Vec3, Quat)> {
    world
        .iter()
        .map(|(_, body)| (body.position(), body.rotation()))
        .collect()
}

/// Poses of a step at which two cubes are tested for overlap.
const SAMPLES: u16 = 400;

/// How deep two bodies of `form` must overlap, in metres, to count as one that went through the
/// other (card 9-129, a twentieth of the side): the pair 3-4 of the row of eight at 450 m/s and
/// 0.98 m swaps its order along x by tumbling beside its neighbour and rests 12 mm into it, which
/// is a contact, not a pass-through (card 9-121); the pairs that the sweep of card 9-129 flags overlap by 0.13 m and
/// more.
const PASS_DEPTH: f32 = 0.05;

/// Whether two bodies of `form` that moved from the first to the second pose of `a` and of `b` in
/// the same time overlapped on the way by more than [`PASS_DEPTH`].
fn overlapped(form: Form, a: [(Vec3, Quat); 2], b: [(Vec3, Quat); 2]) -> bool {
    match form {
        Form::Round => 1.0 - closest(a[0].0, a[1].0, b[0].0, b[1].0) > PASS_DEPTH,
        Form::Boxy => (0..=SAMPLES).any(|sample| {
            let t = f32::from(sample) / f32::from(SAMPLES);
            overlap_depth(between(a, t), between(b, t)) > PASS_DEPTH
        }),
    }
}

/// The pose a fraction `t` of the way from the first to the second of `pose`.
fn between(pose: [(Vec3, Quat); 2], t: f32) -> (Vec3, Quat) {
    let [(from, turn_from), (to, turn_to)] = pose;
    let turn = turn_from.nlerp(turn_to, t).unwrap_or(turn_to);
    (from + (to - from) * t, turn)
}

/// How deep two unit cubes at these poses overlap, in metres (negative: apart): over the axes of
/// the separating-axis test (the three face normals of each and the nine cross products), the
/// smallest of the two reaches added minus the distance of the centres along the axis.
fn overlap_depth(a: (Vec3, Quat), b: (Vec3, Quat)) -> f32 {
    let axes_of = |turn: Quat| [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| turn.rotate(axis));
    let (faces_a, faces_b) = (axes_of(a.1), axes_of(b.1));
    let crossed = faces_a
        .iter()
        .flat_map(|&first| faces_b.map(|second| first.cross(second)))
        .filter_map(Vec3::normalized);
    let reach =
        |faces: &[Vec3; 3], axis: Vec3| faces.iter().map(|f| 0.5 * f.dot(axis).abs()).sum::<f32>();
    let apart = b.0 - a.0;
    faces_a
        .into_iter()
        .chain(faces_b)
        .chain(crossed)
        .map(|axis| reach(&faces_a, axis) + reach(&faces_b, axis) - apart.dot(axis).abs())
        .fold(f32::INFINITY, f32::min)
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
fn two_cubes_turned_corner_to_corner_overlap_with_their_centres_more_than_a_metre_apart() {
    // Card 9-77: the test of card 9-72 (centres closer than one metre) misses these.
    let turned =
        Quat::from_axis_angle(Vec3::Z, std::f32::consts::FRAC_PI_4).unwrap_or(Quat::IDENTITY);
    let still = (Vec3::ZERO, Quat::IDENTITY);
    // A cube turned by 45 degrees reaches 0.707 m along x: 1.15 m apart, the two overlap.
    let near = (Vec3::new(1.15, 0.0, 0.0), turned);
    assert!(overlapped(Form::Boxy, [still, still], [near, near]));
    assert!(closest(still.0, still.0, near.0, near.0) > 1.0);
    // 1.25 m apart they do not, and two straight cubes 1.01 m apart do not either.
    assert!(overlap_depth(still, (Vec3::new(1.25, 0.0, 0.0), turned)) <= 0.0);
    assert!(overlap_depth(still, (Vec3::new(1.01, 0.0, 0.0), Quat::IDENTITY)) <= 0.0);
    // A cube that crosses another within a step overlaps it on the way, though both ends are apart.
    let crossing = [
        (Vec3::new(-2.0, 0.0, 0.0), Quat::IDENTITY),
        (Vec3::new(2.0, 0.0, 0.0), Quat::IDENTITY),
    ];
    assert!(overlapped(Form::Boxy, crossing, [still, still]));
}

#[test]
fn two_cubes_that_rest_12_mm_into_each_other_are_not_a_pass_through() {
    // Card 9-129: the pair 3-4 of the row of eight at 450 m/s, 0.98 m ends beside each other and
    // 12 mm deep (card 9-121); the neighbours of the row keep a gap. An overlap of that size is a
    // contact at rest, not a body that went through the other.
    let at = |x: f32| (Vec3::new(x, 0.0, 0.0), Quat::IDENTITY);
    assert!(!overlapped(
        Form::Boxy,
        [at(0.0), at(0.0)],
        [at(0.988), at(0.988)]
    ));
    assert!(!overlapped(
        Form::Round,
        [at(0.0), at(0.0)],
        [at(0.988), at(0.988)]
    ));
    // A tenth of the side deep is one.
    assert!(overlapped(
        Form::Boxy,
        [at(0.0), at(0.0)],
        [at(0.9), at(0.9)]
    ));
    assert!(overlapped(
        Form::Round,
        [at(0.0), at(0.0)],
        [at(0.9), at(0.9)]
    ));
}

/// Whether a row of eight unit boxes hit at 450 m/s, `spacing` metres between centres, has a body
/// that passes through the one ahead of it in [`STEPS`] steps ([`passes_through`]).
fn eight_boxes_pass_through(spacing: f32) -> Result<bool, PhysicsError> {
    let hit = Row {
        spacing,
        ..row(Form::Boxy, 8, 1.0, 450.0)
    };
    let (through, refused) = passes_through(hit)?;
    assert!(!refused, "spacing {spacing}: refused");
    Ok(through.is_some())
}

#[test]
fn a_row_of_eight_boxes_hit_at_450_m_s_does_not_pass_through_itself_at_spacings_near_0_9()
-> Result<(), PhysicsError> {
    // Card 9-104: `no_body_of_a_row_passes_through_the_one_ahead_of_it_at_any_followed_speed` pins
    // the spacing 0.9 m, a point at which the row held. Over
    // 0.80 to 1.00 m in steps of 5 mm eleven spacings passed through (0.875 to 0.890, 0.905,
    // 0.910, 0.925 to 0.935, 0.990, 0.995). The cause: a body held back by its time of impact
    // against a fast one was no longer looked at by a slow neighbour that began the step inside
    // it, which then ran on into it. Held bodies are now looked at by the others in the rounds
    // after, and these six no longer pass through; card 9-105 added the five spacings that card
    // 9-107 traced (0.875, 0.88, 0.885, 0.99, 0.995). Card 9-129 added 0.98: the pair that made it
    // a pass-through (bodies 3 and 4, their order along x swapped by tumbling beside each other)
    // rests 12 mm into each other (card 9-121), under [`PASS_DEPTH`]. It was the one spacing of
    // 0.80 to 1.00 m in steps of 5 mm that card 9-105 left, pinned as a known limit until then.
    for spacing in [
        0.875, 0.88, 0.885, 0.89, 0.905, 0.91, 0.925, 0.93, 0.935, 0.98, 0.99, 0.995,
    ] {
        assert!(!eight_boxes_pass_through(spacing)?, "spacing {spacing}");
    }
    Ok(())
}

/// Whether a row of six unit boxes hit at `speed`, `spacing` metres between centres, has a body that
/// passes through the one ahead of it in [`STEPS`] steps ([`passes_through`]).
fn six_boxes_pass_through(spacing: f32, speed: f32) -> Result<bool, PhysicsError> {
    let hit = Row {
        spacing,
        ..row(Form::Boxy, 6, 1.0, speed)
    };
    let (through, refused) = passes_through(hit)?;
    assert!(!refused, "spacing {spacing}: refused");
    Ok(through.is_some())
}

#[test]
fn a_row_of_six_boxes_hit_at_700_m_s_does_not_pass_through_itself_at_0_80_m()
-> Result<(), PhysicsError> {
    // Card 9-116: in step 7 two bodies held at fraction 0 (tumbling, 0.43 m apart in x) were run
    // through by the body behind them (252 m/s, 4.2 m in the step): a later round left a pair that
    // the rounds before had put across each other and ended in touch to its contact.
    assert!(!six_boxes_pass_through(0.80, 700.0)?);
    Ok(())
}

#[test]
fn a_row_of_eight_boxes_hit_at_1000_m_s_does_not_pass_through_itself_at_0_98_m()
-> Result<(), PhysicsError> {
    // Card 9-116: the same rule cured the third pass-through of the sweep of card 9-109 (8 boxes,
    // 1000 m/s, 0.98 m); the 450 m/s row at 0.98 m is in the list above since card 9-129.
    let hit = Row {
        spacing: 0.98,
        ..row(Form::Boxy, 8, 1.0, 1000.0)
    };
    let (through, refused) = passes_through(hit)?;
    assert!(!refused);
    assert!(through.is_none());
    Ok(())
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

/// Where a body is and how it is turned.
type Pose = (Vec3, Quat);

/// Counts a step for every body of `world` that goes faster than 60 m/s and stays within 0.1 mm of
/// where it was (`poses`, before and after the step), zeroes the others, and gives the largest
/// count.
fn count_still(world: &d3::World, counts: &mut [u32], poses: (&[Pose], &[Pose])) -> u32 {
    let (before, now) = poses;
    for (i, (_, body)) in world.iter().enumerate() {
        let still = (now[i].0 - before[i].0).length() < 1.0e-4;
        let fast = body.linear_velocity().length() > 60.0;
        counts[i] = if still && fast { counts[i] + 1 } else { 0 };
    }
    counts.iter().copied().max().unwrap_or(0)
}

/// The most steps in a row of [`STEPS`] in which some neighbouring pair of the row is at least
/// `deep` metres inside each other (card 9-133), and the most steps in a row in which some body
/// that goes faster than 60 m/s stays within 0.1 mm of where it was.
fn stuck_runs(row: Row, deep: f32) -> Result<(u32, u32), PhysicsError> {
    let mut world = row3(row)?;
    let mut before = poses(&world);
    let (mut inside, mut inside_most) = (0_u32, 0_u32);
    let mut frozen = vec![0_u32; usize::try_from(row.links).unwrap_or(0)];
    let mut frozen_most = 0_u32;
    for _ in 0..STEPS {
        world.step(DT)?;
        let now = poses(&world);
        let depth = (1..now.len())
            .map(|i| overlap_depth(now[i - 1], now[i]))
            .fold(f32::NEG_INFINITY, f32::max);
        inside = if depth >= deep { inside + 1 } else { 0 };
        inside_most = inside_most.max(inside);
        frozen_most = frozen_most.max(count_still(&world, &mut frozen, (&before, &now)));
        before = now;
    }
    Ok((inside_most, frozen_most))
}

#[test]
fn a_pair_that_parts_at_its_contact_point_is_not_held_inside_each_other_for_steps_on_end()
-> Result<(), PhysicsError> {
    // Card 9-133 (from cards 9-123 and 9-130): in a row of four boxes hit at 450 m/s, 0.98 m, the
    // pair 1-2 began each step inside the other and its centres closed, so the time of impact held
    // it back to a hundredth of its way, but the two turned so that their contact point parted
    // (the parting push found nothing to part), so it stayed held, 0.13 to 0.72 m deep, for seven
    // steps with its speeds unchanged. At 250 m/s and 0.91 m a pair stayed 0.99 m deep for 38.
    let cases = [
        (4, 450.0, 0.98),
        (4, 250.0, 0.91),
        (4, 700.0, 0.98),
        (4, 1000.0, 1.0),
        (6, 450.0, 1.0),
        (6, 250.0, 0.88),
        (8, 700.0, 1.0),
    ];
    let mut stuck = Vec::new();
    for (links, speed, spacing) in cases {
        let hit = Row {
            spacing,
            ..row(Form::Boxy, links, 1.0, speed)
        };
        let (inside, frozen) = stuck_runs(hit, 0.3)?;
        if inside >= 6 || frozen >= 8 {
            stuck.push(format!(
                "{links} boxes, {speed} m/s, {spacing} m: {inside} steps deep in a row, {frozen} in place"
            ));
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
    Ok(())
}
