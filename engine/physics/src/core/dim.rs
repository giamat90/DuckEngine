//! The narrow dimension trait. It names only what differs between dimensions: the types of position,
//! angular quantities, orientation, inverse inertia and shape, and three operations (inverse inertia
//! applied to a torque, the orientation update, mass properties of a shape). Everything else (storage,
//! handles, the step loop, the hash) is written once in the generic core.
//!
//! Rule kept from physics.md section 4: specialise rather than branch on the dimension; there is no
//! `if D == 2` anywhere in the core.

use super::body::Body;
use super::bounds::Bounds;
use super::error::PhysicsError;
use super::hash::{HashBits, StateHasher};
use super::joint::JointShape;
use super::solver::ContactSolver;
use base::math::{Vec2, Vec3};
use std::fmt::Debug;
use std::ops::{Add, Mul};

/// How a push at a point turns a body ([`Dim::lever`], card 9-70): `r` is the way from the body's
/// centre to the point, `n` the unit normal of the push and `I` the body's inertia in the world.
pub struct Lever<D: Dim> {
    /// The change of angular velocity per unit of push: `I⁻¹ (r × n)`; zero for a body that
    /// cannot turn.
    pub turn: D::Ang,
    /// The speed along `n` that this change of turn gives the point per unit of push:
    /// `(r × n) · I⁻¹ (r × n)`, never below zero.
    pub reach: f32,
    /// The speed along `n` that the body's present turn gives the point: `n · (ω × r)`.
    pub spin_speed: f32,
}

impl<D: Dim> Clone for Lever<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Dim> Copy for Lever<D> {}

/// A number-like value the world stores: it can be zero (`Default`), checked for finiteness and
/// hashed.
pub trait Quantity: Copy + Default + HashBits + Send + Sync {
    /// True when every component is finite (neither NaN nor infinite).
    fn is_finite(&self) -> bool;
}

impl HashBits for f32 {
    fn write_bits(&self, hasher: &mut StateHasher) {
        hasher.write_f32(*self);
    }
}

impl Quantity for f32 {
    fn is_finite(&self) -> bool {
        f32::is_finite(*self)
    }
}

impl HashBits for Vec2 {
    fn write_bits(&self, hasher: &mut StateHasher) {
        hasher.write_f32(self.x);
        hasher.write_f32(self.y);
    }
}

impl Quantity for Vec2 {
    fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl HashBits for Vec3 {
    fn write_bits(&self, hasher: &mut StateHasher) {
        hasher.write_f32(self.x);
        hasher.write_f32(self.y);
        hasher.write_f32(self.z);
    }
}

impl Quantity for Vec3 {
    fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

/// A quantity with a size, so that "slower than" can be asked without a square root.
pub trait Magnitude {
    /// The square of the size: `x * x` for a scalar, the dot product with itself for a vector.
    fn length_squared(&self) -> f32;
}

impl Magnitude for f32 {
    fn length_squared(&self) -> f32 {
        *self * *self
    }
}

impl Magnitude for Vec2 {
    fn length_squared(&self) -> f32 {
        self.dot(*self)
    }
}

impl Magnitude for Vec3 {
    fn length_squared(&self) -> f32 {
        self.dot(*self)
    }
}

/// What a shape and a density give a dynamic body.
pub struct MassProperties<D: Dim> {
    /// Mass in kilograms, finite and above zero.
    pub mass: f32,
    /// Inverse of the moment of inertia (about the centre of mass), finite.
    pub inv_inertia: D::InvInertia,
}

// Written by hand: `#[derive]` would add the bound `D: Copy` (ADR-0018, Rust friction 3).
impl<D: Dim> Clone for MassProperties<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Dim> Copy for MassProperties<D> {}

/// A shape put in the world: what the narrowphase reads of a body.
pub struct Placed<D: Dim> {
    /// The shape, in the body frame.
    pub shape: D::Shape,
    /// Where the body's centre of mass is.
    pub position: D::Vec,
    /// How the body is turned.
    pub rotation: D::Rot,
}

// Written by hand: `#[derive]` would add the bound `D: Clone` (ADR-0018, Rust friction 3).
impl<D: Dim> Clone for Placed<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Dim> Copy for Placed<D> {}

impl<D: Dim> Placed<D> {
    /// A shape at `position`, turned by `rotation`.
    #[must_use]
    pub const fn new(shape: D::Shape, position: D::Vec, rotation: D::Rot) -> Self {
        Self {
            shape,
            position,
            rotation,
        }
    }
}

/// Everything that depends on the dimension.
pub trait Dim: Sized {
    /// Position, velocity, force, gravity.
    type Vec: Quantity + Magnitude + Add<Output = Self::Vec> + Mul<f32, Output = Self::Vec>;
    /// Angular velocity and torque (a scalar in 2D, a vector in 3D).
    type Ang: Quantity + Magnitude + Add<Output = Self::Ang> + Mul<f32, Output = Self::Ang>;
    /// Orientation. Its default is the identity.
    type Rot: Quantity;
    /// Inverse moment of inertia.
    type InvInertia: Quantity;
    /// The shape descriptor, plain data.
    type Shape: Copy + HashBits + Send + Sync;
    /// The axis-aligned box the broadphase stores.
    type Bounds: Bounds;
    /// What the narrowphase makes of two touching shapes: the contact normal and points.
    type Manifold: Copy + Debug + PartialEq + HashBits + Send + Sync;
    /// The contact solver of this dimension ([`FreeSolver`](super::FreeSolver) answers no contact).
    type Solver: ContactSolver<Self>;
    /// The kinds of joint of this dimension ([`NoJoint`](super::joint::NoJoint) for none).
    type Joint: JointShape;

    /// The angular acceleration a `torque` gives a body of inverse inertia `inv_inertia` at
    /// orientation `rot`.
    fn apply_inverse_inertia(
        rot: Self::Rot,
        inv_inertia: Self::InvInertia,
        torque: Self::Ang,
    ) -> Self::Ang;

    /// The angular velocity after `dt` seconds of the gyroscopic term, for a body at orientation
    /// `rot` with inverse principal inertia `inv_inertia` and angular velocity `spin` (card 8-26).
    /// The default is `spin`: a dimension with no such term (2D has one axis) keeps it.
    fn gyroscopic_spin(
        _rot: Self::Rot,
        _inv_inertia: Self::InvInertia,
        spin: Self::Ang,
        _dt: f32,
    ) -> Self::Ang {
        spin
    }

    /// The orientation of the principal axes of inertia of a body at orientation `rot` whose
    /// principal axes are turned by `frame` from the body frame (card 8-72). The default is `rot`:
    /// a dimension with one axis of rotation has nothing to turn.
    fn principal_rotation(rot: Self::Rot, _frame: Self::Rot) -> Self::Rot {
        rot
    }

    /// True when `frame` is the default (identity) frame, which the state hash leaves out. The
    /// default is true: a dimension that ignores the frame never writes it.
    fn is_default_frame(_frame: Self::Rot) -> bool {
        true
    }

    /// The distance, in metres, a body of linear velocity `velocity` moves in a step of `dt` seconds,
    /// which the broadphase adds to the box of the body and the contact reach adds to the speculative
    /// margin, so that a body that is faster than the margin per step meets what it is about to hit
    /// (card 9-52). The default is zero: a dimension that has not taken the card keeps the fixed
    /// margins and its pair lists and hashes are those of before.
    fn sweep(_velocity: Self::Vec, _dt: f32) -> f32 {
        0.0
    }

    /// The thinnest size of `shape`, in metres: a body that moves farther than this in one step can
    /// end the step on the far side of a shape that thin without ever having touched it, so the
    /// reach of [`Dim::sweep`] is used only past it (card 9-54), and the box of a body that moves
    /// more than the thinnest shape of the world grows (card 9-58). The default is infinite: a
    /// dimension that has not taken the card never uses the sweep.
    fn thickness(_shape: &Self::Shape) -> f32 {
        f32::INFINITY
    }

    /// The low and the high end of `bounds` along the axis the time of impact sorts the paths by
    /// (card 9-84: a followed body looks only at the paths whose span meets its own). The default
    /// is the whole line: every path meets every other, as before the card.
    fn span(_bounds: &Self::Bounds) -> (f32, f32) {
        (f32::NEG_INFINITY, f32::INFINITY)
    }

    /// The distance, in metres, a body may move in one step before the world looks for the time of
    /// impact of its path (card 9-59): a body that moves farther is held back to where it would
    /// first meet a shape on its way. The default is infinite: a dimension that has not taken the
    /// card never does.
    #[must_use]
    fn follow_limit() -> f32 {
        f32::INFINITY
    }

    /// The distance, in metres, a body may move in a straight line in one step, without its turn,
    /// before it is followed (card 9-128): a body that moves farther is followed even when its way
    /// and its turn together are within [`Dim::follow_limit`]. The default is infinite. It counts
    /// only for a dimension whose [`Dim::follow_limit`] is finite: with an infinite one nothing is
    /// followed.
    #[must_use]
    fn follow_way_limit() -> f32 {
        f32::INFINITY
    }

    /// The farthest a body may move in one step for its path to be followed (card 9-59); a body that
    /// moves farther is left as it was before the card. The default is zero.
    #[must_use]
    fn follow_cap() -> f32 {
        0.0
    }

    /// How far `moving` can still go along the unit vector `direction` before it touches `other`,
    /// when the two are within `limit` and `moving` is closing in on `other`, with the normal of
    /// the contact (from `moving` to `other`): `None` when they are farther apart, or `moving` is
    /// not heading for `other` (a body that slides along a surface does not stop), a gap of zero
    /// when they already overlap (cards 9-59, 9-61). The default finds nothing.
    fn gap_ahead(
        _moving: &Placed<Self>,
        _other: &Placed<Self>,
        _direction: Self::Vec,
        _limit: f32,
    ) -> Option<(f32, Self::Vec)> {
        None
    }

    /// How deep the two placed shapes go into each other: the deepest point of their manifold, zero
    /// when they do not overlap (card 9-67: a pair the time of impact left inside each other). The
    /// default is zero.
    #[must_use]
    fn depth(_a: &Placed<Self>, _b: &Placed<Self>) -> f32 {
        0.0
    }

    /// True only when the two placed shapes surely overlap by less than `limit`, or not at all
    /// (card 9-96): a test cheaper than [`Dim::depth`] that rules a pair out before it. A pair it
    /// rules out is no deeper than twice `limit` (for shapes of ordinary size; an implementation may rule out nothing for a very large one); false says nothing about the pair. The default is
    /// false, so a dimension that does not take the card runs the depth as before.
    #[must_use]
    fn shallower_than(_a: &Placed<Self>, _b: &Placed<Self>, _limit: f32) -> bool {
        false
    }

    /// How far, in radians, a body turned from `from` to `to`, along the shorter arc (card 9-71: a
    /// body that turns more than half a turn in a step is searched along the shorter arc). The
    /// default is zero: the search keeps the orientation the body ends the step with.
    #[must_use]
    fn turn(_from: Self::Rot, _to: Self::Rot) -> f32 {
        0.0
    }

    /// The orientation at the part `t` (0 to 1) of the turn from `from` to `to`, at an even rate
    /// along the shorter arc (card 9-71); exactly `to` when the two are the same. The default is
    /// `to`.
    #[must_use]
    fn turned(_from: Self::Rot, to: Self::Rot, _t: f32) -> Self::Rot {
        to
    }

    /// How far a turn of one radian about its centre can move a point of the surface of `shape`,
    /// in metres (card 9-71): at most the farthest point from the centre, zero for a shape a turn
    /// leaves as it is. The default is zero.
    #[must_use]
    fn reach(_shape: &Self::Shape) -> f32 {
        0.0
    }

    /// How far apart the two placed shapes are when they are within `limit` of each other, and the
    /// normal (from `a` to `b`), whichever way they move: [`Dim::gap_ahead`] without the heading
    /// (card 9-71: a turn can close a gap the way does not). The default finds nothing.
    fn gap_between(_a: &Placed<Self>, _b: &Placed<Self>, _limit: f32) -> Option<(f32, Self::Vec)> {
        None
    }

    /// Where two placed shapes within `margin` of each other touch: the middle of the points of
    /// their contact (card 9-70: where the time of impact pushes two bodies apart). The default is
    /// none: the push acts on linear velocity only.
    #[must_use]
    fn meeting_point(_a: &Placed<Self>, _b: &Placed<Self>, _margin: f32) -> Option<Self::Vec> {
        None
    }

    /// How a push along the unit vector `normal` at the world point `point` turns `body` (card
    /// 9-70). The default is none: a dimension without it pushes linear velocity only.
    #[must_use]
    fn lever(_body: &Body<Self>, _point: Self::Vec, _normal: Self::Vec) -> Option<Lever<Self>> {
        None
    }

    /// How fast the point `point` of `first` slides past the same point of `second`, across the
    /// unit vector `normal`: their speeds there, with each body's turn, less the part along
    /// `normal` (card 9-90: what the friction of a parting push brakes). The default is none: a
    /// dimension without it parts bodies without friction.
    #[must_use]
    fn slide(
        _first: &Body<Self>,
        _second: &Body<Self>,
        _point: Self::Vec,
        _normal: Self::Vec,
    ) -> Option<Self::Vec> {
        None
    }

    /// The part of `velocity` along the unit vector `normal` (card 9-61). The default is zero.
    #[must_use]
    fn along(_velocity: Self::Vec, _normal: Self::Vec) -> f32 {
        0.0
    }

    /// The orientation after turning with `angular_velocity` for `dt` seconds. Must return a valid
    /// orientation (normalised) without calling `sin`, `cos` or `atan2`.
    fn advance_rotation(rot: Self::Rot, angular_velocity: Self::Ang, dt: f32) -> Self::Rot;

    /// How deep the shapes of `manifold` overlap at its deepest point, in metres; zero when no
    /// point overlaps (a separation of zero or more, which a speculative contact has).
    fn overlap_depth(manifold: &Self::Manifold) -> f32;

    /// The tightest axis-aligned box around `shape` placed at `position` with orientation `rot`.
    /// Not valid (see [`Bounds::is_valid`]) when an input is not finite or a coordinate overflows.
    fn shape_bounds(shape: &Self::Shape, position: Self::Vec, rot: Self::Rot) -> Self::Bounds;

    /// The contact manifold of two placed shapes, or `None` when they are further apart than
    /// `margin` (a speculative distance, zero or more) or the input is not valid (a shape out of
    /// range, a value not finite, an intermediate result that overflows). The normal points from
    /// `a` to `b`. Never returns a manifold with a value that is not finite.
    fn collide(a: &Placed<Self>, b: &Placed<Self>, margin: f32) -> Option<Self::Manifold>;

    /// Mass and inverse inertia of `shape` at `density` kilograms per unit of volume (per square
    /// metre in 2D).
    ///
    /// # Errors
    /// [`PhysicsError::InvalidShape`] when the shape is not valid or its mass is not representable.
    fn mass_properties(
        shape: &Self::Shape,
        density: f32,
    ) -> Result<MassProperties<Self>, PhysicsError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits_of<T: HashBits>(value: &T) -> u64 {
        let mut hasher = StateHasher::new();
        value.write_bits(&mut hasher);
        hasher.finish()
    }

    fn floats(values: &[f32]) -> u64 {
        let mut hasher = StateHasher::new();
        for &value in values {
            hasher.write_f32(value);
        }
        hasher.finish()
    }

    #[test]
    fn a_scalar_is_finite_unless_nan_or_infinite() {
        assert!(Quantity::is_finite(&1.0_f32));
        assert!(!Quantity::is_finite(&f32::NAN));
        assert!(!Quantity::is_finite(&f32::NEG_INFINITY));
    }

    #[test]
    fn a_vec2_is_finite_when_both_components_are() {
        assert!(Quantity::is_finite(&Vec2::new(1.0, 2.0)));
        assert!(!Quantity::is_finite(&Vec2::new(f32::NAN, 2.0)));
        assert!(!Quantity::is_finite(&Vec2::new(1.0, f32::INFINITY)));
    }

    #[test]
    fn a_vec3_is_finite_when_all_three_components_are() {
        assert!(Quantity::is_finite(&Vec3::new(1.0, 2.0, 3.0)));
        assert!(!Quantity::is_finite(&Vec3::new(f32::NAN, 2.0, 3.0)));
        assert!(!Quantity::is_finite(&Vec3::new(1.0, f32::INFINITY, 3.0)));
        assert!(!Quantity::is_finite(&Vec3::new(
            1.0,
            2.0,
            f32::NEG_INFINITY
        )));
    }

    #[test]
    fn the_length_squared_of_each_quantity_is_the_sum_of_squares() {
        assert_eq!(
            Magnitude::length_squared(&-3.0_f32).to_bits(),
            9.0_f32.to_bits()
        );
        assert_eq!(
            Magnitude::length_squared(&Vec2::new(3.0, -4.0)).to_bits(),
            25.0_f32.to_bits()
        );
        assert_eq!(
            Magnitude::length_squared(&Vec3::new(1.0, 2.0, -2.0)).to_bits(),
            9.0_f32.to_bits()
        );
    }

    #[test]
    fn vectors_hash_their_components_in_order() {
        assert_eq!(bits_of(&1.5_f32), floats(&[1.5]));
        assert_eq!(bits_of(&Vec2::new(1.0, 2.0)), floats(&[1.0, 2.0]));
        assert_eq!(bits_of(&Vec3::new(1.0, 2.0, 3.0)), floats(&[1.0, 2.0, 3.0]));
        assert_ne!(
            bits_of(&Vec3::new(1.0, 2.0, 3.0)),
            bits_of(&Vec3::new(1.0, 3.0, 2.0))
        );
    }
}
