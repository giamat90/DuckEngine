//! Card 9-96: [`Dim::shallower_than`], the cheap test that rules a pair out before the depth of
//! the time of impact. It may say false for a pair that is shallow, never true for a pair that is
//! deeper than the limit twice over (the property is checked on seeded random pairs of every
//! shape, thin ones and nested ones included, at several scales).

use base::math::{Quat, Vec3};
use base::rng::Pcg32;
use physics::core::{Dim, Placed};
use physics::d3::{D3, Hull, Shape3};

type Placed3 = Placed<D3>;

const LIMIT: f32 = 0.01;

fn unit_box_at(x: f32, y: f32, z: f32) -> Placed3 {
    Placed::new(
        Shape3::Box {
            half_extents: Vec3::splat(0.5),
        },
        Vec3::new(x, y, z),
        Quat::IDENTITY,
    )
}

#[test]
fn two_boxes_in_touch_are_shallower_than_the_limit() {
    assert!(D3::shallower_than(
        &unit_box_at(0.0, 0.0, 0.0),
        &unit_box_at(1.0, 0.0, 0.0),
        LIMIT
    ));
}

#[test]
fn two_boxes_far_apart_are_shallower_than_the_limit() {
    assert!(D3::shallower_than(
        &unit_box_at(0.0, 0.0, 0.0),
        &unit_box_at(5.0, 3.0, -2.0),
        LIMIT
    ));
}

#[test]
fn an_overlap_of_the_limit_is_shallower_and_a_little_more_is_not() {
    let first = unit_box_at(0.0, 0.0, 0.0);
    // The boxes overlap by 0.25 on every axis: not shallower than 0.01, shallower than 0.5.
    let second = unit_box_at(0.75, 0.75, 0.75);
    assert!(!D3::shallower_than(&first, &second, LIMIT));
    assert!(D3::shallower_than(&first, &second, 0.5));
    // The overlap on x is exactly 0.25 (all powers of two): the limit itself counts.
    assert!(D3::shallower_than(&first, &second, 0.25));
    assert!(!D3::shallower_than(&first, &second, 0.249));
}

#[test]
fn the_shallowest_axis_decides() {
    // Overlap 0.25 on x, 1.0 on y and z: shallow on x alone is enough, on whichever axis it is.
    let first = unit_box_at(0.0, 0.0, 0.0);
    assert!(D3::shallower_than(
        &first,
        &unit_box_at(0.75, 0.0, 0.0),
        0.3
    ));
    assert!(D3::shallower_than(
        &first,
        &unit_box_at(0.0, 0.75, 0.0),
        0.3
    ));
    assert!(D3::shallower_than(
        &first,
        &unit_box_at(0.0, 0.0, 0.75),
        0.3
    ));
}

#[test]
fn a_thin_plate_through_the_middle_of_a_box_is_not_shallower_than_the_limit() {
    // The plate is 4 mm thick: its span along y lies inside the box's, so the overlap of the spans
    // is the plate's thickness, but the way to part them is half a box (card 9-96, found by the
    // independent review: the depth of this pair is 0.5).
    let plate = Placed::new(
        Shape3::Box {
            half_extents: Vec3::new(0.5, 0.002, 0.5),
        },
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let needle = Placed::new(
        Shape3::Capsule {
            half_height: 0.5,
            radius: 0.003,
        },
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let block = unit_box_at(0.0, 0.0, 0.0);
    for thin in [plate, needle] {
        assert!(D3::depth(&thin, &block) > 0.4);
        assert!(!D3::shallower_than(&thin, &block, LIMIT));
        assert!(!D3::shallower_than(&block, &thin, LIMIT));
    }
}

#[test]
fn a_thin_plate_beside_a_box_in_touch_is_shallower_than_the_limit() {
    let plate = Placed::new(
        Shape3::Box {
            half_extents: Vec3::new(0.5, 0.002, 0.5),
        },
        Vec3::new(0.0, 0.502, 0.0),
        Quat::IDENTITY,
    );
    assert!(D3::shallower_than(
        &plate,
        &unit_box_at(0.0, 0.0, 0.0),
        LIMIT
    ));
}

#[test]
fn a_pair_inside_each_other_is_not_shallower_than_the_limit() {
    let first = unit_box_at(0.0, 0.0, 0.0);
    assert!(!D3::shallower_than(&first, &first, LIMIT));
}

#[test]
fn a_pair_with_a_position_that_is_not_a_number_is_not_ruled_out() {
    let first = unit_box_at(0.0, 0.0, 0.0);
    assert!(!D3::shallower_than(
        &first,
        &unit_box_at(f32::NAN, 0.0, 0.0),
        LIMIT
    ));
}

#[test]
fn a_thin_box_and_a_box_that_is_not_a_number_are_not_ruled_out() {
    // A position that is not a number must not be left out of the comparison: the thin box alone
    // would be shallower than the limit on every axis.
    let thin = Placed::new(
        Shape3::Box {
            half_extents: Vec3::splat(0.001),
        },
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let broken = unit_box_at(f32::NAN, f32::NAN, f32::NAN);
    assert!(!D3::shallower_than(&thin, &broken, LIMIT));
    assert!(!D3::shallower_than(&broken, &thin, LIMIT));
}

#[test]
fn a_pair_with_a_shape_larger_than_the_checked_size_is_not_ruled_out() {
    // The tolerances of the manifold grow with the size of the shapes, and the scan checks the
    // bound up to shapes 16 m across: a larger one is left to the depth (the review of card 9-96
    // found capsules and hulls 32 m across and more that were ruled out deeper than the margin).
    let wide = |half: f32, x: f32| {
        Placed::new(
            Shape3::Box {
                half_extents: Vec3::new(half, 0.5, 0.5),
            },
            Vec3::new(x, 1.0, 0.0),
            Quat::IDENTITY,
        )
    };
    let small = unit_box_at(0.0, 0.0, 0.0);
    // In touch along y: ruled out up to 16 m across, not beyond.
    assert!(D3::shallower_than(&small, &wide(8.0, 0.0), LIMIT));
    assert!(!D3::shallower_than(&small, &wide(8.25, 0.0), LIMIT));
    assert!(!D3::shallower_than(&wide(8.25, 0.0), &small, LIMIT));
}

#[test]
fn a_box_at_infinity_is_not_ruled_out_either() {
    // Its span is apart from any other, so only the check of the boxes keeps it out: a world that
    // is not finite is for the depth to say.
    let first = unit_box_at(0.0, 0.0, 0.0);
    let far = unit_box_at(f32::INFINITY, 0.0, 0.0);
    assert!(!D3::shallower_than(&first, &far, LIMIT));
    assert!(!D3::shallower_than(&far, &first, LIMIT));
}

#[test]
fn a_dimension_that_does_not_take_the_card_rules_nothing_out() {
    use base::math::Vec2;
    use physics::d2::{D2, Rot2, Shape2};
    let at = |x: f32| {
        Placed::<D2>::new(
            Shape2::Circle { radius: 0.5 },
            Vec2::new(x, 0.0),
            Rot2::IDENTITY,
        )
    };
    assert!(!D2::shallower_than(&at(0.0), &at(50.0), LIMIT));
}

fn unit(rng: &mut Pcg32) -> f32 {
    rng.next_f32() * 2.0 - 1.0
}

fn random_rotation(rng: &mut Pcg32) -> Quat {
    let axis = Vec3::new(unit(rng), unit(rng), unit(rng));
    let angle = unit(rng) * 3.0;
    axis.normalized()
        .and_then(|axis| Quat::from_axis_angle(axis, angle))
        .unwrap_or(Quat::IDENTITY)
}

/// A length between 0.2 and 0.8 times `scale`, one time in four a thin one (1 to 21 mm times
/// `scale`: thinner than the limits, so a thin shape lies inside the span of another).
fn length(rng: &mut Pcg32, scale: f32) -> f32 {
    let thin = rng.below(4).unwrap_or(0) == 0;
    scale
        * if thin {
            0.001 + 0.02 * rng.next_f32()
        } else {
            0.2 + 0.6 * rng.next_f32()
        }
}

/// Which side of its centre a corner of a box is on along `bit` (-1 or 1).
fn side(corner: u32, bit: u32) -> f32 {
    if (corner >> bit) & 1 == 1 { 1.0 } else { -1.0 }
}

fn random_hull(rng: &mut Pcg32, scale: f32) -> Shape3 {
    let points: Vec<Vec3> = (0..8)
        .map(|corner| {
            Vec3::new(
                side(corner, 0) * length(rng, scale),
                side(corner, 1) * length(rng, scale),
                side(corner, 2) * length(rng, scale),
            )
        })
        .collect();
    Hull::new(&points).map_or(
        Shape3::Sphere {
            radius: 0.5 * scale,
        },
        Shape3::Hull,
    )
}

fn random_shape(rng: &mut Pcg32, scale: f32) -> Shape3 {
    match rng.below(4).unwrap_or(0) {
        0 => Shape3::Sphere {
            radius: length(rng, scale),
        },
        1 => Shape3::Capsule {
            half_height: length(rng, scale),
            radius: length(rng, scale) * 0.5,
        },
        2 => Shape3::Box {
            half_extents: Vec3::new(length(rng, scale), length(rng, scale), length(rng, scale)),
        },
        _ => random_hull(rng, scale),
    }
}

fn random_pair(rng: &mut Pcg32, scale: f32) -> (Placed3, Placed3) {
    let mut place = |reach: f32| {
        Placed::new(
            random_shape(rng, scale),
            Vec3::new(unit(rng), unit(rng), unit(rng)) * reach * scale,
            random_rotation(rng),
        )
    };
    (place(0.0), place(1.2))
}

/// How many of 20,000 random pairs `shallower_than` rules out at `limit` and how many it does not
/// rule out that are deeper than twice the limit; fails at the first pair ruled out that is deeper.
fn scan(limit: f32, scale: f32) -> (u32, u32) {
    let mut rng = Pcg32::new(996, 1);
    let (mut ruled_out, mut deep_enough) = (0, 0);
    for _ in 0..20_000 {
        let (first, second) = random_pair(&mut rng, scale);
        let depth = D3::depth(&first, &second);
        let ruled = D3::shallower_than(&first, &second, limit);
        assert!(
            !ruled || depth <= 2.0 * limit,
            "depth {depth} for a pair ruled out at {limit}, scale {scale}: {:?} {:?}",
            first.position,
            second.position
        );
        ruled_out += u32::from(ruled);
        deep_enough += u32::from(!ruled && depth > 2.0 * limit);
    }
    (ruled_out, deep_enough)
}

/// Scans `limit` at `scale`: up to the checked size the scene tests both sides (many pairs are
/// ruled out and many are deep); beyond it (a shape of 0.8 times the scale is half the width)
/// nearly none is ruled out, which is the point.
fn scan_and_count(limit: f32, scale: f32) {
    let (ruled_out, deep_enough) = scan(limit, scale);
    if scale <= 10.0 {
        assert!(
            ruled_out > 1_000,
            "ruled out at {limit}, {scale}: {ruled_out}"
        );
        assert!(
            deep_enough > 1_000,
            "deep at {limit}, {scale}: {deep_enough}"
        );
    }
}

#[test]
fn a_pair_ruled_out_is_never_deeper_than_twice_the_limit() {
    for limit in [0.001, LIMIT, 0.05] {
        for scale in [0.3, 1.0, 10.0, 20.0, 50.0] {
            scan_and_count(limit, scale);
        }
    }
}
