//! The 3D instance of the generic physics core (phase 8, ADR-0018): `D3` fills the `Dim` trait with
//! `Vec3` positions, `Quat` orientations, a diagonal inverse inertia in the body frame, and the
//! shapes of [`Shape3`].
//!
//! Bodies, integration, mass properties, bounds, the state hash, the narrowphase for spheres,
//! capsules, boxes and convex hulls, the debug-draw port and the contact solver ([`Solver3`], card
//! 8-6: soft step, friction, warm start, restitution, sleeping; serial; the parallel solve is card 8-19)
//! and the joints ([`Joint3`], card 8-7: ball-and-socket, hinge with limits, distance) are complete.
//! The gyroscopic term is opt-in (card 8-26, [`SolverConfig::gyroscopic`], off by default). With it
//! off the integrator is semi-implicit Euler on the angular velocity: a torque-free body keeps its
//! angular velocity, which is not physical for a body whose principal moments differ (angular
//! momentum should be what is kept). With it on, each step (each sub-step of a body a constraint
//! touches) takes one implicit midpoint step of Euler's equation in the body frame (card 8-73),
//! so a box spun about its middle axis tumbles and keeps its energy and the length of its angular
//! momentum. 2D has no such term.

mod aabb;
mod box_box;
mod clip;
mod debug_draw;
mod face_clip;
mod gjk;
mod gyroscopic;
mod hull;
mod joint;
mod manifold;
mod narrowphase;
mod shape;
mod solver;
mod wide;

use crate::core::{Bounds, Dim, HashBits, Lever, MassProperties, Placed, Quantity, StateHasher};
use base::math::{Quat, Vec3};

pub use crate::core::{
    BodyKind, Colour, DEFAULT_BROADPHASE_MARGIN, DEFAULT_CHUNK, DEFAULT_CONTACT_DAMPING_RATIO,
    DEFAULT_CONTACT_HERTZ, DEFAULT_CONTACT_PUSH_SPEED, DEFAULT_FRICTION, DEFAULT_LINEAR_SLOP,
    DEFAULT_RELAX_ITERATIONS, DEFAULT_RESTITUTION, DEFAULT_RESTITUTION_THRESHOLD,
    DEFAULT_SLEEP_ANGULAR_SPEED, DEFAULT_SLEEP_LINEAR_SPEED, DEFAULT_SPECULATIVE_MARGIN,
    DEFAULT_SUB_STEPS, DEFAULT_TIME_TO_SLEEP, MAX_COLOURS, MAX_GIVEN_SPEED, MAX_GIVEN_SPIN,
    MAX_PAIRS, MAX_RELAX_ITERATIONS, MAX_SPEED, MAX_SPIN, MAX_SUB_STEPS, PhysicsError, SleepConfig,
    SolverConfig, SolverExecution, SolverStats, SpeedPolicy,
};
pub use aabb::Aabb3;
pub use debug_draw::{ARC_SEGMENTS, DebugColour, IPhysicsDebugDraw, NORMAL_LENGTH, draw_debug};
pub use hull::{Hull, MAX_HULL_VERTICES};
pub use joint::{
    AngleLimits, BallJoint3, DistanceJoint3, HingeJoint3, Joint3, LengthLimits, Motor, Spring,
};
pub use manifold::{ContactPoint3, MAX_MANIFOLD_POINTS, Manifold3};
pub use shape::Shape3;
pub use solver::Solver3;

/// The widest box, in metres, around a shape of a pair that [`Dim::shallower_than`] rules out
/// (card 9-96): the tolerances of the manifold grow with the size of the shapes, and the bound is
/// checked up to shapes this wide (`tests/d3_shallow_test.rs`); a pair with a wider shape is left
/// to the depth, as before the card.
const RULED_OUT_ACROSS: f32 = 16.0;

/// How often [`narrowphase::depth`] was called on this thread (tests only, card 9-96).
#[cfg(test)]
pub(crate) fn depth_calls() -> u32 {
    narrowphase::DEPTH_CALLS.with(std::cell::Cell::get)
}

/// The world of 3D bodies.
pub type World = crate::core::World<D3>;
/// Everything a 3D world is built from.
pub type WorldConfig = crate::core::WorldConfig<D3>;
/// The description a 3D body is created from.
pub type BodyDesc = crate::core::BodyDesc<D3>;
/// A 3D body.
pub type Body = crate::core::Body<D3>;
/// A pair of 3D bodies whose bounds overlap.
pub type Pair = crate::core::Pair<D3>;
/// The pairs of the last broadphase.
pub type PairList = crate::core::PairList<D3>;
/// A 3D shape at a position and orientation.
pub type Placed3 = Placed<D3>;
/// A 3D contact manifold with the two bodies it joins.
pub type ContactManifold = crate::core::ContactManifold<D3>;
/// The deepest overlap of the last step.
pub type Overlap = crate::core::Overlap<D3>;
/// The manifolds of a step.
pub type ManifoldList = crate::core::ManifoldList<D3>;
/// A handle to a 3D body.
pub type BodyHandle = crate::core::BodyHandle<D3>;
/// Names one joint of a 3D world.
pub type JointHandle = crate::core::JointHandle<D3>;
/// The description a 3D joint is created from.
pub type JointDesc = crate::core::JointDesc<D3>;
/// A live joint of a 3D world.
pub type JointEntry = crate::core::JointEntry<D3>;

/// Standard gravity, 9.80665 m/s^2 along -Y (right-handed, Y up).
pub const STANDARD_GRAVITY: Vec3 = Vec3::new(0.0, -9.806_65, 0.0);

/// The 3D dimension marker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3;

impl HashBits for Quat {
    fn write_bits(&self, hasher: &mut StateHasher) {
        hasher.write_f32(self.x);
        hasher.write_f32(self.y);
        hasher.write_f32(self.z);
        hasher.write_f32(self.w);
    }
}

/// How far the squared length of an orientation may be from one: a body's orientation is a rotation,
/// so a quaternion that is not close to unit length (the zero quaternion included) is refused where
/// the core checks finiteness, which is at creation and after every step.
const UNIT_LENGTH_TOLERANCE: f32 = 1.0e-4;

impl Quantity for Quat {
    fn is_finite(&self) -> bool {
        Quat::is_finite(*self) && (self.length_squared() - 1.0).abs() <= UNIT_LENGTH_TOLERANCE
    }
}

/// The inverse inertia tensor is diagonal on the principal axes of the body: this is the
/// world-space product `R diag(inv) R^T torque`, where `rot` is the orientation of those axes (the
/// body orientation turned by its inertia frame, card 8-72; the body orientation itself for the
/// shapes of this crate, whose principal axes are the local axes).
fn world_inverse_inertia(rot: Quat, inv: Vec3, torque: Vec3) -> Vec3 {
    let local = rot.conjugate().rotate(torque);
    rot.rotate(Vec3::new(inv.x * local.x, inv.y * local.y, inv.z * local.z))
}

/// The longest way, in metres in one step, that a speculative contact reaches ahead of (card 9-54):
/// 60 m/s at 60 steps a second. A pair that closes by more has the fixed margins, as before the
/// card. It is also the way and turn together past which a body is followed ([`Dim::follow_limit`]).
const MAX_SWEEP: f32 = 1.0;

/// The longest straight way, in metres in one step, of a body that is left to its contacts (card
/// 9-128): 30 m/s at 60 steps a second. A body below 60 m/s that closes less than the thinner
/// shape gets no contact ahead of it and passed the boxes of a hit stack through the floor.
const FOLLOWED_WAY: f32 = 0.5;

impl Dim for D3 {
    type Vec = Vec3;
    type Ang = Vec3;
    type Rot = Quat;
    type InvInertia = Vec3;
    type Shape = Shape3;
    type Bounds = Aabb3;
    type Manifold = Manifold3;
    type Solver = Solver3;
    type Joint = Joint3;

    fn apply_inverse_inertia(rot: Quat, inv_inertia: Vec3, torque: Vec3) -> Vec3 {
        world_inverse_inertia(rot, inv_inertia, torque)
    }

    /// `q' = normalise(q + dt/2 * (w, 0) * q)`: each step turns by `2 atan(|w| dt / 2)`, a little
    /// under `|w| dt`, and converges to the exact rotation as `dt` goes to zero; renormalised each
    /// step so the quaternion does not drift off unit length.
    fn advance_rotation(rot: Quat, angular_velocity: Vec3, dt: f32) -> Quat {
        let spin = Quat::new(
            angular_velocity.x,
            angular_velocity.y,
            angular_velocity.z,
            0.0,
        ) * rot;
        let half = 0.5 * dt;
        Quat::new(
            rot.x + spin.x * half,
            rot.y + spin.y * half,
            rot.z + spin.z * half,
            rot.w + spin.w * half,
        )
        .normalized()
        .unwrap_or(rot)
    }

    fn principal_rotation(rot: Quat, frame: Quat) -> Quat {
        rot * frame
    }

    fn is_default_frame(frame: Quat) -> bool {
        [frame.x, frame.y, frame.z, frame.w].map(f32::to_bits)
            == [
                Quat::IDENTITY.x,
                Quat::IDENTITY.y,
                Quat::IDENTITY.z,
                Quat::IDENTITY.w,
            ]
            .map(f32::to_bits)
    }

    fn gyroscopic_spin(rot: Quat, inv_inertia: Vec3, spin: Vec3, dt: f32) -> Vec3 {
        gyroscopic::gyroscopic_spin(rot, inv_inertia, spin, dt)
    }

    fn overlap_depth(manifold: &Manifold3) -> f32 {
        manifold
            .active()
            .iter()
            .fold(0.0, |deepest, point| deepest.max(-point.separation))
    }

    fn shape_bounds(shape: &Shape3, position: Vec3, rot: Quat) -> Aabb3 {
        shape::bounds(shape, position, rot)
    }

    fn sweep(velocity: Vec3, dt: f32) -> f32 {
        let moved = velocity.dot(velocity).sqrt() * dt;
        if moved <= MAX_SWEEP { moved } else { 0.0 }
    }

    fn thickness(shape: &Shape3) -> f32 {
        shape::thickness(shape)
    }

    fn follow_limit() -> f32 {
        MAX_SWEEP
    }

    fn follow_way_limit() -> f32 {
        FOLLOWED_WAY
    }

    fn span(bounds: &Aabb3) -> (f32, f32) {
        (bounds.min.x, bounds.max.x)
    }

    /// No cap (card 9-72, the owner's choice of 2026-12-03): every body up to the speed bound is
    /// followed, so there is no speed above which a fast body passes a thin wall again (card 9-59
    /// had stopped at 180 m/s at 60 steps a second, a cliff).
    fn follow_cap() -> f32 {
        f32::INFINITY
    }

    fn gap_ahead(
        moving: &Placed<Self>,
        other: &Placed<Self>,
        direction: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3)> {
        narrowphase::gap_ahead(moving, other, direction, limit)
    }

    fn depth(a: &Placed<Self>, b: &Placed<Self>) -> f32 {
        narrowphase::depth(a, b)
    }

    /// The boxes around the two shapes can be parted along some axis by a move of at most `limit`
    /// (or are apart): the shorter of the two ways to part their spans, one shape past the other's
    /// high end or the other past this one's. The shapes lie inside their boxes, so the depth of
    /// the pair is no more than that move (moving one shape by it along that axis parts them), up
    /// to the tolerances of the manifold, which the caller covers by asking for half of the depth
    /// it cares about, for shapes no wider than [`RULED_OUT_ACROSS`]; a wider one is not ruled out.
    /// A thin shape through the middle of another is not ruled out: its span lies
    /// inside the other's, and the move that parts them is as long as the way out.
    fn shallower_than(a: &Placed<Self>, b: &Placed<Self>, limit: f32) -> bool {
        let first = shape::bounds(&a.shape, a.position, a.rotation);
        let second = shape::bounds(&b.shape, b.position, b.rotation);
        let across = |bounds: &Aabb3| {
            let size = bounds.max - bounds.min;
            size.x.max(size.y).max(size.z)
        };
        if !(first.is_valid() && second.is_valid())
            || across(&first).max(across(&second)) > RULED_OUT_ACROSS
        {
            return false;
        }
        let parted_by = |low: f32, high: f32, other_low: f32, other_high: f32| {
            (high - other_low).min(other_high - low)
        };
        parted_by(first.min.x, first.max.x, second.min.x, second.max.x) <= limit
            || parted_by(first.min.y, first.max.y, second.min.y, second.max.y) <= limit
            || parted_by(first.min.z, first.max.z, second.min.z, second.max.z) <= limit
    }

    fn along(velocity: Vec3, normal: Vec3) -> f32 {
        velocity.dot(normal)
    }

    fn turn(from: Quat, to: Quat) -> f32 {
        if from == to {
            return 0.0;
        }
        2.0 * base::dmath::acos(from.dot(to).abs().min(1.0))
    }

    fn turned(from: Quat, to: Quat, t: f32) -> Quat {
        // A turn too small to measure keeps the end orientation, as the search did before.
        if Self::turn(from, to) <= 0.0 {
            return to;
        }
        from.slerp(to, t).unwrap_or(to)
    }

    fn reach(shape: &Shape3) -> f32 {
        shape::radius(shape)
    }

    fn gap_between(a: &Placed<Self>, b: &Placed<Self>, limit: f32) -> Option<(f32, Vec3)> {
        narrowphase::gap_between(a, b, limit)
    }

    fn meeting_point(a: &Placed<Self>, b: &Placed<Self>, margin: f32) -> Option<Vec3> {
        narrowphase::meeting_point(a, b, margin)
    }

    fn lever(body: &Body, point: Vec3, normal: Vec3) -> Option<Lever<Self>> {
        let arm = point + body.position() * -1.0;
        let moment = arm.cross(normal);
        let turn = world_inverse_inertia(body.principal_rotation(), body.inverse_inertia(), moment);
        Some(Lever {
            turn,
            reach: moment.dot(turn),
            spin_speed: normal.dot(body.angular_velocity().cross(arm)),
        })
    }

    fn slide(first: &Body, second: &Body, point: Vec3, normal: Vec3) -> Option<Vec3> {
        let at = |body: &Body| {
            body.linear_velocity() + body.angular_velocity().cross(point - body.position())
        };
        let relative = at(first) - at(second);
        Some(relative - normal * relative.dot(normal))
    }

    fn collide(a: &Placed<Self>, b: &Placed<Self>, margin: f32) -> Option<Manifold3> {
        narrowphase::collide(a, b, margin)
    }

    fn mass_properties(shape: &Shape3, density: f32) -> Result<MassProperties<Self>, PhysicsError> {
        shape::mass_properties(shape, density)
    }
}
