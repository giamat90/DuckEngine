//! One contact constraint of the 3D solver: a manifold prepared once per step, and the three solves
//! (friction on two tangents, normal, restitution). The tangent impulses are limited to a circular
//! friction cone. Plain `f32` operations in a fixed order: no fused multiply-add, no `sin`, `cos`.
//!
//! The separation of a point is not recomputed from the shapes: it is the manifold's separation
//! plus the relative motion of the two anchors since the start of the step (the translation of both
//! bodies and the rotation of the anchors by the turn each body made).

use super::block::{Column, Square, Three, face_inverse, pair_inverse, solve_contacts};
use super::body::SolverBody;
use super::warm::{CachedManifold, CachedPoint};
use crate::core::BodyHandle;
use crate::core::soft::{LoadScaling, Softness, Sweep, inverse_or_zero};
use crate::d3::{ContactPoint3, D3, MAX_MANIFOLD_POINTS, Manifold3};
use base::math::Vec3;
use std::array::from_fn;

/// `1 / sqrt(3)`: a normal with a component at least this large in x is turned away from the x axis
/// to find a first tangent, so that the tangent is never nearly zero.
const INV_SQRT_3: f32 = 0.577_350_3;

/// How often the bounce goes over the points of a contact (card 9-66): with four, a flat hit of two
/// boxes parts at its restitution times its closing speed to within rounding (one: 11% too fast for
/// two moving boxes, 3.5% too slow on a static one; two: 2%; eight changed nothing more).
const RESTITUTION_PASSES: u32 = 4;

/// Two unit vectors that, with `normal`, make a right-handed frame. They are a function of the
/// normal alone, so the same normal gives the same tangents on every run.
pub(super) fn tangents_of(normal: Vec3) -> [Vec3; 2] {
    let across = if normal.x.abs() >= INV_SQRT_3 {
        Vec3::new(normal.y, -normal.x, 0.0)
    } else {
        Vec3::new(0.0, normal.z, -normal.y)
    };
    let first = across.normalized().unwrap_or(Vec3::X);
    [first, normal.cross(first)]
}

/// The two tangent components of `total` limited to a disc of radius `bound`; zero when the bound is
/// not a number or negative.
fn within_cone(total: [f32; 2], bound: f32) -> [f32; 2] {
    if bound >= 0.0 {
        cone_limited(total, bound)
    } else {
        [0.0, 0.0]
    }
}

/// `total` shrunk to the disc of radius `bound`, which is zero or more.
fn cone_limited(total: [f32; 2], bound: f32) -> [f32; 2] {
    let length_squared = total[0] * total[0] + total[1] * total[1];
    if length_squared > bound * bound {
        let scale = bound / length_squared.sqrt();
        [total[0] * scale, total[1] * scale]
    } else {
        total
    }
}

/// Which bodies a constraint joins: their handles and their slot indices.
#[derive(Clone, Copy)]
pub(super) struct Link {
    pub first: BodyHandle<D3>,
    pub second: BodyHandle<D3>,
    pub a: usize,
    pub b: usize,
}

/// The mixed material of the two bodies of a contact.
#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub friction: f32,
    pub restitution: f32,
}

/// What a manifold is prepared with.
pub(super) struct Setup<'a> {
    pub bodies: [&'a SolverBody; 2],
    /// Where the two bodies' centres of mass are.
    pub centres: [Vec3; 2],
    pub surface: Surface,
    pub softness: Softness,
}

/// The normal and the two tangents of a manifold.
#[derive(Clone, Copy)]
struct Frame {
    normal: Vec3,
    tangents: [Vec3; 2],
}

/// One point of a prepared manifold.
#[derive(Clone, Copy, Debug, Default)]
struct Point {
    /// Where the point was in world space when the manifold was made.
    at: Vec3,
    anchor_a: Vec3,
    anchor_b: Vec3,
    /// The separation with the anchors' own offset taken out, so that adding the relative motion of
    /// the anchors gives the separation at any time in the step.
    base_separation: f32,
    normal_mass: f32,
    tangent_mass: [f32; 2],
    /// The approach speed along the normal before the solve, for restitution.
    relative_velocity: f32,
}

/// What a solve changes at one point: the impulses accumulated so far.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Impulse {
    normal: f32,
    tangent: [f32; 2],
    /// The largest normal impulse of the step, for restitution.
    max_normal: f32,
}

/// The impulses of the points of one constraint.
pub(super) type Impulses = [Impulse; MAX_MANIFOLD_POINTS];

/// A contact of two points is solved together through the inverse of its 2x2 coupling.
const PAIR: usize = 2;

/// A contact of three or more points spans a face, solved together through its pseudo-inverse.
const FACE: usize = 3;

impl Point {
    fn new(source: &ContactPoint3, frame: &Frame, setup: &Setup) -> Self {
        let [body_a, body_b] = setup.bodies;
        let (ra, rb) = (
            source.point - setup.centres[0],
            source.point - setup.centres[1],
        );
        let effective_mass = |direction: Vec3| {
            let (turn_a, turn_b) = (ra.cross(direction), rb.cross(direction));
            inverse_or_zero(
                body_a.inv_mass
                    + body_b.inv_mass
                    + turn_a.dot(body_a.inv_inertia * turn_a)
                    + turn_b.dot(body_b.inv_inertia * turn_b),
            )
        };
        Self {
            at: source.point,
            anchor_a: ra,
            anchor_b: rb,
            base_separation: source.separation - (rb - ra).dot(frame.normal),
            normal_mass: effective_mass(frame.normal),
            tangent_mass: frame.tangents.map(effective_mass),
            relative_velocity: frame
                .normal
                .dot(body_b.velocity_at(rb) - body_a.velocity_at(ra)),
        }
    }

    /// The impulses of the kept point that is where this point is, if there is one.
    fn warmed_from(
        &self,
        cached: &CachedManifold,
        tangents: &[Vec3; 2],
        taken: &mut u8,
    ) -> Impulse {
        let mut impulse = Impulse::default();
        if let Some(kept) = cached.take_near(self.at, taken) {
            impulse.normal = kept.normal;
            impulse.tangent = tangents.map(|tangent| kept.tangent.dot(tangent));
        }
        impulse
    }
}

impl Impulse {
    /// Adds `delta` to the accumulated normal impulse, which may not go below zero (a contact
    /// pushes, never pulls); returns the impulse that was applied.
    fn accumulate(&mut self, delta: f32) -> f32 {
        let total = (self.normal + delta).max(0.0);
        let applied = total - self.normal;
        self.normal = total;
        self.max_normal = self.max_normal.max(total);
        applied
    }

    /// Whether any impulse was carried over from the last step.
    fn is_carried(&self) -> bool {
        self.normal != 0.0 || self.tangent != [0.0, 0.0]
    }

    /// The impulse across the normal as a vector in world axes.
    fn tangent_vector(&self, tangents: &[Vec3; 2]) -> Vec3 {
        tangents[0] * self.tangent[0] + tangents[1] * self.tangent[1]
    }
}

/// The two bodies of a constraint, copied out of the solver's array and written back after.
pub(super) struct Ends<'a> {
    pub a: &'a mut SolverBody,
    pub b: &'a mut SolverBody,
}

impl Ends<'_> {
    /// The velocity of the second body's point relative to the first body's point.
    ///
    /// PERF: `#[inline]` because card 9-77 added callers: without it a step of the benchmark
    /// pyramid (`tools_physics3d_bench icount-workload --layers 20`) took about 15% longer with
    /// `block_contacts` off (one machine).
    #[inline]
    fn relative_velocity(&self, point: &Point) -> Vec3 {
        self.b.velocity_at(point.anchor_b) - self.a.velocity_at(point.anchor_a)
    }

    /// Pushes the second body by `impulse` and the first by the opposite.
    ///
    /// PERF: `#[inline]` because card 9-77 added callers: without it a step of the benchmark
    /// pyramid (`tools_physics3d_bench icount-workload --layers 20`) took about 15% longer with
    /// `block_contacts` off (one machine).
    #[inline]
    fn push_apart(&mut self, point: &Point, impulse: Vec3) {
        self.a.push(point.anchor_a, -impulse);
        self.b.push(point.anchor_b, impulse);
    }

    /// Pushes by `applied` along `normal`, unless `applied` is zero: a point that is not pushed (most
    /// of the points of a pile that is not moving, card 9-125; in the block solve and the bounce,
    /// card 9-136) leaves the bodies alone, as the push of an impulse of zero changes nothing but a
    /// minus zero.
    #[inline]
    fn push_along(&mut self, point: &Point, normal: Vec3, applied: f32) {
        if applied != 0.0 {
            self.push_apart(point, normal * applied);
        }
    }
}

/// The passes over the constraints of a sub-step that move velocities. A pass changes the velocity
/// and the spin of the bodies it touches and no other field: the staged colour solve stores back
/// those two only (`stage`), so a pass that changed anything else would be lost there.
#[derive(Clone, Copy)]
pub(super) enum Pass<'a> {
    /// Applies the impulses of the last step.
    WarmStart,
    /// One soft solve (the sweep says whether it has the bias).
    Solve(&'a Sweep),
    /// Bounce, once after the last sub-step.
    Restitute(&'a Sweep),
}

impl<'a> Pass<'a> {
    /// The sweep of a pass that can be run on two constraints side by side: the soft solve.
    pub(super) fn pair_sweep(self) -> Option<&'a Sweep> {
        match self {
            Self::Solve(sweep) => Some(sweep),
            Self::WarmStart | Self::Restitute(_) => None,
        }
    }

    /// Runs the pass on one constraint and its two bodies.
    pub(super) fn apply(self, constraint: &mut Constraint, ends: &mut Ends) {
        self.apply_to(&constraint.shape, &mut constraint.impulses, ends);
    }

    /// Runs the pass on one constraint and its two bodies with the normal impulses of its points
    /// solved together (card 9-77, [`crate::SolverConfig::block_contacts`]).
    pub(super) fn apply_blocked(self, constraint: &mut Constraint, ends: &mut Ends, block: &Block) {
        let (shape, impulses) = (&constraint.shape, &mut constraint.impulses);
        match self {
            Self::WarmStart => shape.warm_start(impulses, ends),
            Self::Solve(sweep) => shape.solve_blocked(impulses, ends, sweep, block),
            Self::Restitute(sweep) => shape.restitute_blocked(impulses, ends, sweep, block),
        }
    }

    /// Runs the pass on the shape of a constraint and its impulses (the staged solve keeps the
    /// two apart: the shape is shared and read only, the impulses are copied).
    pub(super) fn apply_to(self, shape: &Shape, impulses: &mut Impulses, ends: &mut Ends) {
        match self {
            Self::WarmStart => shape.warm_start(impulses, ends),
            Self::Solve(sweep) => shape.solve(impulses, ends, sweep),
            Self::Restitute(sweep) => shape.restitute(impulses, ends, sweep),
        }
    }
}

/// The impulses of a constraint with copies of its two bodies: what a chunk of the staged colour
/// solve works on (`stage`). The copies are read when the chunk starts and stored back, after the
/// whole colour has run, in the order of the reference.
#[derive(Clone, Copy)]
pub(super) struct Staged {
    pub impulses: Impulses,
    pub a: SolverBody,
    pub b: SolverBody,
}

impl Staged {
    /// The scalar reference on the copies.
    pub(super) fn run(&mut self, shape: &Shape, pass: Pass) {
        let mut ends = Ends {
            a: &mut self.a,
            b: &mut self.b,
        };
        pass.apply_to(shape, &mut self.impulses, &mut ends);
    }
}

/// One constraint of a pair that is solved side by side: its shape, its impulses and the copies of
/// its two bodies.
pub(super) struct Side<'a> {
    pub shape: &'a Shape,
    pub impulses: &'a mut Impulses,
    pub ends: Ends<'a>,
}

impl Staged {
    /// This staged constraint as one side of a pair, on `shape`.
    pub(super) fn side<'a>(&'a mut self, shape: &'a Shape) -> Side<'a> {
        Side {
            shape,
            impulses: &mut self.impulses,
            ends: Ends {
                a: &mut self.a,
                b: &mut self.b,
            },
        }
    }
}

/// The soft solve of two constraints that share no moving body, point by point side by side: the
/// first point of one, the first point of the other, the second of one and so on, friction for
/// all the points and then the normal for all. Every operation of one constraint is the same, in
/// the same order, as when it is solved alone (`Shape::solve`), so the results are bit for bit
/// those of solving the two one after the other; the two chains of dependent operations are what
/// the processor can run at the same time (card 8-97: about a fifth less of a step of a large
/// pyramid).
pub(super) fn solve_pair(first: &mut Side, second: &mut Side, sweep: &Sweep) {
    let most = first.shape.count.max(second.shape.count);
    for index in 0..most {
        first.friction_at(index);
        second.friction_at(index);
    }
    for index in 0..most {
        first.normal_at(index, sweep);
        second.normal_at(index, sweep);
    }
}

impl Side<'_> {
    /// The friction solve of point `index`, if the constraint has one.
    #[inline]
    fn friction_at(&mut self, index: usize) {
        let live = index < self.shape.count;
        if let (Some(point), Some(accumulated), true) = (
            self.shape.points.get(index),
            self.impulses.get_mut(index),
            live,
        ) {
            self.shape.friction_at(point, accumulated, &mut self.ends);
        }
    }

    /// The normal solve of point `index`, if the constraint has one.
    #[inline]
    fn normal_at(&mut self, index: usize, sweep: &Sweep) {
        let live = index < self.shape.count;
        if let (Some(point), Some(accumulated), true) = (
            self.shape.points.get(index),
            self.impulses.get_mut(index),
            live,
        ) {
            self.shape
                .normal_at(point, accumulated, &mut self.ends, sweep);
        }
    }
}

/// A prepared manifold: the contact between two bodies, with the impulses it has accumulated.
#[derive(Clone, Copy, Debug)]
pub(super) struct Constraint {
    pub shape: Shape,
    pub impulses: Impulses,
}

impl Constraint {
    pub(super) fn new(link: Link, manifold: &Manifold3, setup: &Setup) -> Self {
        Self {
            shape: Shape::new(link, manifold, setup),
            impulses: Impulses::default(),
        }
    }

    /// Takes over the impulses of the points of the last step that are where these points are.
    pub(super) fn warm_from(&mut self, cached: &CachedManifold) {
        self.impulses = self.shape.warmed_from(cached);
    }

    /// Gives the constraint the softness of the load it carried in the last step (card 8-56): the
    /// normal impulses it took over from the cache against the weight of its effective mass
    /// (`inverse_mass_sum` is the sum of the inverse masses of its two bodies). A constraint of two
    /// bodies that cannot move is left as it is.
    pub(super) fn scale_by_load(
        &mut self,
        scaling: &LoadScaling,
        inverse_mass_sum: f32,
        against_static: bool,
    ) {
        if inverse_mass_sum > 0.0 {
            let carried: f32 = self
                .impulses
                .iter()
                .take(self.shape.count)
                .map(|impulse| impulse.normal)
                .sum();
            let load = scaling.load(carried, inverse_mass_sum);
            self.shape.softness = scaling.softness(load, against_static);
        }
    }

    /// The softness this constraint was made with.
    #[cfg(test)]
    pub(super) fn softness(&self) -> Softness {
        self.shape.softness
    }

    /// What is kept for the next step.
    pub(super) fn cached(&self) -> CachedManifold {
        self.shape.cached(&self.impulses)
    }

    #[cfg(test)]
    pub(super) fn solve(&mut self, ends: &mut Ends, sweep: &Sweep) {
        self.shape.solve(&mut self.impulses, ends, sweep);
    }

    #[cfg(test)]
    pub(super) fn restitute(&mut self, ends: &mut Ends, sweep: &Sweep) {
        self.shape.restitute(&mut self.impulses, ends, sweep);
    }
}

/// What a pass reads of a constraint and never changes: the bodies it joins, the frame, the
/// material and the points as prepared.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub a: usize,
    pub b: usize,
    first: BodyHandle<D3>,
    second: BodyHandle<D3>,
    normal: Vec3,
    tangents: [Vec3; 2],
    friction: f32,
    restitution: f32,
    softness: Softness,
    count: usize,
    points: [Point; MAX_MANIFOLD_POINTS],
}

impl Shape {
    fn new(link: Link, manifold: &Manifold3, setup: &Setup) -> Self {
        let frame = Frame {
            normal: manifold.normal,
            tangents: tangents_of(manifold.normal),
        };
        let mut points = [Point::default(); MAX_MANIFOLD_POINTS];
        let sources = manifold.active();
        for (point, source) in points.iter_mut().zip(sources) {
            *point = Point::new(source, &frame, setup);
        }
        Self {
            a: link.a,
            b: link.b,
            first: link.first,
            second: link.second,
            normal: frame.normal,
            tangents: frame.tangents,
            friction: setup.surface.friction,
            restitution: setup.surface.restitution,
            softness: setup.softness,
            count: sources.len(),
            points,
        }
    }

    /// The impulses of the points of the last step that are where these points are.
    fn warmed_from(&self, cached: &CachedManifold) -> Impulses {
        let mut taken = 0_u8;
        let mut impulses = Impulses::default();
        for (slot, point) in impulses.iter_mut().zip(&self.points).take(self.count) {
            *slot = point.warmed_from(cached, &self.tangents, &mut taken);
        }
        impulses
    }

    /// What is kept for the next step.
    fn cached(&self, impulses: &Impulses) -> CachedManifold {
        let mut kept = [CachedPoint::default(); MAX_MANIFOLD_POINTS];
        for ((slot, point), impulse) in kept
            .iter_mut()
            .zip(&self.points)
            .zip(impulses)
            .take(self.count)
        {
            *slot = CachedPoint {
                at: point.at,
                normal: impulse.normal,
                tangent: impulse.tangent_vector(&self.tangents),
            };
        }
        CachedManifold::new(
            self.first,
            self.second,
            kept.get(..self.count).unwrap_or(&[]),
        )
    }

    /// Applies the impulses of the last step at the start of a sub-step.
    fn warm_start(&self, impulses: &Impulses, ends: &mut Ends) {
        // Nothing carried over (every point of a pile at the start, most of it later, card
        // 9-126): the push of an impulse of zero changes nothing but a minus zero.
        let carried = self
            .points
            .iter()
            .zip(impulses)
            .take(self.count)
            .filter(|(_, accumulated)| accumulated.is_carried());
        for (point, accumulated) in carried {
            let impulse =
                self.normal * accumulated.normal + accumulated.tangent_vector(&self.tangents);
            ends.push_apart(point, impulse);
        }
    }

    /// One sweep: friction first, then the normal, which is the more important one and so gets the
    /// last word.
    fn solve(&self, impulses: &mut Impulses, ends: &mut Ends, sweep: &Sweep) {
        self.solve_friction(impulses, ends);
        self.solve_normal(impulses, ends, sweep);
    }

    fn solve_friction(&self, impulses: &mut Impulses, ends: &mut Ends) {
        for (point, accumulated) in self.points.iter().zip(impulses).take(self.count) {
            self.friction_at(point, accumulated, ends);
        }
    }

    /// The friction solve of one point.
    #[inline]
    fn friction_at(&self, point: &Point, accumulated: &mut Impulse, ends: &mut Ends) {
        let relative = ends.relative_velocity(point);
        let before = accumulated.tangent;
        let wanted =
            [0, 1].map(|i| before[i] - point.tangent_mass[i] * relative.dot(self.tangents[i]));
        let after = within_cone(wanted, self.friction * accumulated.normal);
        accumulated.tangent = after;
        let applied = [0, 1].map(|i| after[i] - before[i]);
        if applied != [0.0, 0.0] {
            let impulse = self.tangents[0] * applied[0] + self.tangents[1] * applied[1];
            ends.push_apart(point, impulse);
        }
    }

    fn solve_normal(&self, impulses: &mut Impulses, ends: &mut Ends, sweep: &Sweep) {
        for (point, accumulated) in self.points.iter().zip(impulses).take(self.count) {
            self.normal_at(point, accumulated, ends, sweep);
        }
    }

    /// The normal solve of one point.
    #[inline]
    fn normal_at(&self, point: &Point, accumulated: &mut Impulse, ends: &mut Ends, sweep: &Sweep) {
        let moved = (ends.b.shift - ends.a.shift)
            + (ends.b.turn.rotate(point.anchor_b) - ends.a.turn.rotate(point.anchor_a));
        let separation = moved.dot(self.normal) + point.base_separation;
        let (bias, mass_scale, impulse_scale) = sweep.terms(separation, &self.softness);
        let approach = self.normal.dot(ends.relative_velocity(point));
        let delta = -point.normal_mass * mass_scale * (approach + bias)
            - impulse_scale * accumulated.normal;
        let applied = accumulated.accumulate(delta);
        ends.push_along(point, self.normal, applied);
    }

    /// Bounce: after the last sub-step, a point that approached faster than the threshold and
    /// pushed at all gets the speed `restitution` times its approach speed away from the other body.
    /// The points are gone over [`RESTITUTION_PASSES`] times (card 9-66): one pass left each point
    /// at its speed only for the moment it was solved, and the push at a later point changed it
    /// again, so a flat hit of two moving boxes parted about 11% too fast and spun.
    fn restitute(&self, impulses: &mut Impulses, ends: &mut Ends, sweep: &Sweep) {
        if self.restitution == 0.0 {
            return;
        }
        for _ in 0..RESTITUTION_PASSES {
            self.restitute_once(impulses, ends, sweep);
        }
    }

    /// One pass of [`Self::restitute`] over the points that bounce.
    fn restitute_once(&self, impulses: &mut Impulses, ends: &mut Ends, sweep: &Sweep) {
        let approach = -sweep.restitution_threshold;
        for (point, accumulated) in self
            .points
            .iter()
            .zip(impulses.iter_mut())
            .take(self.count)
            .filter(|(point, accumulated)| bounces(point, accumulated, approach))
        {
            let speed = self.normal.dot(ends.relative_velocity(point));
            let delta = -point.normal_mass * (speed + self.restitution * point.relative_velocity);
            let applied = accumulated.accumulate(delta);
            ends.push_along(point, self.normal, applied);
        }
    }
}

/// What the normal impulses of the points of a constraint are solved together with (card 9-77):
/// the matrix that couples them and its pseudo-inverse. A constraint of fewer than two points, or
/// whose points are on one line or act alike, has none (`solvable` is false) and is solved point
/// by point.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Block {
    coupling: Square,
    inverse: Square,
    solvable: bool,
}

impl Constraint {
    /// The block of this constraint between its two ends as they are at the start of the step.
    pub(super) fn block(&self, ends: [&SolverBody; 2]) -> Block {
        let shape = &self.shape;
        let coupling = shape.coupling(ends);
        let inverse = match shape.count {
            PAIR => pair_inverse(&coupling),
            FACE..=MAX_MANIFOLD_POINTS => shape.face_inverse(ends),
            _ => None,
        };
        inverse.map_or_else(Block::default, |inverse| Block {
            coupling,
            inverse,
            solvable: true,
        })
    }
}

impl Shape {
    /// The soft solve with the normal of the points solved together; point by point when that
    /// does not apply.
    fn solve_blocked(
        &self,
        impulses: &mut Impulses,
        ends: &mut Ends,
        sweep: &Sweep,
        block: &Block,
    ) {
        self.solve_friction(impulses, ends);
        // A constraint with no block skips the work of the block solve.
        if !block.solvable || !self.normal_block(impulses, ends, sweep, block) {
            self.solve_normal(impulses, ends, sweep);
        }
    }

    /// The bounce of the points together; point by point when that does not apply.
    fn restitute_blocked(
        &self,
        impulses: &mut Impulses,
        ends: &mut Ends,
        sweep: &Sweep,
        block: &Block,
    ) {
        if !block.solvable || !self.restitute_block(impulses, ends, sweep, block) {
            self.restitute(impulses, ends, sweep);
        }
    }

    /// The coupling of the normal impulses of the points: entry `(i, j)` is the speed along the
    /// normal at point `i` that a unit impulse at point `j` makes.
    fn coupling(&self, [body_a, body_b]: [&SolverBody; 2]) -> Square {
        let normal = self.normal;
        let live = |index: usize| self.points.get(index).filter(|_| index < self.count);
        let between = |first: &Point, second: &Point| {
            let (a1, a2) = (first.anchor_a.cross(normal), second.anchor_a.cross(normal));
            let (b1, b2) = (first.anchor_b.cross(normal), second.anchor_b.cross(normal));
            body_a.inv_mass
                + body_b.inv_mass
                + a1.dot(body_a.inv_inertia * a2)
                + b1.dot(body_b.inv_inertia * b2)
        };
        from_fn(|i| from_fn(|j| live(i).zip(live(j)).map_or(0.0, |(p, q)| between(p, q))))
    }

    /// The pseudo-inverse of the coupling of three or four points that are not on one line, in
    /// closed form: a face couples its points through one push and two tilts, `K = Phi Q Phi^T`
    /// with a row `(1, t1, t2)` of `Phi` per point (`t` the turn of the first body's anchor about
    /// the normal, in the tangents) and the 3x3 `Q` of the two bodies; `None` when the points are
    /// on one line or `Q` is singular.
    fn face_inverse(&self, [body_a, body_b]: [&SolverBody; 2]) -> Option<Square> {
        let [e1, e2] = self.tangents;
        let normal = self.normal;
        let mut phi = [[0.0; 3]; MAX_MANIFOLD_POINTS];
        for (row, point) in phi.iter_mut().zip(&self.points).take(self.count) {
            let turn = point.anchor_a.cross(normal);
            *row = [1.0, turn.dot(e1), turn.dot(e2)];
        }
        let first = self.points.first()?;
        let offset = (first.anchor_b - first.anchor_a).cross(normal);
        let pulled = body_b.inv_inertia * offset;
        let both = |x: Vec3, y: Vec3| x.dot(body_a.inv_inertia * y) + x.dot(body_b.inv_inertia * y);
        let q: Three = [
            [
                body_a.inv_mass + body_b.inv_mass + offset.dot(pulled),
                pulled.dot(e1),
                pulled.dot(e2),
            ],
            [pulled.dot(e1), both(e1, e1), both(e1, e2)],
            [pulled.dot(e2), both(e2, e1), both(e2, e2)],
        ];
        face_inverse(&phi, &q)
    }

    /// The normal solve of all the points together; `false`, with nothing changed, when the
    /// constraint has no block, its points are not all in the same soft regime (some apart, some
    /// in touch) or no set of active points fits (rounding).
    fn normal_block(
        &self,
        impulses: &mut Impulses,
        ends: &mut Ends,
        sweep: &Sweep,
        block: &Block,
    ) -> bool {
        let Some((error, (mass_scale, impulse_scale))) = self.normal_errors(ends, sweep) else {
            return false;
        };
        // The soft solve of one point, `x = m (-mass_scale (v + bias)) + (1 - impulse_scale) x0`,
        // for all the points at once: `K x / mass_scale + c = 0` with this `c`.
        let pushed = times(&block.coupling, impulses, self.count);
        let leak = (impulse_scale - 1.0) / mass_scale;
        let c: Column = from_fn(|i| error[i] + leak * pushed[i]);
        self.apply_solved(block, (&c, mass_scale), impulses, ends)
    }

    /// The speed along the normal plus the bias of every point, and the soft terms they share;
    /// `None` when the points do not all share them.
    fn normal_errors(&self, ends: &Ends, sweep: &Sweep) -> Option<(Column, (f32, f32))> {
        let mut error = [0.0; MAX_MANIFOLD_POINTS];
        let mut terms = [(0.0, 0.0); MAX_MANIFOLD_POINTS];
        for ((slot, term), point) in error
            .iter_mut()
            .zip(&mut terms)
            .zip(&self.points)
            .take(self.count)
        {
            let moved = (ends.b.shift - ends.a.shift)
                + (ends.b.turn.rotate(point.anchor_b) - ends.a.turn.rotate(point.anchor_a));
            let separation = moved.dot(self.normal) + point.base_separation;
            let (bias, mass_scale, impulse_scale) = sweep.terms(separation, &self.softness);
            *slot = self.normal.dot(ends.relative_velocity(point)) + bias;
            *term = (mass_scale, impulse_scale);
        }
        let first = terms[0];
        let shared = terms.iter().take(self.count).all(|&term| term == first);
        shared.then_some((error, first))
    }

    /// The speed along the normal each point is aimed at by the bounce: `restitution` times its
    /// approach speed for a point that bounces, zero for the others.
    fn bounce_aims(&self, impulses: &Impulses, approach: f32) -> [f32; MAX_MANIFOLD_POINTS] {
        let mut aims = [0.0; MAX_MANIFOLD_POINTS];
        let bouncing = self
            .points
            .iter()
            .zip(impulses.iter())
            .map(|(point, impulse)| bounces(point, impulse, approach).then_some(point));
        for (aim, point) in aims.iter_mut().zip(bouncing) {
            *aim = point.map_or(0.0, |point| self.restitution * point.relative_velocity);
        }
        aims
    }

    /// The bounce of all the points together, when at least one point bounces: the points that
    /// bounce are aimed at `restitution` times their approach speed, the others at no speed along
    /// the normal (card 9-139; before it a face needed every point to bounce, and the others went
    /// point by point, which gained energy when the body turned). `false`, with nothing changed,
    /// when no point bounces or no set of active points fits.
    fn restitute_block(
        &self,
        impulses: &mut Impulses,
        ends: &mut Ends,
        sweep: &Sweep,
        block: &Block,
    ) -> bool {
        let approach = -sweep.restitution_threshold;
        if self.restitution == 0.0 {
            return false;
        }
        let aims = self.bounce_aims(impulses, approach);
        if aims.iter().take(self.count).all(|&aim| aim == 0.0) {
            return false;
        }
        let pushed = times(&block.coupling, impulses, self.count);
        let mut c = [0.0; MAX_MANIFOLD_POINTS];
        for (((slot, point), push), aim) in c
            .iter_mut()
            .zip(&self.points)
            .zip(pushed)
            .zip(aims)
            .take(self.count)
        {
            *slot = self.normal.dot(ends.relative_velocity(point)) + aim - push;
        }
        self.apply_solved(block, (&c, 1.0), impulses, ends)
    }

    /// Solves the contact problem of `c` at `scale` and applies the totals; `false`, with nothing
    /// changed, when no set of active points fits.
    fn apply_solved(
        &self,
        block: &Block,
        (c, scale): (&Column, f32),
        impulses: &mut Impulses,
        ends: &mut Ends,
    ) -> bool {
        let solved = solve_contacts(&block.coupling, &block.inverse, self.count, c, scale);
        if let Some(totals) = solved {
            self.apply_totals(&totals, impulses, ends);
        }
        solved.is_some()
    }

    /// Sets the normal impulses of the points to `totals` and pushes the bodies by the change.
    fn apply_totals(
        &self,
        totals: &[f32; MAX_MANIFOLD_POINTS],
        impulses: &mut Impulses,
        ends: &mut Ends,
    ) {
        for ((point, accumulated), total) in self
            .points
            .iter()
            .zip(impulses.iter_mut())
            .zip(totals)
            .take(self.count)
        {
            let applied = accumulated.accumulate(*total - accumulated.normal);
            ends.push_along(point, self.normal, applied);
        }
    }
}

/// Whether the point bounces: it approached faster than the threshold (`approach` is minus the
/// threshold) and took a normal impulse in the step.
fn bounces(point: &Point, impulse: &Impulse, approach: f32) -> bool {
    point.relative_velocity <= approach && impulse.max_normal != 0.0
}

/// `K` times the normal impulses of the first `n` points.
fn times(k: &Square, impulses: &Impulses, n: usize) -> [f32; MAX_MANIFOLD_POINTS] {
    let mut out = [0.0; MAX_MANIFOLD_POINTS];
    for (slot, row) in out.iter_mut().zip(k).take(n) {
        *slot = row
            .iter()
            .zip(impulses)
            .take(n)
            .fold(0.0_f32, |sum, (entry, impulse)| {
                sum + entry * impulse.normal
            });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use base::math::Quat;
    use base::pool::Handle;

    const H: f32 = 1.0 / 240.0;

    fn handle(index: u32) -> BodyHandle<D3> {
        Handle::from_raw(index, 0)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1.0e-5 * b.abs().max(1.0)
    }

    fn same(a: [f32; 2], b: [f32; 2]) -> bool {
        a.map(f32::to_bits) == b.map(f32::to_bits)
    }

    fn sweep(use_bias: bool) -> Sweep {
        Sweep {
            inv_h: 1.0 / H,
            use_bias,
            push_speed: 3.0,
            slop: 0.001,
            restitution_threshold: 1.0,
        }
    }

    /// A unit-mass ball (inverse inertia of a sphere of radius 0.5) and a body that cannot move.
    fn bodies() -> (SolverBody, SolverBody) {
        let mut ball = SolverBody::at_rest();
        ball.inv_mass = 1.0;
        ball.inv_inertia = base::math::Mat3::from_scale(Vec3::new(10.0, 10.0, 10.0));
        (SolverBody::at_rest(), ball)
    }

    /// One contact point at the origin, the normal up, from the fixed body to the ball.
    fn constraint(
        separation: f32,
        friction: f32,
        restitution: f32,
    ) -> (Constraint, SolverBody, SolverBody) {
        let (fixed, ball) = bodies();
        let manifold = Manifold3::new(
            Vec3::Y,
            &[ContactPoint3 {
                point: Vec3::ZERO,
                separation,
            }],
        );
        let setup = Setup {
            bodies: [&fixed, &ball],
            centres: [Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.0, 0.5, 0.0)],
            surface: Surface {
                friction,
                restitution,
            },
            softness: Softness::new(30.0, 10.0, H),
        };
        let link = Link {
            first: handle(0),
            second: handle(1),
            a: 0,
            b: 1,
        };
        (Constraint::new(link, &manifold, &setup), fixed, ball)
    }

    fn solve_once(
        constraint: &mut Constraint,
        fixed: &mut SolverBody,
        ball: &mut SolverBody,
        use_bias: bool,
    ) {
        let mut ends = Ends { a: fixed, b: ball };
        constraint.solve(&mut ends, &sweep(use_bias));
    }

    fn bits(v: Vec3) -> [u32; 3] {
        [v.x, v.y, v.z].map(f32::to_bits)
    }

    /// A ball with a minus zero in every component of its velocity and spin, which a push of zero
    /// would turn into a plus zero.
    fn ball_with_minus_zeros(mut ball: SolverBody) -> SolverBody {
        ball.velocity = Vec3::new(-0.0, -0.0, -0.0);
        ball.spin = Vec3::new(-0.0, -0.0, -0.0);
        ball
    }

    #[test]
    fn a_point_that_takes_no_normal_impulse_leaves_the_bodies_as_they_were_bit_for_bit() {
        // Card 9-125: a gap of a metre cannot close within a sub-step at rest, so the point is
        // not pushed; the push of an impulse of zero is not made (it would turn a minus zero into
        // a plus zero).
        let (mut contact, mut fixed, ball) = constraint(1.0, 0.0, 0.0);
        let mut ball = ball_with_minus_zeros(ball);
        let (velocity, spin) = (bits(ball.velocity), bits(ball.spin));
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        assert_eq!(bits(ball.velocity), velocity);
        assert_eq!(bits(ball.spin), spin);
        assert_eq!(bits(fixed.velocity), bits(SolverBody::at_rest().velocity));
    }

    #[test]
    fn a_warm_start_of_impulses_that_are_all_zero_leaves_the_bodies_as_they_were_bit_for_bit() {
        // Card 9-126: nothing is carried over, so the warm start pushes nothing (it would turn
        // a minus zero into a plus zero).
        let (mut contact, mut fixed, ball) = constraint(1.0, 0.6, 0.0);
        let mut ball = ball_with_minus_zeros(ball);
        let (velocity, spin) = (bits(ball.velocity), bits(ball.spin));
        let mut ends = Ends {
            a: &mut fixed,
            b: &mut ball,
        };
        Pass::WarmStart.apply(&mut contact, &mut ends);
        assert_eq!(bits(ball.velocity), velocity);
        assert_eq!(bits(ball.spin), spin);
    }

    #[test]
    fn a_point_with_friction_held_at_zero_leaves_the_bodies_as_they_were() {
        // The friction of a point that carries no normal impulse is limited to zero; its impulse
        // of zero is not pushed either. The ball slides across at 3 m/s.
        let (mut contact, mut fixed, ball) = constraint(1.0, 0.6, 0.0);
        let mut ball = ball_with_minus_zeros(ball);
        ball.velocity = Vec3::new(3.0, -0.0, -0.0);
        let (velocity, spin) = (bits(ball.velocity), bits(ball.spin));
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        assert_eq!(bits(ball.velocity), velocity);
        assert_eq!(bits(ball.spin), spin);
    }

    /// Two contact points a metre apart on the normal through the fixed body, `gap` above it, and a
    /// ball that falls at `falling` m/s when the points are made (so each point approaches at
    /// `falling`), then is at rest with minus zeros in every component.
    fn two_points(
        gap: f32,
        restitution: f32,
        falling: f32,
    ) -> (Constraint, SolverBody, SolverBody) {
        let (fixed, mut ball) = bodies();
        ball.velocity = Vec3::new(0.0, -falling, 0.0);
        let at = |x: f32| ContactPoint3 {
            point: Vec3::new(x, 0.0, 0.0),
            separation: gap,
        };
        let manifold = Manifold3::new(Vec3::Y, &[at(-0.5), at(0.5)]);
        let setup = Setup {
            bodies: [&fixed, &ball],
            centres: [Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.0, 0.5, 0.0)],
            surface: Surface {
                friction: 0.0,
                restitution,
            },
            softness: Softness::new(30.0, 10.0, H),
        };
        let link = Link {
            first: handle(0),
            second: handle(1),
            a: 0,
            b: 1,
        };
        let contact = Constraint::new(link, &manifold, &setup);
        (contact, fixed, ball_with_minus_zeros(ball))
    }

    #[test]
    fn points_solved_together_that_take_no_normal_impulse_leave_the_bodies_as_they_were_bit_for_bit()
     {
        // Card 9-136: as card 9-125 for the points solved one by one, in the block path: a gap of a
        // metre cannot close within a sub-step at rest, the totals are zero and so is every push (it
        // would turn a minus zero into a plus zero).
        let (mut contact, mut fixed, mut ball) = two_points(1.0, 0.0, 0.0);
        let block = contact.block([&fixed, &ball]);
        assert!(block.solvable);
        let (velocity, spin) = (bits(ball.velocity), bits(ball.spin));
        let mut ends = Ends {
            a: &mut fixed,
            b: &mut ball,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut contact, &mut ends, &block);
        assert_eq!(bits(ball.velocity), velocity);
        assert_eq!(bits(ball.spin), spin);
    }

    #[test]
    fn a_bounce_that_changes_nothing_leaves_the_bodies_as_they_were_bit_for_bit() {
        // Card 9-136: a point that fell at 3 m/s and is already leaving at the bounce speed of
        // 1.5 m/s (restitution 0.5) is asked for an impulse of zero; it is not pushed (it would turn
        // a minus zero into a plus zero).
        let (mut contact, mut fixed, mut ball) = two_points(0.0, 0.5, 3.0);
        for impulse in &mut contact.impulses {
            let _ = impulse.accumulate(1.0);
        }
        ball.velocity = Vec3::new(-0.0, 1.5, -0.0);
        let (velocity, spin) = (bits(ball.velocity), bits(ball.spin));
        let mut ends = Ends {
            a: &mut fixed,
            b: &mut ball,
        };
        contact.restitute(&mut ends, &sweep(true));
        assert_eq!(bits(ball.velocity), velocity);
        assert_eq!(bits(ball.spin), spin);
    }

    fn lcg(state: &mut u64) -> f32 {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        f32::from(u16::try_from(*state >> 48).unwrap_or(0)) / 32_768.0 - 1.0
    }

    fn random_vec(state: &mut u64) -> Vec3 {
        Vec3::new(lcg(state), lcg(state), lcg(state))
    }

    /// A body that moves, with a velocity and a spin of its own (or one that cannot move).
    fn random_body(state: &mut u64, moves: bool) -> SolverBody {
        let mut body = SolverBody::at_rest();
        if moves {
            body.inv_mass = 1.0 + lcg(state).abs();
            body.inv_inertia = base::math::Mat3::from_scale(Vec3::new(8.0, 9.0, 11.0));
            body.velocity = random_vec(state);
            body.spin = random_vec(state);
        }
        body
    }

    /// A manifold of `points` points between body slots `a` and `b`, random in every number.
    fn random_constraint(
        state: &mut u64,
        points: usize,
        ends: (&SolverBody, &SolverBody),
        slots: (usize, usize),
    ) -> Constraint {
        let normal = random_vec(state).normalized().unwrap_or(Vec3::Y);
        let sources: Vec<ContactPoint3> = (0..points)
            .map(|_| ContactPoint3 {
                point: random_vec(state) * 0.5,
                separation: lcg(state) * 0.01,
            })
            .collect();
        let setup = Setup {
            bodies: [ends.0, ends.1],
            centres: [random_vec(state) * 0.5, random_vec(state) * 0.5],
            surface: Surface {
                friction: lcg(state).abs(),
                restitution: 0.0,
            },
            softness: Softness::new(30.0, 10.0, H),
        };
        let link = Link {
            first: handle(0),
            second: handle(1),
            a: slots.0,
            b: slots.1,
        };
        let mut made = Constraint::new(link, &Manifold3::new(normal, &sources), &setup);
        for slot in made.impulses.iter_mut().take(points) {
            slot.normal = lcg(state).abs();
            slot.tangent = [lcg(state) * 0.2, lcg(state) * 0.2];
        }
        made
    }

    fn same_body(x: &SolverBody, y: &SolverBody) -> bool {
        let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
        bits(x.velocity) == bits(y.velocity) && bits(x.spin) == bits(y.spin)
    }

    fn same_impulses(x: &Impulses, y: &Impulses) -> bool {
        x.iter().zip(y).all(|(p, q)| {
            p.normal.to_bits() == q.normal.to_bits()
                && same(p.tangent, q.tangent)
                && p.max_normal.to_bits() == q.max_normal.to_bits()
        })
    }

    /// Two constraints on four bodies, solved one after the other or side by side.
    fn solved(
        constraints: [&Constraint; 2],
        bodies: &[SolverBody; 4],
        sweep: &Sweep,
        together: bool,
    ) -> (Constraint, Constraint, [SolverBody; 4]) {
        let (mut one, mut two) = (*constraints[0], *constraints[1]);
        let [mut a1, mut b1, mut a2, mut b2] = *bodies;
        if together {
            let (first, second) = (one.shape, two.shape);
            let mut left = Side {
                shape: &first,
                impulses: &mut one.impulses,
                ends: Ends {
                    a: &mut a1,
                    b: &mut b1,
                },
            };
            let mut right = Side {
                shape: &second,
                impulses: &mut two.impulses,
                ends: Ends {
                    a: &mut a2,
                    b: &mut b2,
                },
            };
            solve_pair(&mut left, &mut right, sweep);
        } else {
            one.solve(
                &mut Ends {
                    a: &mut a1,
                    b: &mut b1,
                },
                sweep,
            );
            two.solve(
                &mut Ends {
                    a: &mut a2,
                    b: &mut b2,
                },
                sweep,
            );
        }
        (one, two, [a1, b1, a2, b2])
    }

    /// The bodies with a shift and a turn that are not the defaults, so that a pass that wrote one
    /// of the two would show.
    fn marked(bodies: &[SolverBody; 4]) -> [SolverBody; 4] {
        let turn = Quat::from_axis_angle(Vec3::Y, 0.4).unwrap_or(Quat::IDENTITY);
        bodies.map(|mut one| {
            one.shift = Vec3::new(0.1, -0.2, 0.3);
            one.turn = turn;
            one
        })
    }

    /// True when each body of `done` is as the body of `start` at the same place except in the
    /// velocity and the spin.
    fn only_velocities_differ(done: &[SolverBody], start: &[SolverBody]) -> bool {
        done.iter().zip(start).all(|(done, start)| {
            let mut done = *done;
            done.velocity = start.velocity;
            done.spin = start.spin;
            format!("{done:?}") == format!("{start:?}")
        })
    }

    /// True when two constraints solved side by side change only the velocities of their bodies.
    fn pair_changes_only_velocities(
        sources: [&Constraint; 2],
        bodies: &[SolverBody; 4],
        sweep: &Sweep,
    ) -> bool {
        let mut staged = [
            Staged {
                impulses: sources[0].impulses,
                a: bodies[0],
                b: bodies[1],
            },
            Staged {
                impulses: sources[1].impulses,
                a: bodies[2],
                b: bodies[3],
            },
        ];
        let [first, second] = &mut staged;
        solve_pair(
            &mut first.side(&sources[0].shape),
            &mut second.side(&sources[1].shape),
            sweep,
        );
        only_velocities_differ(&[first.a, first.b, second.a, second.b], bodies)
    }

    /// True when `pass` on `source` leaves every field of the two bodies as it was except the
    /// velocity and the spin.
    fn pass_changes_only_velocities(
        source: &Constraint,
        bodies: &[SolverBody; 2],
        pass: Pass,
    ) -> bool {
        let mut staged = Staged {
            impulses: source.impulses,
            a: bodies[0],
            b: bodies[1],
        };
        staged.run(&source.shape, pass);
        only_velocities_differ(&[staged.a, staged.b], bodies)
    }

    #[test]
    fn a_pass_over_a_constraint_changes_the_velocity_and_the_spin_of_its_bodies_and_nothing_else() {
        // The staged colour solve stores back only these two (card 8-105): if a pass ever changed
        // another field of a body, this test is red before a result is lost.
        let mut state = 0x00b0_d1e5_u64;
        for trial in 0..120_usize {
            let moves = trial % 5 != 0;
            let mut body = |n: usize| random_body(&mut state, moves || n.is_multiple_of(2));
            let bodies = marked(&[body(0), body(1), body(2), body(3)]);
            let first = [bodies[0], bodies[1]];
            let source =
                random_constraint(&mut state, 1 + trial % 4, (&first[0], &first[1]), (0, 1));
            let other = random_constraint(
                &mut state,
                1 + (trial / 4) % 4,
                (&bodies[2], &bodies[3]),
                (2, 3),
            );
            let sweep = sweep(trial % 2 == 0);
            let passes = [
                Pass::WarmStart,
                Pass::Solve(&sweep),
                Pass::Restitute(&sweep),
            ];
            assert!(
                passes
                    .into_iter()
                    .all(|pass| pass_changes_only_velocities(&source, &first, pass)),
                "{trial}"
            );
            assert!(
                pair_changes_only_velocities([&source, &other], &bodies, &sweep),
                "pair {trial}"
            );
        }
    }

    #[test]
    fn two_constraints_solved_side_by_side_equal_the_two_solved_one_after_the_other_bit_for_bit() {
        let mut state = 0x5eed_u64;
        for trial in 0..400_usize {
            let (points_one, points_two) = (1 + trial % 4, 1 + (trial / 4) % 4);
            // Every fifth trial has bodies that cannot move on one end (a floor).
            let moves = trial % 5 != 0;
            let mut body = |n: usize| random_body(&mut state, moves || n.is_multiple_of(2));
            let bodies = [body(0), body(1), body(2), body(3)];
            let one = random_constraint(&mut state, points_one, (&bodies[0], &bodies[1]), (0, 1));
            let two = random_constraint(&mut state, points_two, (&bodies[2], &bodies[3]), (2, 3));
            let sweep = sweep(trial % 2 == 0);

            let alone = solved([&one, &two], &bodies, &sweep, false);
            let together = solved([&one, &two], &bodies, &sweep, true);

            assert!(
                same_impulses(&alone.0.impulses, &together.0.impulses),
                "{trial}"
            );
            assert!(
                same_impulses(&alone.1.impulses, &together.1.impulses),
                "{trial}"
            );
            let bodies_same = alone
                .2
                .iter()
                .zip(&together.2)
                .all(|(x, y)| same_body(x, y));
            assert!(bodies_same, "{trial}");
        }
    }

    #[test]
    fn the_tangents_are_unit_perpendicular_and_right_handed_for_every_kind_of_normal() {
        let normals = [
            Vec3::X,
            -Vec3::X,
            Vec3::Y,
            -Vec3::Y,
            Vec3::Z,
            -Vec3::Z,
            Vec3::new(1.0, 1.0, 1.0).normalized().unwrap_or(Vec3::X),
            Vec3::new(-0.6, 0.0, 0.8),
            Vec3::new(0.5, -0.5, std::f32::consts::FRAC_1_SQRT_2),
            Vec3::new(0.58, 0.8, 0.1).normalized().unwrap_or(Vec3::X),
        ];
        for normal in normals {
            let [first, second] = tangents_of(normal);
            assert!(
                near(first.length(), 1.0) && near(second.length(), 1.0),
                "{normal:?}"
            );
            assert!(first.dot(normal).abs() < 1.0e-5, "{normal:?}");
            assert!(second.dot(normal).abs() < 1.0e-5, "{normal:?}");
            assert!(first.dot(second).abs() < 1.0e-5, "{normal:?}");
            assert!(
                (first.cross(second) - normal).length() < 1.0e-5,
                "{normal:?}"
            );
        }
    }

    #[test]
    fn a_disc_limit_keeps_the_direction_and_a_bad_bound_gives_zero() {
        assert!(same(within_cone([3.0, 4.0], 10.0), [3.0, 4.0]));
        let shrunk = within_cone([3.0, 4.0], 2.5);
        assert!(near(shrunk[0], 1.5) && near(shrunk[1], 2.0), "{shrunk:?}");
        assert!(same(within_cone([3.0, 4.0], 0.0), [0.0, 0.0]));
        assert!(same(within_cone([3.0, 4.0], -1.0), [0.0, 0.0]));
        assert!(same(within_cone([3.0, 4.0], f32::NAN), [0.0, 0.0]));
    }

    #[test]
    fn a_soft_solve_pushes_an_overlap_out_with_the_spring_terms() {
        let (mut contact, mut fixed, mut ball) = constraint(-0.01, 0.0, 0.0);
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        let soft = Softness::new(30.0, 10.0, H);
        // Unit mass, no approach: the speed given is mass_scale times the pull of the spring on
        // the overlap beyond the slop.
        let wanted = soft.mass_scale * soft.bias_rate * 0.009;
        assert!(
            near(ball.velocity.y, wanted),
            "{} against {wanted}",
            ball.velocity.y
        );
        assert_eq!(fixed.velocity, Vec3::ZERO);
    }

    #[test]
    fn the_relax_pass_pushes_a_resting_overlap_not_at_all() {
        let (mut contact, mut fixed, mut ball) = constraint(-0.01, 0.0, 0.0);
        solve_once(&mut contact, &mut fixed, &mut ball, false);
        assert!(ball.velocity.y.abs() < 1.0e-6);
    }

    #[test]
    fn the_overlap_is_read_from_the_relative_motion_of_both_bodies() {
        // Touching at the start; the first body moved up and the ball down by 1 cm each, so they
        // now overlap by 2 cm and the push has to answer that.
        let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.0, 0.0);
        fixed.inv_mass = 1.0;
        fixed.shift = Vec3::new(0.0, 0.01, 0.0);
        ball.shift = Vec3::new(0.0, -0.01, 0.0);
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        assert!(ball.velocity.y > 0.0, "{}", ball.velocity.y);
        assert!(fixed.velocity.y < 0.0, "{}", fixed.velocity.y);
    }

    #[test]
    fn the_turn_of_a_body_moves_its_anchor_when_the_overlap_is_read() {
        // Touching at a point 0.5 to the side of the ball's centre. The ball turns a quarter about
        // z, which carries that point to 0.5 below the centre, into the other body: an overlap.
        let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.0, 0.0);
        contact.shape.points[0].anchor_a = Vec3::ZERO;
        contact.shape.points[0].anchor_b = Vec3::new(0.5, 0.0, 0.0);
        contact.shape.points[0].base_separation = 0.0;
        ball.turn =
            Quat::from_axis_angle(Vec3::Z, -std::f32::consts::FRAC_PI_2).unwrap_or(Quat::IDENTITY);
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        assert!(ball.velocity.y > 0.1, "{}", ball.velocity.y);
    }

    #[test]
    fn friction_stops_a_sliding_ball_up_to_the_cone() {
        let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.5, 0.0);
        // Pressed down so that the normal impulse is known and the cone has a size.
        contact.impulses[0].normal = 1.0;
        ball.velocity = Vec3::new(0.3, 0.0, 0.4);
        solve_once(&mut contact, &mut fixed, &mut ball, true);
        // The ball is a unit mass at the point, so a tangent impulse changes its velocity by that
        // much (and spins it, which the anchor along the normal does not feed back into the
        // sliding speed): the cone is 0.5 times the normal impulse, so the 0.5 m/s of sliding is
        // cut by at most 0.5, along the direction of the sliding.
        let sliding = Vec3::new(ball.velocity.x, 0.0, ball.velocity.z).length();
        assert!(sliding < 0.5 && sliding > 0.0, "{sliding}");
    }

    #[test]
    fn a_slow_approach_does_not_bounce_and_a_fast_one_does() {
        for (approach, bounces) in [(-0.5_f32, false), (-5.0, true)] {
            let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.0, 1.0);
            contact.shape.points[0].relative_velocity = approach;
            contact.impulses[0].max_normal = 1.0;
            ball.velocity = Vec3::ZERO;
            let mut ends = Ends {
                a: &mut fixed,
                b: &mut ball,
            };
            contact.restitute(&mut ends, &sweep(false));
            assert_eq!(
                ball.velocity.y > 1.0,
                bounces,
                "approach {approach}: {:?}",
                ball.velocity
            );
        }
    }

    #[test]
    fn nothing_bounces_that_never_pushed() {
        let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.0, 1.0);
        contact.shape.points[0].relative_velocity = -5.0;
        contact.impulses[0].max_normal = 0.0;
        let mut ends = Ends {
            a: &mut fixed,
            b: &mut ball,
        };
        contact.restitute(&mut ends, &sweep(false));
        assert_eq!(ball.velocity, Vec3::ZERO);
    }

    #[test]
    fn a_resting_contact_below_the_threshold_with_a_push_does_not_bounce() {
        // Approach slower than the threshold but with a push in the record: the second condition
        // alone must not trigger a bounce.
        let (mut contact, mut fixed, mut ball) = constraint(0.0, 0.0, 1.0);
        contact.shape.points[0].relative_velocity = -0.2;
        contact.impulses[0].max_normal = 2.0;
        let mut ends = Ends {
            a: &mut fixed,
            b: &mut ball,
        };
        contact.restitute(&mut ends, &sweep(false));
        assert!(ball.velocity.y.abs() < 1.0e-6, "{:?}", ball.velocity);
    }

    fn load_scaling() -> LoadScaling {
        LoadScaling {
            hertz: 30.0,
            cap: 120.0,
            damping_ratio: 10.0,
            h: H,
        }
    }

    /// Whether two softnesses agree to within the rounding of the load.
    fn near_softness(x: Softness, y: Softness) -> bool {
        let close = |p: f32, q: f32| (p - q).abs() <= 1.0e-4 * p.abs().max(q.abs());
        close(x.bias_rate, y.bias_rate)
            && close(x.mass_scale, y.mass_scale)
            && close(x.impulse_scale, y.impulse_scale)
    }

    /// The impulse of the weight of a mass of 0.5 kg (inverse 2) over one sub-step.
    fn weight_impulse() -> f32 {
        0.5 * crate::core::soft::LOAD_REFERENCE_ACCELERATION * H
    }

    #[test]
    fn a_constraint_that_carried_four_times_its_weight_is_twice_as_stiff() {
        let (mut contact, _, _) = constraint(-0.01, 0.5, 0.0);
        contact.impulses[0].normal = 4.0 * weight_impulse();
        contact.scale_by_load(&load_scaling(), 2.0, false);
        assert!(near_softness(
            contact.softness(),
            Softness::new(60.0, 10.0, H)
        ));
        // Against a static body the same load gives twice that, as for every contact.
        let (mut against, _, _) = constraint(-0.01, 0.5, 0.0);
        against.impulses[0].normal = 4.0 * weight_impulse();
        against.scale_by_load(&load_scaling(), 2.0, true);
        assert!(near_softness(
            against.softness(),
            Softness::new(120.0, 10.0, H)
        ));
    }

    #[test]
    fn a_constraint_that_carried_nothing_or_its_own_weight_keeps_the_base_stiffness() {
        let (mut empty, _, _) = constraint(-0.01, 0.5, 0.0);
        empty.scale_by_load(&load_scaling(), 2.0, false);
        assert!(near_softness(
            empty.softness(),
            Softness::new(30.0, 10.0, H)
        ));
        let (mut own, _, _) = constraint(-0.01, 0.5, 0.0);
        own.impulses[0].normal = weight_impulse();
        own.scale_by_load(&load_scaling(), 2.0, false);
        assert!(near_softness(own.softness(), Softness::new(30.0, 10.0, H)));
    }

    #[test]
    fn only_the_points_of_the_manifold_count_and_two_bodies_that_cannot_move_change_nothing() {
        let (mut contact, _, _) = constraint(-0.01, 0.5, 0.0);
        // One point is live; an impulse left in a slot past it is not carried.
        contact.impulses[1].normal = 100.0 * weight_impulse();
        contact.scale_by_load(&load_scaling(), 2.0, false);
        assert!(near_softness(
            contact.softness(),
            Softness::new(30.0, 10.0, H)
        ));
        contact.impulses[0].normal = 4.0 * weight_impulse();
        let before = contact.softness();
        contact.scale_by_load(&load_scaling(), 0.0, false);
        assert_eq!(contact.softness(), before);
    }

    /// A unit cube (inverse mass 1, inverse inertia 6) resting on a body that cannot move,
    /// touching it at `corners` (x, z) of its bottom face and closing at `closing` m/s, with its
    /// block; the cube is the second body.
    fn cube_face(
        corners: &[(f32, f32)],
        closing: f32,
        restitution: f32,
    ) -> (Constraint, Block, SolverBody, SolverBody) {
        let floor = SolverBody::at_rest();
        let mut cube = SolverBody::at_rest();
        cube.inv_mass = 1.0;
        cube.inv_inertia = base::math::Mat3::from_scale(Vec3::new(6.0, 6.0, 6.0));
        cube.velocity = Vec3::new(0.0, -closing, 0.0);
        let points: Vec<ContactPoint3> = corners
            .iter()
            .map(|&(x, z)| ContactPoint3 {
                point: Vec3::new(x, 0.0, z),
                separation: 0.0,
            })
            .collect();
        let setup = Setup {
            bodies: [&floor, &cube],
            centres: [Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.0, 0.5, 0.0)],
            surface: Surface {
                friction: 0.0,
                restitution,
            },
            softness: Softness::new(30.0, 10.0, H),
        };
        let link = Link {
            first: handle(0),
            second: handle(1),
            a: 0,
            b: 1,
        };
        let constraint = Constraint::new(link, &Manifold3::new(Vec3::Y, &points), &setup);
        let block = constraint.block([&floor, &cube]);
        (constraint, block, floor, cube)
    }

    const CORNERS: [(f32, f32); 4] = [(0.5, 0.5), (0.5, -0.5), (-0.5, 0.5), (-0.5, -0.5)];

    fn normals(constraint: &Constraint) -> Vec<f32> {
        constraint
            .impulses
            .iter()
            .take(constraint.shape.count)
            .map(|impulse| impulse.normal)
            .collect()
    }

    #[test]
    fn a_blocked_solve_pushes_the_corners_of_a_flat_face_alike_and_turns_nothing() {
        let (mut blocked, block, mut floor, mut cube) = cube_face(&CORNERS, 2.0, 0.0);
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut blocked, &mut ends, &block);
        let pushed = normals(&blocked);
        assert!(pushed.iter().all(|&normal| normal > 0.0), "{pushed:?}");
        assert!(
            pushed
                .iter()
                .all(|normal| normal.to_bits() == pushed[0].to_bits()),
            "{pushed:?}"
        );
        assert_eq!(cube.spin, Vec3::ZERO);
        // Point by point, the corners take different shares and the cube turns.
        let (mut plain, _, mut floor, mut cube) = cube_face(&CORNERS, 2.0, 0.0);
        solve_once(&mut plain, &mut floor, &mut cube, true);
        let shares = normals(&plain);
        assert!(
            shares.iter().any(|&normal| !near(normal, shares[0])),
            "{shares:?}"
        );
        assert!(cube.spin.length() > 0.01, "{:?}", cube.spin);
    }

    #[test]
    fn a_blocked_solve_of_two_points_pushes_them_alike() {
        let (mut blocked, block, mut floor, mut cube) =
            cube_face(&[(0.5, 0.0), (-0.5, 0.0)], 2.0, 0.0);
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut blocked, &mut ends, &block);
        let pushed = normals(&blocked);
        assert!(
            pushed[0] > 0.0 && pushed[0].to_bits() == pushed[1].to_bits(),
            "{pushed:?}"
        );
        assert_eq!(cube.spin, Vec3::ZERO);
    }

    #[test]
    fn a_blocked_bounce_of_a_flat_face_leaves_at_the_restitution_and_turns_nothing() {
        let (mut blocked, block, mut floor, mut cube) = cube_face(&CORNERS, 2.0, 0.5);
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut blocked, &mut ends, &block);
        Pass::Restitute(&sweep(false)).apply_blocked(&mut blocked, &mut ends, &block);
        // Closing at 2 m/s with restitution 0.5: the cube leaves at 1 m/s, straight up.
        assert!(near(cube.velocity.y, 1.0), "{:?}", cube.velocity);
        assert_eq!(cube.spin, Vec3::ZERO);
        let pushed = normals(&blocked);
        assert!(
            pushed
                .iter()
                .all(|normal| normal.to_bits() == pushed[0].to_bits()),
            "{pushed:?}"
        );
    }

    /// The speeds along the normal of the four corners of the cube, the relative speed of the
    /// bodies there.
    fn corner_speeds(
        constraint: &Constraint,
        floor: &mut SolverBody,
        cube: &mut SolverBody,
    ) -> Vec<f32> {
        let ends = Ends { a: floor, b: cube };
        constraint
            .shape
            .points
            .iter()
            .take(constraint.shape.count)
            .map(|point| constraint.shape.normal.dot(ends.relative_velocity(point)))
            .collect()
    }

    #[test]
    fn a_face_where_one_point_does_not_bounce_takes_the_block_bounce_for_the_others() {
        // Two corners approach at 2 m/s, the other two do not (they separate at the start of the
        // step, at 0.5 m/s): the block bounce aims the two at 1 m/s and the others at 0, together.
        let prepare = || {
            let (mut face, block, mut floor, mut cube) = cube_face(&CORNERS, 2.0, 0.5);
            let mut ends = Ends {
                a: &mut floor,
                b: &mut cube,
            };
            Pass::Solve(&sweep(true)).apply_blocked(&mut face, &mut ends, &block);
            face.shape.points[2].relative_velocity = 0.5;
            face.shape.points[3].relative_velocity = 0.5;
            (face, block, floor, cube)
        };
        let (mut blocked, block, mut floor, mut cube) = prepare();
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Restitute(&sweep(false)).apply_blocked(&mut blocked, &mut ends, &block);
        let (mut apart, _, mut floor_apart, mut cube_apart) = prepare();
        let mut ends = Ends {
            a: &mut floor_apart,
            b: &mut cube_apart,
        };
        apart.restitute(&mut ends, &sweep(false));
        // Not the point-by-point result ...
        assert_ne!(cube.velocity.y.to_bits(), cube_apart.velocity.y.to_bits());
        // ... but the one the block solve gives: no corner moves into the floor, and the two
        // bouncing corners leave faster than the other two.
        let speeds = corner_speeds(&blocked, &mut floor, &mut cube);
        assert!(speeds.iter().all(|&speed| speed >= -1.0e-4), "{speeds:?}");
        assert!(
            speeds[..2]
                .iter()
                .all(|&speed| speed > speeds[2].max(speeds[3])),
            "{speeds:?}"
        );
    }

    #[test]
    fn a_contact_with_no_bounce_or_a_point_that_did_not_close_bounces_point_by_point() {
        // No restitution: the bounce changes nothing.
        let (mut still, block, mut floor, mut cube) = cube_face(&CORNERS, 2.0, 0.0);
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut still, &mut ends, &block);
        let before = (cube.velocity, normals(&still));
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Restitute(&sweep(false)).apply_blocked(&mut still, &mut ends, &block);
        assert_eq!((cube.velocity, normals(&still)), before);
        // Closing slower than the threshold of 1 m/s: no point bounces.
        let (mut slow, block, mut floor, mut cube) = cube_face(&CORNERS, 0.5, 1.0);
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Solve(&sweep(true)).apply_blocked(&mut slow, &mut ends, &block);
        let before = cube.velocity;
        let mut ends = Ends {
            a: &mut floor,
            b: &mut cube,
        };
        Pass::Restitute(&sweep(false)).apply_blocked(&mut slow, &mut ends, &block);
        assert_eq!(cube.velocity, before);
    }

    #[test]
    fn points_on_one_line_or_a_single_point_have_no_block() {
        let (_, block, _, _) = cube_face(&[(0.5, 0.0), (0.0, 0.0), (-0.5, 0.0)], 2.0, 0.0);
        assert!(!block.solvable);
        let (_, block, _, _) = cube_face(&[(0.5, 0.0)], 2.0, 0.0);
        assert!(!block.solvable);
        let (_, block, _, _) = cube_face(&CORNERS, 2.0, 0.0);
        assert!(block.solvable);
    }
}
