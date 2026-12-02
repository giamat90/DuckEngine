//! Card 9-67: `D3::gap_ahead` is the step of the conservative advancement of the time of impact
//! (card 9-59): a body moved along its way by the gap it returns must not have gone into the other
//! shape, for every pair of shapes. Checked over seeded random poses and ways (the bodies start
//! apart, aimed near each other), by stepping the body along its way up to the gap and looking for
//! an overlap. Before card 9-67 a box against a box broke it (9 of about 390 hits, up to 0.17 m):
//! the box-box manifold reports the gap of its clipped points, which can be wider than the shapes.

use base::math::{Quat, Vec3};
use physics::core::{Dim, PhysicsError, Placed};
use physics::d3::{self, D3, Shape3};

/// Poses and ways tried per ordered pair of shapes.
const CASES: u32 = 150;
/// How far ahead the gap is looked for.
const LIMIT: f32 = 3.0;
/// The steps by which the way up to the gap is searched for an overlap: an overlap thinner than this
/// along the way can be missed (the error of card 9-67 was up to 0.17 m).
const PROBE_STEP: f32 = 0.02;
/// An overlap deeper than this counts (rounding of the narrowphase).
const DEPTH: f32 = 1.0e-4;
/// The gap may reach this far into the other shape: rounding of the narrowphase near contact.
const SLACK: f32 = 0.002;

/// A seeded xorshift generator: the cases are the same in every run.
struct Seeded(u64);

impl Seeded {
    /// A number in `0..1` with 16 bits.
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let top = u16::try_from(self.0 >> 48).unwrap_or(0);
        f32::from(top) / 65536.0
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.next()
    }

    /// A unit vector of a direction drawn evenly (a point drawn in the cube, kept when it is
    /// inside the ball and not too near its centre).
    fn unit(&mut self) -> Vec3 {
        std::iter::repeat_with(|| {
            Vec3::new(
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            )
        })
        .find_map(|v| {
            let inside = (0.01..=1.0).contains(&v.length_squared());
            v.normalized().filter(|_| inside)
        })
        .unwrap_or(Vec3::X)
    }

    fn rotation(&mut self) -> Quat {
        let axis = self.unit();
        Quat::from_axis_angle(axis, self.range(0.0, std::f32::consts::TAU))
            .unwrap_or(Quat::IDENTITY)
    }
}

fn shapes() -> Result<Vec<(&'static str, Shape3)>, PhysicsError> {
    let mut corners = Vec::new();
    for x in [-0.5_f32, 0.5] {
        for (y, z) in [(-0.3_f32, -0.4_f32), (-0.3, 0.4), (0.3, -0.4), (0.3, 0.4)] {
            corners.push(Vec3::new(x, y, z));
        }
    }
    let wedge = [
        Vec3::new(-0.5, 0.0, -0.4),
        Vec3::new(0.5, 0.0, -0.4),
        Vec3::new(0.0, 0.6, -0.4),
        Vec3::new(-0.5, 0.0, 0.4),
        Vec3::new(0.5, 0.0, 0.4),
        Vec3::new(0.0, 0.6, 0.4),
    ];
    Ok(vec![
        ("sphere", Shape3::Sphere { radius: 0.4 }),
        (
            "box",
            Shape3::Box {
                half_extents: Vec3::new(0.5, 0.1, 0.4),
            },
        ),
        (
            "capsule",
            Shape3::Capsule {
                half_height: 0.4,
                radius: 0.2,
            },
        ),
        ("hull box", Shape3::Hull(d3::Hull::new(&corners)?)),
        ("wedge", Shape3::Hull(d3::Hull::new(&wedge)?)),
    ])
}

fn overlaps(a: &Placed<D3>, b: &Placed<D3>) -> bool {
    D3::collide(a, b, 0.0).is_some_and(|m| m.active().iter().any(|p| p.separation < -DEPTH))
}

/// The ways of `moving` tried against `other`: (start, rotation, way, rotation of the other).
fn cases(seeded: &mut Seeded) -> Vec<(Vec3, Quat, Vec3, Quat)> {
    (0..CASES)
        .map(|_| {
            let other = seeded.rotation();
            let way = seeded.unit();
            let back = seeded.range(1.2, 2.5);
            let aim = Vec3::new(
                seeded.range(-0.5, 0.5),
                seeded.range(-0.5, 0.5),
                seeded.range(-0.5, 0.5),
            );
            (aim + way * -back, seeded.rotation(), way, other)
        })
        .collect()
}

/// Whether `moving` meets `other` on its way before it has gone `gap` (less the slack).
fn meets_before(moving: &Placed<D3>, other: &Placed<D3>, way: Vec3, gap: f32) -> bool {
    let end = (gap - SLACK).max(0.0);
    let mut at = 0.0_f32;
    loop {
        let here = at.min(end);
        let moved = Placed::new(moving.shape, moving.position + way * here, moving.rotation);
        if overlaps(&moved, other) {
            return true;
        }
        if here >= end {
            return false;
        }
        at += PROBE_STEP;
    }
}

/// The cases of `a` moving at `b` in which the body moved by the gap ahead went into the other.
fn broken(a: &Shape3, b: &Shape3, seeded: &mut Seeded) -> Vec<Vec3> {
    cases(seeded)
        .into_iter()
        .filter_map(|(start, rotation, way, turned)| {
            let moving = Placed::new(*a, start, rotation);
            let other = Placed::new(*b, Vec3::ZERO, turned);
            if overlaps(&moving, &other) {
                return None;
            }
            let (gap, _) = D3::gap_ahead(&moving, &other, way, LIMIT)?;
            meets_before(&moving, &other, way, gap).then_some(start)
        })
        .collect()
}

#[test]
fn a_body_moved_by_the_gap_ahead_has_not_gone_into_the_other_shape() -> Result<(), PhysicsError> {
    let list = shapes()?;
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let pairs = list
        .iter()
        .flat_map(|first| list.iter().map(move |second| (first, second)));
    let mut found = Vec::new();
    for ((first, a), (second, b)) in pairs {
        for start in broken(a, b, &mut seeded) {
            found.push(format!("{first} -> {second} from {start:?}"));
        }
    }
    assert!(found.is_empty(), "{} cases: {found:?}", found.len());
    Ok(())
}
