//! The world: fixed-capacity body storage with generation-checked handles, the step and the state
//! hash. Dimension-generic; the instance supplies the types through [`Dim`].
//!
//! Capacity is fixed when the world is built. Handles are issued by a `base::pool::Pool` (index
//! order, last freed first, generation checked); the bodies live in a plain vector of the same
//! length, so iteration is in slot-index order and nothing allocates after [`World::new`].

use super::MAX_BODIES;
use super::body::{Body, BodyDesc, BodyHandle, BodyKind, BodyTag};
use super::bounds::Bounds;
use super::broadphase::Broadphase;
use super::contact_run::ContactRun;
use super::dim::{Dim, Lever, Magnitude, Placed, Quantity};
use super::error::PhysicsError;
use super::execution::SolverExecution;
use super::hash::{HashBits, StateHasher};
use super::islands::Islands;
use super::joint::{JointDesc, JointEntry, JointHandle, JointTable};
use super::manifolds::{ContactManifold, ManifoldList, Overlap};
use super::pairs::{Pair, PairList};
use super::sleep::SleepConfig;
use super::solver::{ContactSolver, SolverConfig, SolverStats, StepFrame};
use super::sort::heap_sort_by_key;
use super::speed::SpeedPolicy;
use super::tree::ProxyId;
use base::fpenv::FpGuard;
use base::pool::Pool;

/// The margin, in metres, a fat box is grown by when the configuration does not say otherwise: a
/// body that moves less than this since its box was last stored costs the tree nothing.
pub const DEFAULT_BROADPHASE_MARGIN: f32 = 0.1;

/// The distance, in metres, within which two shapes that do not touch yet still get a contact (a
/// speculative contact, for bodies that would move into each other within the step): 2 centimetres,
/// four times the slop of `Box2D` v3.
pub const DEFAULT_SPECULATIVE_MARGIN: f32 = 0.02;

/// What a world is built from. The capacities are fixed for the life of the world.
pub struct WorldConfig<D: Dim> {
    /// The most bodies alive at once, at most [`MAX_BODIES`].
    pub max_bodies: u32,
    /// Acceleration of gravity in metres per second squared.
    pub gravity: D::Vec,
    /// The most overlapping pairs the pair list holds, at most [`MAX_PAIRS`](super::MAX_PAIRS).
    /// Pairs past it are counted, not stored (see [`PairList`]).
    pub max_pairs: u32,
    /// How far, in metres, the broadphase grows a body's box on every side, zero or more
    /// ([`DEFAULT_BROADPHASE_MARGIN`]). Pairs are pairs of grown boxes, so a larger margin finds
    /// more pairs and re-inserts a moving body less often.
    pub broadphase_margin: f32,
    /// The most manifolds the manifold list holds, at most [`MAX_PAIRS`](super::MAX_PAIRS). A
    /// manifold exists only for a pair whose shapes touch or are within the speculative margin, so
    /// this is normally far below `max_pairs`. Manifolds past it are counted, not stored (see
    /// [`ManifoldList`]).
    pub max_manifolds: u32,
    /// The most joints alive at once, at most [`MAX_JOINTS`](super::MAX_JOINTS); zero for a world
    /// without joints. Creating a joint past it is an error value, never a reallocation.
    pub max_joints: u32,
    /// The distance, in metres, up to which shapes that do not touch still get a contact, zero or
    /// more ([`DEFAULT_SPECULATIVE_MARGIN`]). A pair is a candidate only when the fat boxes of the
    /// broadphase overlap, so a margin above the broadphase margin is not reached for every pair; it
    /// is not checked. A box pair can also give no contact inside the margin when the closest
    /// corners are further apart than the margin (the separating axes alone are within it).
    pub speculative_margin: f32,
    /// The tunables of the contact solver ([`SolverConfig::DEFAULT`]).
    pub solver: SolverConfig,
    /// The tunables of sleeping ([`SleepConfig::DEFAULT`]: on, 0.5 s, 0.05 m/s, 2 degrees per
    /// second). A sleeping island is not moved by the step; see [`SleepConfig`].
    pub sleep: SleepConfig,
}

// Written by hand: `#[derive]` would add the bound `D: Clone` (ADR-0018, Rust friction 3).
impl<D: Dim> Clone for WorldConfig<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Dim> Copy for WorldConfig<D> {}

/// A live body and the handle that names it.
pub(super) struct Slot<D: Dim> {
    pub(super) handle: BodyHandle<D>,
    pub(super) body: Body<D>,
    /// The body's leaf in the static or the dynamic tree, by its kind. The leaf id is the slot index.
    pub(super) proxy: ProxyId,
}

/// A rigid-body world.
pub struct World<D: Dim> {
    handles: Pool<BodyTag<D>>,
    slots: Vec<Option<Slot<D>>>,
    capacity: u32,
    gravity: D::Vec,
    steps: u64,
    broadphase: Broadphase<D>,
    manifolds: ManifoldList<D>,
    joints: JointTable<D>,
    speculative_margin: f32,
    /// The solver's restitution threshold, which the parting at a time of impact uses too (card 9-63).
    restitution_threshold: f32,
    /// The step time of the last step, which the contacts made after it were reached with (card
    /// 9-52); zero until the first step.
    step_dt: f32,
    /// The thinnest shape the boxes of the broadphase were last grown against (card 9-60).
    grown_thinnest: f32,
    /// The step time the boxes of the broadphase were last grown for (card 9-60).
    grown_dt: f32,
    /// True when a body was made, destroyed or given a velocity since the boxes were grown, so
    /// that the next step grows them again first (card 9-60).
    boxes_stale: bool,
    solver: D::Solver,
    /// Whether bodies keep their angular momentum ([`SolverConfig::gyroscopic`], card 8-26).
    gyroscopic: bool,
    sleep: SleepConfig,
    /// What a step does with a speed beyond the bounds (card 8-50); refuse by default.
    speed_policy: SpeedPolicy,
    /// Bodies the last step clamped (always zero under [`SpeedPolicy::Refuse`]).
    clamped: usize,
    /// The bodies whose speed passed the bound in the last step, which that step refused as
    /// [`PhysicsError::Diverged`] (card 8-49); capacity reserved for every body, so filling it
    /// allocates nothing.
    diverged: Vec<BodyHandle<D>>,
    /// The islands of the manifolds of the last step and the rest timers of the bodies.
    islands: Islands,
    /// Copies of the bodies the solver advances; the step commits them only when all are valid.
    scratch: Vec<Option<Body<D>>>,
    /// The fraction of its way each copy of `scratch` keeps (card 9-59); kept so that the order of
    /// the bodies does not change what a body meets.
    held: Vec<Option<Hit<D>>>,
    /// The part of its way each copy of `scratch` keeps in a round of the time of impact: that of
    /// its own hit, or the earliest of the bodies it is joined to (card 9-72: a joint group is held
    /// back together).
    parts: Vec<Option<f32>>,
    /// Which copies of `scratch` an earlier round of this step held back, so that their paths are
    /// shorter than at the start of the step (card 9-72).
    reshaped: Vec<bool>,
    /// The path of each body in a round of the time of impact ([`path_of`]), `None` for an empty
    /// slot: worked out once a round, not once for every pair a followed body looks at (card 9-78).
    paths: Vec<Option<D::Bounds>>,
    /// The spans of the paths along the sweep axis, for all the bodies and for the followed ones
    /// ([`SweepLists`], cards 9-84, 9-98).
    sweeps: SweepLists,
    /// The joint group of each slot in this step (card 9-72): the smallest slot of the dynamic
    /// bodies joined to it, directly or along a chain; its own slot when it is joined to none.
    group: Vec<usize>,
    /// The mass of each group, at the slot of its smallest body, and how many bodies it has.
    group_mass: Vec<(f32, u32)>,
    /// The slots of the bodies the time of impact follows in this step (card 9-62).
    followed: Vec<usize>,
    /// The slots a body that is not followed looks at in a round of the time of impact: the
    /// followed ones, and from the second round on those an earlier round held back, so a slow
    /// neighbour does not run on into a body that was held (card 9-104). Sorted; room for every
    /// body, so adding one allocates nothing.
    reach: Vec<usize>,
    /// The swing of each body followed for its turn alone in this step (card 9-74), by slot.
    turn_only: Vec<Option<f32>>,
    /// True when bodies were created or destroyed since the pairs and manifolds were made.
    contacts_stale: bool,
    /// The contact tests through a scheduler, when the execution has one (card 8-104).
    contact_run: Option<ContactRun<D>>,
}

/// The live body `handle` names in `slots`, or `StaleHandle`.
pub(super) fn live_slot<D: Dim>(
    slots: &[Option<Slot<D>>],
    handle: BodyHandle<D>,
) -> Result<&Slot<D>, PhysicsError> {
    slots
        .get(handle.index() as usize)
        .and_then(Option::as_ref)
        .filter(|slot| slot.handle == handle)
        .ok_or(PhysicsError::StaleHandle)
}

/// Copies the body the solver advanced into its slot; an empty slot or copy changes nothing.
fn store<D: Dim>(slot: &mut Option<Slot<D>>, copy: Option<&Body<D>>) {
    if let (Some(slot), Some(copy)) = (slot.as_mut(), copy) {
        slot.body = *copy;
    }
}

/// The thinnest size of any shape in the world ([`Dim::thickness`]): a body that moves more than this
/// in one step can pass some shape of the world, so its box is grown (card 9-58).
fn thinnest_shape<D: Dim>(slots: &[Option<Slot<D>>]) -> f32 {
    slots
        .iter()
        .flatten()
        .map(|slot| D::thickness(&slot.body.shape()))
        .fold(f32::INFINITY, f32::min)
}

/// A slot index as the joint table names it.
fn slot_number(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

/// The most rounds of holding back in a step (card 9-67): each round searches the paths the one
/// before shortened, so a chain of bodies held back one by another needs one round per link. Four
/// until card 9-72, when rows of six to eight bodies passed through themselves at 100 to 250 m/s;
/// eight covers the rows of eight that are tested. The rounds stop at the first that holds nothing.
const TRAVEL_ROUNDS: usize = 8;

/// Halvings of the part of the brake that [`World::brake`] looks for when the whole brake takes a body
/// beyond the bounds of motion (the part is found to a millionth of the whole).
const PARTIAL_ROUNDS: usize = 20;

/// The most steps of the search for the time of impact of one pair.
const IMPACT_STEPS: usize = 16;

/// The search stops when the gap is down to this part of the speculative margin.
const IMPACT_REACHED: f32 = 0.9;

/// Each step of the search leaves this part of the speculative margin before the other shape.
const IMPACT_LEFT: f32 = 0.5;

/// The most steps of the search for where a pair held back touches ([`time_to_touch`]).
const TOUCH_STEPS: usize = 64;

/// A pair held back touches when the gap is down to this part of the speculative margin (0.2 mm
/// at the default margin).
const TOUCH_REACHED: f32 = 0.01;

/// How far along `direction` the body `start` may go before it meets `other`, as a distance from
/// the start of the step, and the normal there; `None` when it does not within `length` (card
/// 9-59). Conservative advancement: the body moves by the gap less half a margin each time, at most
/// sixteen times; if that is not enough it stops where it got to.
fn distance_to_impact<D: Dim>(
    start: &Placed<D>,
    direction: D::Vec,
    length: f32,
    other: &Placed<D>,
    margin: f32,
) -> Option<(f32, D::Vec)> {
    let mut at = 0.0_f32;
    let mut normal = None;
    for _ in 0..IMPACT_STEPS {
        let moving = Placed::new(start.shape, start.position + direction * at, start.rotation);
        let (gap, seen) = D::gap_ahead(&moving, other, direction, length - at + margin)?;
        normal = Some(seen);
        // Inside the speculative margin the next step's contact takes over.
        if gap <= margin * IMPACT_REACHED {
            return Some((at, seen));
        }
        if at >= length {
            return None;
        }
        at = (at + gap - margin * IMPACT_LEFT).min(length);
    }
    normal.map(|seen| (at, seen))
}

/// How far a point of the body that went from `begun` to `ended` moves by the body's turn in the
/// step, at most: the turn times the reach of the shape (card 9-71); zero for a body that did not
/// turn.
fn swing<D: Dim>(begun: &Body<D>, ended: &Body<D>) -> f32 {
    let turn = D::turn(begun.rotation(), ended.rotation());
    if turn > 0.0 {
        turn * D::reach(&ended.shape())
    } else {
        0.0
    }
}

/// The box a body covers from where it began a step (`begun`) to where it ended it (`ended`), grown
/// by its [`swing`] when it turned: every orientation on the way is that close to one of the ends.
fn path_of<D: Dim>(begun: &Body<D>, ended: &Body<D>) -> D::Bounds {
    let path = begun.bounds().union(&ended.bounds());
    let swing = swing(begun, ended);
    if swing > 0.0 {
        path.fattened(swing)
    } else {
        path
    }
}

/// The shape of the body that went from `begun` to `ended` at `position`, turned by the part `t` of
/// its turn in the step (card 9-71).
fn pose<D: Dim>(begun: &Body<D>, ended: &Body<D>, position: D::Vec, t: f32) -> Placed<D> {
    let rotation = D::turned(begun.rotation(), ended.rotation(), t);
    Placed::new(ended.shape(), position, rotation)
}

/// Where in the step a pair already deeper inside each other than `margin` where its search
/// begins (`start`, `other`) is held (card 9-72): when its relative `way` along the normal of its
/// contact takes it deeper by clearly more than the margin, at the part of the step that takes it
/// the margin deeper; otherwise nowhere, so a pair that parts, or slides sinking by no more than
/// that, keeps its whole way. Before the card such a pair was left to its contact, and a row of
/// bodies that started inside each other passed through itself from 100 m/s.
fn sinking_in<D: Dim>(
    start: &Placed<D>,
    other: &Placed<D>,
    way: D::Vec,
    margin: f32,
) -> Option<(f32, D::Vec)> {
    let (_, normal) = D::gap_between(start, other, margin)?;
    let closing = D::along(way, normal);
    // Clearly deeper, so that a pair held at the margin is not held again by rounding in the next
    // round (independent review of card 9-72).
    (closing * IMPACT_REACHED > margin).then(|| (margin / closing, normal))
}

/// Where in the step (a part from 0 to 1) the body that went from `begun` to `ended` first meets
/// the one that went from `other_begun` to `other_ended` when either turned (card 9-71), and the
/// normal there; `None` when they do not meet. Both are moved by their way and turned as they go;
/// conservative advancement, like [`distance_to_impact`], where the gap closes by the way along
/// the normal and by the [`swing`] of both at most. A pair already within the margin where its
/// search begins is left to its contact unless its way closes it, and a search that does not come
/// within the margin in its steps holds nothing (a turn can keep the gap from closing, so where it
/// got to need not be near anything; independent review of card 9-71).
fn part_to_impact<D: Dim>(
    (begun, ended): (&Body<D>, &Body<D>),
    (other_begun, other_ended): (&Body<D>, &Body<D>),
    margin: f32,
) -> Option<(f32, D::Vec)> {
    let mine = ended.position() + begun.position() * -1.0;
    let way = mine + (other_ended.position() + other_begun.position() * -1.0) * -1.0;
    let swings = swing(begun, ended) + swing(other_begun, other_ended);
    let most = way.length_squared().sqrt() + swings;
    let mut t = 0.0_f32;
    for _ in 0..IMPACT_STEPS {
        let moving = pose(begun, ended, begun.position() + way * t, t);
        let other = pose(other_begun, other_ended, other_begun.position(), t);
        let (gap, seen) = D::gap_between(&moving, &other, most * (1.0 - t) + margin)?;
        let by_way = D::along(way, seen);
        if gap <= margin * IMPACT_REACHED {
            return (t > 0.0 || by_way > 0.0).then_some((t, seen));
        }
        if t >= 1.0 {
            return None;
        }
        t = (t + (gap - margin * IMPACT_LEFT) / (by_way.max(0.0) + swings)).min(1.0);
    }
    None
}

/// The shape of `body` as it will be after `time`, moving and turning on at its speeds.
fn ahead<D: Dim>(body: &Body<D>, time: f32) -> Placed<D> {
    Placed::new(
        body.shape(),
        body.position() + body.linear_velocity() * time,
        D::advance_rotation(body.rotation(), body.angular_velocity(), time),
    )
}

/// How long after now the bodies `first` and `second`, held back by their time of impact within
/// `margin` of each other, first touch as they move and turn on, searched up to `horizon` (card
/// 9-92); none when they do not touch by then. The search held them up to 90% of the margin
/// apart, and a turning body closes at another speed, or passes by, when it gets there: a tumbling
/// plate parted where it was held left a thin slab at 1.43 m/s, where a rigid hit where it touches
/// gives 0.67. Each step moves them as far as the gap allows at the most they close (their speed
/// apart and the turn of each times its reach), so the first touch is not passed. Gives the time
/// and the gap left then; none as well if the steps run out first.
fn time_to_touch<D: Dim>(
    first: &Body<D>,
    second: &Body<D>,
    (horizon, margin): (f32, f32),
) -> Option<(f32, f32, D::Vec)> {
    let swing =
        |body: &Body<D>| body.angular_velocity().length_squared().sqrt() * D::reach(&body.shape());
    let apart = first.linear_velocity() + second.linear_velocity() * -1.0;
    let most = apart.length_squared().sqrt() + swing(first) + swing(second);
    let limit = most * horizon + margin;
    let mut time = 0.0_f32;
    for _ in 0..TOUCH_STEPS {
        let (gap, normal) = D::gap_between(&ahead(first, time), &ahead(second, time), limit)?;
        if gap <= margin * TOUCH_REACHED {
            return Some((time, gap, normal));
        }
        let next = time + gap / most;
        if next > horizon {
            return None;
        }
        time = next;
    }
    None
}

/// Puts the copy in `slot` at `position`, turned to `rotation` (card 9-92).
fn place_copy<D: Dim>(
    scratch: &mut [Option<Body<D>>],
    (slot, position, rotation): (usize, D::Vec, D::Rot),
) {
    if let Some(Some(body)) = scratch.get_mut(slot) {
        body.place(position, rotation);
    }
}

/// A body's first meeting in a step with a followed body (or a followed body's with any other): the
/// fraction of the step, the normal (from it to what it met) and the slot of what it met (cards
/// 9-61, 9-63).
type Hit<D> = (f32, <D as Dim>::Vec, usize);

/// How far a body went in the step, from `begun` to `ended`.
fn way_length<D: Dim>(begun: &Body<D>, ended: &Body<D>) -> f32 {
    (ended.position() + begun.position() * -1.0)
        .length_squared()
        .sqrt()
}

/// How the body that went from `begun` to `ended` is followed by its time of impact.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Follow {
    /// Not followed.
    No,
    /// Dynamic, [`is_far`] (card 9-71: a body whose corners move fast by turning is followed too;
    /// card 9-128: a straight way counts from a shorter distance), and its way not farther than
    /// [`Dim::follow_cap`] (card 9-59).
    Fast,
    /// Dynamic and below the limit, but its [`swing`] farther than its own thinnest size (card
    /// 9-74): a thin body that turns this fast can sweep through a thin shape, and its contacts do
    /// not reach ahead of a turn. Searched only against shapes thinner than the swing
    /// ([`is_searched`]; the review: a tumbling plate that landed on a thick floor and was parted by
    /// the push hopped up, where its contact lets it roll on). Holds the swing in metres.
    Turning(f32),
}

/// True when a way of `length`, with `swung` more by turning, is far enough for the time of impact:
/// the two together past [`Dim::follow_limit`], or the way alone past [`Dim::follow_way_limit`].
fn is_far<D: Dim>(length: f32, swung: f32) -> bool {
    length + swung > D::follow_limit() || length > D::follow_way_limit()
}

fn follow_of<D: Dim>(begun: &Body<D>, ended: &Body<D>) -> Follow {
    if ended.kind() != BodyKind::Dynamic {
        return Follow::No;
    }
    let length = way_length(begun, ended);
    let swung = swing(begun, ended);
    if is_far::<D>(length, swung) {
        return if length <= D::follow_cap() {
            Follow::Fast
        } else {
            Follow::No
        };
    }
    if swung > D::thickness(&ended.shape()) {
        Follow::Turning(swung)
    } else {
        Follow::No
    }
}

/// The levers of the two bodies at the point where they meet (card 9-70): `None` where the
/// dimension or the contact gives none.
type Levers<D> = Option<(Lever<D>, Lever<D>)>;

/// The push (an impulse) that `first` gives `second` along `normal` (from `first` to `second`)
/// when two bodies held back to their time of impact are parted (cards 9-61 to 9-63): one push,
/// equal and opposite, worked out from the speeds they have now, as the contact solver would part
/// them (the larger of their restitutions when they close at least `threshold`, none below it);
/// `None` when they do not close or neither can move. With `levers` the closing speed and the
/// mass are those at the point where they meet, so the push turns them too (card 9-70): linear
/// and angular momentum are kept and no energy is added. A pair whose two hits name each other is
/// parted once (after the first push they no longer close).
fn parting_push<D: Dim>(
    first: &Side<'_, D>,
    second: &Side<'_, D>,
    normal: D::Vec,
    threshold: f32,
) -> Option<f32> {
    let spin = |side: &Side<'_, D>| side.lever.map_or(0.0, |lever| lever.spin_speed);
    let closing = D::along(first.body.linear_velocity(), normal)
        - D::along(second.body.linear_velocity(), normal)
        + (spin(first) - spin(second));
    let (moving, reach) = give(first, second);
    if !(closing > 0.0 && moving > 0.0) {
        return None;
    }
    let bounce = if closing >= threshold {
        first.body.restitution().max(second.body.restitution())
    } else {
        0.0
    };
    Some((1.0 + bounce) * closing / (moving + reach))
}

/// How much a push moves the bodies of a pair at the point where they meet (card 9-90, shared by
/// [`parting_push`] and the friction of its push): the sum of their inverse masses, and the sum of
/// the reaches of their levers there (zero for a side without one).
fn give<D: Dim>(first: &Side<'_, D>, second: &Side<'_, D>) -> (f32, f32) {
    let reach = |side: &Side<'_, D>| side.lever.map_or(0.0, |lever| lever.reach);
    (
        first.inverse_mass + second.inverse_mass,
        reach(first) + reach(second),
    )
}

/// Puts `saved` back into the copy in `slot` of the step, if there is both.
fn restore<D: Dim>(slot: Option<&mut Option<Body<D>>>, saved: Option<(D::Vec, D::Ang)>) {
    if let (Some(Some(body)), Some(velocities)) = (slot, saved) {
        body.restore_velocities(velocities);
    }
}

/// `yes` when `condition` holds, else `no`.
fn choose(condition: bool, yes: f32, no: f32) -> f32 {
    if condition { yes } else { no }
}

/// What [`World::brake`] needs to brake a pair by any part of its push, and to put it back: the
/// slots and groups of its two ends, the direction of the push, the turn each end takes from it
/// and the velocities the two copies had before the brake (card 9-120).
struct BrakeRun<D: Dim> {
    ends: [(usize, Option<usize>); 2],
    along: D::Vec,
    turns: [Option<Lever<D>>; 2],
    saved: [Option<(D::Vec, D::Ang)>; 2],
}

/// One body of a pair that [`parting_push`] parts (card 9-72): the body, the inverse mass the
/// push sees (of its whole joint group when it has one) and its lever at the meeting point (none
/// for a body of a group, which the push moves alike, without a turn).
struct Side<'a, D: Dim> {
    body: &'a Body<D>,
    inverse_mass: f32,
    lever: Option<Lever<D>>,
}

/// Gives a body that can move the share of a parting push of `amount` along `normal` that its
/// mass takes, and the turn `lever` gives it (card 9-70); a body that cannot move (static,
/// kinematic) is not pushed, so its state stays as it was.
fn shove<D: Dim>(body: &mut Body<D>, normal: D::Vec, amount: f32, lever: Option<Lever<D>>) {
    if body.inverse_mass() <= 0.0 {
        return;
    }
    body.push_along(normal, amount * body.inverse_mass());
    if let Some(lever) = lever {
        body.push_turn(lever.turn * amount);
    }
}

/// The part of the speculative margin that the boxes around the shapes of a pair may need to be
/// parted by along an axis ([`Dim::shallower_than`]) for [`impact_with`] to skip the depth at the
/// start of the step (card 9-96): the depth of such a pair is no more than twice that move (the
/// margin), the rest being the tolerance of the manifold. The test of the bounds costs less than
/// the depth, and most pairs a followed swarm in touch looks at are ruled out by it.
const RULED_OUT_SHARE: f32 = 0.5;

/// Where in the step the body that went from `begun` to `ended` first meets the one that went
/// from `other_begun` to `other_ended` (card 9-61): the two are searched by their motion together,
/// from where both began, so two bodies that cross meet; in the first round of the step only when
/// they close far enough ([`is_far`]; bodies that move together are left to their
/// contacts), in a later round only when the rounds before left them inside each other deeper than
/// the speculative margin and they were not where their search begins (card 9-67). The caller has
/// found that their paths overlap ([`travel_fraction`], card 9-78).
fn impact_with<D: Dim>(
    (begun, ended): (&Body<D>, &Body<D>),
    (slot, other_begun, other_ended): (usize, &Body<D>, &Body<D>),
    (margin, round): (f32, Option<bool>),
) -> Option<Hit<D>> {
    let mine = ended.position() + begun.position() * -1.0;
    let theirs = other_ended.position() + other_begun.position() * -1.0;
    let way = mine + theirs * -1.0;
    let length = way.length_squared().sqrt();
    let swings = swing(begun, ended) + swing(other_begun, other_ended);
    let start = pose(begun, ended, begun.position(), 0.0);
    let other = pose(other_begun, other_ended, other_begun.position(), 0.0);
    if !D::shallower_than(&start, &other, margin * RULED_OUT_SHARE)
        && D::depth(&start, &other) > margin
    {
        return sinking_in::<D>(&start, &other, way, margin)
            .map(|(part, normal)| (part, normal, slot));
    }
    // A later round searches a pair the rounds before left inside each other, and (card 9-72) a
    // fast pair one of which they held back, unless it ends in touch: the shorter path of a body
    // held back can lie across the way of another, which then passes through it and ends beyond
    // it, inside nothing (a row of bodies passed through itself).
    let fast = is_far::<D>(length, swings);
    // A slower pair (card 9-72) is searched too when it begins the step apart, beyond the margin,
    // and its way can close the gap: its contact was made from the speeds at the start of the
    // step, and a hit earlier in the step can make it close faster (a row passed through itself
    // at 60 m/s). A pair in touch at the start is left to its contact, as before.
    let closes_a_gap = || {
        D::gap_between(&start, &other, length + swings + margin)
            .is_some_and(|(gap, _)| gap > margin)
    };
    let searched = match round {
        None => fast || (length + swings > 0.0 && closes_a_gap()),
        Some(reshaped) => {
            let (end, other_end) = (ended.placed(), other_ended.placed());
            // Card 9-116: a pair that ends in touch is left to its contact unless it crossed on
            // the way (the one behind ended beyond the other): it then passed through it.
            let apart_before = (other_begun.position() + begun.position() * -1.0).length_squared();
            let apart_after = (other_ended.position() + ended.position() * -1.0).length_squared();
            // Twice the way's share of the offset before: it is above zero when the way closes
            // on the other body and below twice the way's square when the body is now beyond it.
            let along = apart_before + length * length - apart_after;
            let crossed = along > 0.0 && along < 2.0 * length * length;
            D::depth(&end, &other_end) > margin
                || (reshaped
                    && fast
                    && (crossed || D::gap_between(&end, &other_end, margin).is_none()))
        }
    };
    if !(searched && length + swings > 0.0 && length <= 2.0 * D::follow_cap()) {
        return None;
    }
    // Card 9-71: a pair of which either body turned is searched with the turn; any other as before.
    let (part, normal) = if swings > 0.0 {
        part_to_impact((begun, ended), (other_begun, other_ended), margin)?
    } else {
        let (at, normal) =
            distance_to_impact::<D>(&start, way * (1.0 / length), length, &other, margin)?;
        (at / length, normal)
    };
    (part < 1.0).then_some((part, normal, slot))
}

/// Puts `slot` in the sorted `slots` unless it is there (card 9-104); allocates nothing while the
/// vector has room.
fn insert_sorted(slots: &mut Vec<usize>, slot: usize) {
    if let Err(at) = slots.binary_search(&slot) {
        slots.insert(at, slot);
    }
}

/// The smallest slot of the group that `index` is in, along the links of `group`.
fn root_of(group: &[usize], mut index: usize) -> usize {
    while let Some(&next) = group.get(index).filter(|&&next| next != index) {
        index = next;
    }
    index
}

/// Adds a body of `mass` (none for an empty slot) to the group whose root is `root`.
fn count_in(totals: &mut [(f32, u32)], root: usize, mass: Option<f32>) {
    if let (Some(mass), Some(total)) = (mass, totals.get_mut(root)) {
        total.0 += mass;
        total.1 += 1;
    }
}

/// Joins the groups of `a` and `b`; the smaller root stays the root, so the result does not
/// depend on the order of the joints.
fn unite(group: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (root_of(group, a), root_of(group, b));
    if let Some(link) = group.get_mut(ra.max(rb)) {
        *link = ra.min(rb);
    }
}

/// Spreads the parts of `parts` along the joints of `joints` (card 9-72): each dynamic body joined
/// to a body held back keeps no more of its way than that body, so the joint group is held back
/// together and its joints are not torn by the time of impact; a chain is covered by repeating,
/// at most once per joint.
fn join_parts<D: Dim>(
    parts: &mut [Option<f32>],
    joints: &[JointEntry<D>],
    scratch: &[Option<Body<D>>],
) {
    let movable = |index: usize| matches!(scratch.get(index), Some(Some(body)) if body.kind() == BodyKind::Dynamic);
    for _ in 0..joints.len() {
        let changed = joints.iter().fold(false, |changed, entry| {
            ends_of(entry).is_some_and(|ends| join_two(parts, ends, &movable)) | changed
        });
        if !changed {
            return;
        }
    }
}

/// The slots of the two bodies of a joint.
fn ends_of<D: Dim>(entry: &JointEntry<D>) -> Option<(usize, usize)> {
    let first = usize::try_from(entry.first.index()).ok()?;
    Some((first, usize::try_from(entry.second.index()).ok()?))
}

/// Gives both ends `a` and `b` of one joint the earlier of their parts, where they can move; true
/// when a part changed.
fn join_two(
    parts: &mut [Option<f32>],
    (a, b): (usize, usize),
    movable: &impl Fn(usize) -> bool,
) -> bool {
    let earliest = match (
        parts.get(a).copied().flatten(),
        parts.get(b).copied().flatten(),
    ) {
        (Some(x), Some(y)) => x.min(y),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => return false,
    };
    let mut changed = false;
    for end in [a, b] {
        let Some(part) = parts.get_mut(end).filter(|_| movable(end)) else {
            continue;
        };
        if part.is_none_or(|kept| kept > earliest) {
            *part = Some(earliest);
            changed = true;
        }
    }
    changed
}

/// The earlier of two hits; of two at the same time, the one of the lower slot, whichever order
/// they come in (card 9-84: a followed body looks at the paths near its own in the order of the
/// sweep; every body's hit is worked out before any is held back).
fn earlier<D: Dim>(first: Hit<D>, second: Hit<D>) -> Hit<D> {
    if first.0 < second.0 || (first.0 <= second.0 && first.2 <= second.2) {
        first
    } else {
        second
    }
}

/// The bodies of a step and the rule it searches by, for [`travel_fraction`].
struct Travel<'a, D: Dim> {
    slots: &'a [Option<Slot<D>>],
    scratch: &'a [Option<Body<D>>],
    joints: &'a JointTable<D>,
    /// The slots of the followed bodies, in order.
    followed: &'a [usize],
    /// The swing of each body followed for its turn alone ([`Follow::Turning`]).
    turn_only: &'a [Option<f32>],
    margin: f32,
    /// True after the first round of the step ([`impact_with`]).
    later: bool,
    /// Which bodies an earlier round of the step held back.
    reshaped: &'a [bool],
    /// The path of each body in this round ([`list_paths`]).
    paths: &'a [Option<D::Bounds>],
    /// The spans of the paths along the sweep axis ([`list_swept`]).
    swept: Sweep<'a>,
    /// The same for the followed bodies alone ([`list_followed_swept`]).
    followed_swept: Sweep<'a>,
}

/// The first hit of the body in `index` in this step, against the bodies of a pair in which it or
/// the other is followed (cards 9-59, 9-61): both bodies of such a pair are held back, so a slower
/// body that a fast one meets does not go on into it. A followed body looks at every other body,
/// any other body only at the followed ones and, from the second round on, at the bodies an earlier
/// round held back (card 9-62: the cost grows with the followed bodies; card 9-104: a slow body
/// that began the step inside a held one ran on into it).
/// Each looks only at the paths whose span along the sweep axis meets its own ([`near_paths`],
/// card 9-84: a followed body looked at every body, all against all, and every other body at every
/// followed one).
fn travel_fraction<D: Dim>(travel: &Travel<'_, D>, index: usize) -> Option<Hit<D>> {
    let begun = &travel.slots.get(index)?.as_ref()?.body;
    let ended = travel.scratch.get(index)?.as_ref()?;
    if ended.kind() != BodyKind::Dynamic {
        return None;
    }
    let path = travel.paths.get(index).copied().flatten()?;
    let followed = travel.followed.binary_search(&index).is_ok();
    let sweep = if followed {
        travel.swept
    } else {
        travel.followed_swept
    };
    near_paths(sweep, D::span(&path))
        .filter(|&other| {
            other != index
                && travel
                    .paths
                    .get(other)
                    .copied()
                    .flatten()
                    .is_some_and(|theirs| path.overlaps(&theirs))
                && !travel
                    .joints
                    .forbids_contact(slot_number(index), slot_number(other))
                && is_searched(travel, index, other)
        })
        .filter_map(|other| {
            let begun = &travel.slots.get(other)?.as_ref()?.body;
            Some((other, begun, travel.scratch.get(other)?.as_ref()?))
        })
        .filter_map(|other| {
            let round = travel.later.then(|| {
                let was = |slot: usize| travel.reshaped.get(slot).copied().unwrap_or(false);
                was(index) || was(other.0)
            });
            impact_with::<D>((begun, ended), other, (travel.margin, round))
        })
        .reduce(earlier::<D>)
}

/// True when the pair of the bodies in `a` and `b` is searched by the time of impact: always when
/// one of them is followed for its way ([`Follow::Fast`]) or neither is followed for its turn alone;
/// otherwise only when the swing of one is more than the thinnest size of the other's shape (card
/// 9-74: a turn carries a point through a shape thinner than the turn only).
fn is_searched<D: Dim>(travel: &Travel<'_, D>, a: usize, b: usize) -> bool {
    let swing_of = |slot: usize| travel.turn_only.get(slot).copied().flatten();
    let fast =
        |slot: usize| travel.followed.binary_search(&slot).is_ok() && swing_of(slot).is_none();
    if swing_of(a).is_none() && swing_of(b).is_none() || fast(a) || fast(b) {
        return true;
    }
    let thickness = |slot: usize| {
        travel
            .scratch
            .get(slot)
            .and_then(Option::as_ref)
            .map_or(f32::INFINITY, |body| D::thickness(&body.shape()))
    };
    let reaches = |turning: usize, other: usize| {
        swing_of(turning).is_some_and(|swung| swung > thickness(other))
    };
    reaches(a, b) || reaches(b, a)
}

/// The path of a body along the sweep axis ([`Dim::span`]): its low end, its high end and its slot
/// (card 9-84).
type Swept = (f32, f32, usize);

/// How many of the widest paths are kept apart from the sweep ([`Sweep::wide`], card 9-98).
const WIDE_PATHS: usize = 8;

/// How many times as wide as the others a path must be to be kept apart ([`close_widest`], card
/// 9-98): the sweep then reaches back by at most this many times the widest it could.
const WIDE_RATIO: f32 = 2.0;

/// The paths of a round along the sweep axis, for [`near_paths`] (cards 9-84, 9-98).
#[derive(Clone, Copy)]
struct Sweep<'a> {
    /// The paths, sorted by low end and then by slot, the wide ones among them.
    sorted: &'a [Swept],
    /// The width of the widest path that is not in [`Self::wide`]; no other is wider.
    widest: f32,
    /// The paths wider than [`Self::widest`], at most [`WIDE_PATHS`], the widest first: they are
    /// looked at one by one instead of widening the search of all the others (a ground slab 40 km
    /// wide). No other path is wider, and none of these is found in `sorted`.
    wide: &'a [Swept],
}

/// The width of a path along the sweep axis.
fn width(entry: &Swept) -> f32 {
    entry.1 - entry.0
}

/// Notes `entry` among the widest paths of `wide`, which holds at most one more than
/// [`WIDE_PATHS`] of them, the widest first and, among equals, the first noted first (card 9-98).
/// A path whose width is not a number (both ends infinite) is not noted. `wide` needs the capacity
/// for that many, so that noting a path allocates nothing.
fn note_widest(wide: &mut Vec<Swept>, entry: Swept) {
    let size = width(&entry);
    if size.is_nan() {
        return;
    }
    if wide.len() > WIDE_PATHS {
        if wide.last().is_some_and(|last| width(last) >= size) {
            return;
        }
        wide.pop();
    }
    let at = wide
        .iter()
        .position(|held| width(held) < size)
        .unwrap_or(wide.len());
    wide.insert(at, entry);
}

/// Ends the noting of [`note_widest`]: keeps in `wide` only the paths worth keeping apart, those
/// more than [`WIDE_RATIO`] times as wide as the narrowest path it holds beyond the [`WIDE_PATHS`],
/// and gives the width of the widest path that is left to the sweep. When the widest paths are
/// about as wide as the rest none is kept apart (a swarm of one size), and when there are no more
/// than [`WIDE_PATHS`] paths it is those wider than nothing. What is left in `wide` is exactly the
/// paths wider than the width given back, so no path is both kept apart and in the sweep, and none
/// in the sweep is wider than it (card 9-98).
fn close_widest(wide: &mut Vec<Swept>) -> f32 {
    let narrowest = wide.get(WIDE_PATHS).map_or(0.0, width);
    let apart = wide.partition_point(|held| width(held) > narrowest * WIDE_RATIO);
    let rest = wide.get(apart).map_or(0.0, width);
    wide.truncate(apart);
    rest
}

/// Leaves the paths of `wide` out of `sorted` (sorted by [`sweep_key`], every entry of `wide` in
/// it) by giving each there an end that is not a number, which no span meets: it is looked at in
/// the short list only, so [`near_paths`] needs no test of the width of every path it passes
/// (card 9-98). The list is made again from the paths every round.
fn leave_out(sorted: &mut [Swept], wide: &[Swept]) {
    for kept in wide {
        let at = sorted.partition_point(|entry| sweep_key(entry) < sweep_key(kept));
        if let Some(entry) = sorted.get_mut(at).filter(|entry| entry.2 == kept.2) {
            entry.1 = f32::NAN;
        }
    }
}

/// The slot of every path of `sweep` whose span along the axis meets `low..=high` (card 9-84): the
/// short list of the widest paths ([`Sweep::wide`]) one by one, and of the others (sorted by low
/// end, no wider than [`Sweep::widest`]) those from the first that can meet it on, in the order of
/// the sort. A path that meets the span ends at or above `low`, so it starts no lower than `low -
/// widest`; the search starts at `low - 2 widest`, below that whatever the rounding, and the ends
/// are then compared exactly. A path kept apart has no end in the sorted list ([`leave_out`]), so
/// it is found there by no span and once in the short list (card 9-98; the order does not matter
/// to the caller, [`earlier`]).
fn near_paths(sweep: Sweep<'_>, (low, high): (f32, f32)) -> impl Iterator<Item = usize> + '_ {
    let widest = sweep.widest;
    let floor = low - widest - widest;
    let first = sweep.sorted.partition_point(|&(start, _, _)| start < floor);
    sweep
        .sorted
        .get(first..)
        .unwrap_or_default()
        .iter()
        .take_while(move |&&(start, _, _)| start <= high)
        .chain(sweep.wide)
        .filter(move |&&(start, end, _)| start <= high && end >= low)
        .map(|&(_, _, slot)| slot)
}

/// Gives every entry of `swept` (one for each slot, in the order of the last round) the span along
/// the sweep axis of its path in `paths` ([`span_of`]), an empty slot one at the far end, sorts
/// them ([`resort`]) and gives how many have a span and the width of the widest of those that are
/// not among the widest paths put in `wide` (cards 9-84, 9-98: [`note_widest`], [`close_widest`]).
/// The paths move little from one round to the next, so the order of the last round is nearly
/// sorted.
fn list_swept<D: Dim>(
    paths: &[Option<D::Bounds>],
    swept: &mut [Swept],
    wide: &mut Vec<Swept>,
) -> (usize, f32) {
    let mut live = 0;
    wide.clear();
    for entry in swept.iter_mut() {
        let slot = entry.2;
        let (low, high) = match span_of::<D>(paths, slot) {
            Some(span) => {
                live += 1;
                span
            }
            None => (f32::INFINITY, f32::INFINITY),
        };
        *entry = (low, high, slot);
        note_widest(wide, *entry);
    }
    resort(swept, swept.len());
    let rest = close_widest(wide);
    leave_out(swept, wide);
    (live, rest)
}

/// The span along the sweep axis ([`Dim::span`]) of the path of `slot` in `paths`, none for an
/// empty slot, a span with an end that is not a number (card 9-84) or a span that starts at +inf
/// (card 9-99): the first would sort first and hide every other, the second has the key of an empty
/// slot and, with one of a lower number, could fall past the live part of the sorted list and be
/// replaced there by it. Both come only from a step the world refuses.
fn span_of<D: Dim>(paths: &[Option<D::Bounds>], slot: usize) -> Option<(f32, f32)> {
    let (low, high) = D::span(&paths.get(slot).copied().flatten()?);
    (!low.is_nan() && !high.is_nan() && low != f32::INFINITY).then_some((low, high))
}

/// Puts in `out` the span along the sweep axis of the path of every followed body of `followed`
/// ([`span_of`]), sorted by low end and then by slot, puts the widest in `wide` and gives the
/// width of the widest of the others (cards 9-84, 9-98, as [`list_swept`]).
fn list_followed_swept<D: Dim>(
    paths: &[Option<D::Bounds>],
    followed: &[usize],
    out: &mut Vec<Swept>,
    wide: &mut Vec<Swept>,
) -> f32 {
    out.clear();
    out.extend(followed.iter().filter_map(|&slot| {
        let (low, high) = span_of::<D>(paths, slot)?;
        Some((low, high, slot))
    }));
    heap_sort_by_key(out, sweep_key);
    wide.clear();
    for &entry in out.iter() {
        note_widest(wide, entry);
    }
    let rest = close_widest(wide);
    leave_out(out, wide);
    rest
}

/// Sorts `swept` by low end and then by slot ([`sweep_key`]): by insertion, which is quick for a
/// list that is nearly sorted, unless that moves entries more than `budget` times, then by heap
/// sort; true when it fell back to the heap sort (card 9-84; only the tests read it). The keys
/// are unique, so the order found does not depend on the order the list was in.
fn resort(swept: &mut [Swept], budget: usize) -> bool {
    let mut moves = 0;
    for next in 1..swept.len() {
        let mut at = next;
        while at > 0 && sweep_key(&swept[at - 1]) > sweep_key(&swept[at]) {
            swept.swap(at - 1, at);
            at -= 1;
            moves += 1;
        }
        if moves > budget {
            heap_sort_by_key(swept, sweep_key);
            return true;
        }
    }
    false
}

/// The lists of the sweep that a world keeps from round to round (cards 9-84, 9-98).
struct SweepLists {
    /// The span of each path along the sweep axis, one entry for each slot, sorted by low end and
    /// kept in that order from one round to the next ([`list_swept`]).
    swept: Vec<Swept>,
    /// The widest of those paths, kept apart ([`Sweep::wide`]).
    wide: Vec<Swept>,
    /// The spans of the paths of the followed bodies alone, sorted ([`list_followed_swept`]).
    followed_swept: Vec<Swept>,
    /// The widest of those, kept apart.
    followed_wide: Vec<Swept>,
}

impl SweepLists {
    /// The lists of a world of `count` slots, all empty, with the room they need.
    fn new(count: usize) -> Self {
        Self {
            swept: empty_sweep(count),
            wide: Vec::with_capacity(WIDE_PATHS + 1),
            followed_swept: Vec::with_capacity(count),
            followed_wide: Vec::with_capacity(WIDE_PATHS + 1),
        }
    }
}

/// One entry of the sweep for each of `count` slots, all empty, in slot order (card 9-84).
fn empty_sweep(count: usize) -> Vec<Swept> {
    (0..count)
        .map(|slot| (f32::INFINITY, f32::INFINITY, slot))
        .collect()
}

/// The order of the sweep (card 9-84): by low end, then by slot.
fn sweep_key(entry: &Swept) -> (u32, usize) {
    (ordered(entry.0), entry.2)
}

/// A key that orders the floats `value` as numbers (card 9-84): negative below positive, -0 just
/// below +0, a not-a-number with the sign bit below everything and one without above everything.
fn ordered(value: f32) -> u32 {
    const SIGN: u32 = 1 << 31;
    let bits = value.to_bits();
    if bits & SIGN == SIGN {
        !bits
    } else {
        bits | SIGN
    }
}

/// `count` empty places, for types that are not `Clone`.
fn nones<T>(count: usize) -> Vec<Option<T>> {
    let mut all = Vec::with_capacity(count);
    all.resize_with(count, || None);
    all
}

/// Puts in `out` the path of every body of the step as it now is ([`path_of`]), `None` for an empty
/// slot (card 9-78).
fn list_paths<D: Dim>(
    slots: &[Option<Slot<D>>],
    scratch: &[Option<Body<D>>],
    out: &mut [Option<D::Bounds>],
) {
    for (path, pair) in out.iter_mut().zip(slots.iter().zip(scratch)) {
        *path = match pair {
            (Some(slot), Some(copy)) => Some(path_of(&slot.body, copy)),
            _ => None,
        };
    }
}

/// Puts in `out` the slots of the bodies of the step that are followed by their time of impact,
/// and in `turn_only` the swing of each body followed for its turn alone (card 9-74).
fn list_followed<D: Dim>(
    slots: &[Option<Slot<D>>],
    scratch: &[Option<Body<D>>],
    (out, turn_only): (&mut Vec<usize>, &mut [Option<f32>]),
) {
    out.clear();
    turn_only.fill(None);
    let followed = slots
        .iter()
        .zip(scratch)
        .enumerate()
        .filter_map(|(index, pair)| match pair {
            (Some(slot), Some(copy)) => match follow_of(&slot.body, copy) {
                Follow::Fast => Some((index, None)),
                Follow::Turning(swung) => Some((index, Some(swung))),
                Follow::No => None,
            },
            _ => None,
        });
    for (index, swung) in followed {
        out.push(index);
        if let Some(only) = turn_only.get_mut(index) {
            *only = swung;
        }
    }
}

/// The manifold of `pair`, or `None` when a body of the pair is gone or the shapes do not touch.
fn contact_of<D: Dim>(
    slots: &[Option<Slot<D>>],
    joints: &JointTable<D>,
    pair: &Pair<D>,
    margin: f32,
    dt: f32,
) -> Option<ContactManifold<D>> {
    if joints.forbids_contact(pair.first.index(), pair.second.index()) {
        return None;
    }
    let first = live_slot(slots, pair.first).ok()?;
    let second = live_slot(slots, pair.second).ok()?;
    // A pair that closes more than the margin in one step gets a contact at the distance it closes
    // (card 9-52); the relative velocity, so two bodies that move together keep the margin.
    let closing = first.body.linear_velocity() + second.body.linear_velocity() * -1.0;
    let moved = D::sweep(closing, dt);
    let thinner = D::thickness(&first.body.shape()).min(D::thickness(&second.body.shape()));
    // Only a pair that closes by more than the thinner of the two can pass through (card 9-54).
    let reach = if moved > thinner {
        margin.max(moved)
    } else {
        margin
    };
    let manifold = D::collide(&first.body.placed(), &second.body.placed(), reach)?;
    Some(ContactManifold {
        first: first.handle,
        second: second.handle,
        manifold,
    })
}

/// Wakes every sleeping body in the island of the body in `index`; the rest timers restart.
fn wake_island_in<D: Dim>(slots: &mut [Option<Slot<D>>], islands: &mut Islands, index: usize) {
    let Some(label) = islands.label_of(index) else {
        return;
    };
    for (other, slot) in slots
        .iter_mut()
        .enumerate()
        .filter_map(|(other, slot)| slot.as_mut().map(|slot| (other, slot)))
        .filter(|(_, slot)| slot.body.is_asleep())
    {
        if islands.label_of(other) == Some(label) {
            slot.body.wake_up();
            islands.restart(other);
        }
    }
}

/// The other body of `entry` when `handle` is one of its two bodies.
fn partner<D: Dim>(entry: &ContactManifold<D>, handle: BodyHandle<D>) -> Option<BodyHandle<D>> {
    if entry.first == handle {
        Some(entry.second)
    } else if entry.second == handle {
        Some(entry.first)
    } else {
        None
    }
}

/// Appends to `out` the handle of every live body whose copy in `scratch` `unfit` accepts, in
/// slot order.
fn name_bodies<D: Dim>(
    slots: &[Option<Slot<D>>],
    scratch: &[Option<Body<D>>],
    out: &mut Vec<BodyHandle<D>>,
    unfit: impl Fn(&Body<D>) -> bool,
) {
    let named = slots
        .iter()
        .zip(scratch)
        .filter_map(|(slot, copy)| match (slot, copy) {
            (Some(slot), Some(copy)) if unfit(copy) => Some(slot.handle),
            _ => None,
        });
    out.extend(named);
}

/// Mutable form of [`live_slot`].
fn live_slot_mut<D: Dim>(
    slots: &mut [Option<Slot<D>>],
    handle: BodyHandle<D>,
) -> Result<&mut Slot<D>, PhysicsError> {
    slots
        .get_mut(handle.index() as usize)
        .and_then(Option::as_mut)
        .filter(|slot| slot.handle == handle)
        .ok_or(PhysicsError::StaleHandle)
}

impl<D: Dim> World<D> {
    /// Builds a world and allocates all of its storage. This is the only call that allocates.
    ///
    /// # Errors
    /// [`PhysicsError::CapacityTooLarge`] when `max_bodies` is above [`MAX_BODIES`];
    /// [`PhysicsError::NotFinite`] when the gravity is not finite;
    /// [`PhysicsError::InvalidMargin`] when the broadphase or speculative margin is not a finite
    /// number of zero or more; [`PhysicsError::InvalidSolverConfig`] and
    /// [`PhysicsError::InvalidSleepConfig`] for a solver or sleep setting out of range; the pair and
    /// manifold capacities have their own errors.
    pub fn new(config: WorldConfig<D>) -> Result<Self, PhysicsError> {
        if config.max_bodies > MAX_BODIES {
            return Err(PhysicsError::CapacityTooLarge { max: MAX_BODIES });
        }
        if !config.gravity.is_finite() {
            return Err(PhysicsError::NotFinite);
        }
        let broadphase = Broadphase::new(
            config.max_bodies,
            config.broadphase_margin,
            config.max_pairs,
        )?;
        if !(config.speculative_margin.is_finite() && config.speculative_margin >= 0.0) {
            return Err(PhysicsError::InvalidMargin);
        }
        let manifolds = ManifoldList::new(config.max_manifolds)?;
        let joints = JointTable::new(config.max_joints)?;
        let solver = D::Solver::new(
            config.solver,
            config.max_bodies,
            config.max_manifolds,
            config.max_joints,
        )?;
        config.sleep.validate()?;
        Ok(Self {
            handles: Pool::with_capacity(config.max_bodies),
            slots: nones(config.max_bodies as usize),
            capacity: config.max_bodies,
            gravity: config.gravity,
            steps: 0,
            broadphase,
            manifolds,
            joints,
            speculative_margin: config.speculative_margin,
            restitution_threshold: config.solver.restitution_threshold,
            step_dt: 0.0,
            grown_thinnest: f32::INFINITY,
            grown_dt: 0.0,
            boxes_stale: true,
            solver,
            gyroscopic: config.solver.gyroscopic,
            sleep: config.sleep,
            speed_policy: SpeedPolicy::Refuse,
            clamped: 0,
            diverged: Vec::with_capacity(config.max_bodies as usize),
            islands: Islands::new(config.max_bodies as usize),
            scratch: nones(config.max_bodies as usize),
            held: vec![None; config.max_bodies as usize],
            parts: vec![None; config.max_bodies as usize],
            reshaped: vec![false; config.max_bodies as usize],
            paths: vec![None; config.max_bodies as usize],
            sweeps: SweepLists::new(config.max_bodies as usize),
            group: (0..config.max_bodies as usize).collect(),
            group_mass: vec![(0.0, 0); config.max_bodies as usize],
            followed: Vec::with_capacity(config.max_bodies as usize),
            reach: Vec::with_capacity(config.max_bodies as usize),
            turn_only: vec![None; config.max_bodies as usize],
            contacts_stale: false,
            contact_run: None,
        })
    }

    /// The most bodies the world can hold.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.handles.capacity()
    }

    /// The number of live bodies.
    #[must_use]
    pub fn len(&self) -> usize {
        self.handles.len()
    }

    /// True when no body is alive.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.handles.is_empty()
    }

    /// The acceleration of gravity.
    #[must_use]
    pub fn gravity(&self) -> D::Vec {
        self.gravity
    }

    /// The number of steps taken so far.
    #[must_use]
    pub fn step_count(&self) -> u64 {
        self.steps
    }

    /// True when `handle` names a live body of this world.
    #[must_use]
    pub fn contains(&self, handle: BodyHandle<D>) -> bool {
        live_slot(&self.slots, handle).is_ok()
    }

    /// Creates a body. Allocates nothing.
    ///
    /// # Errors
    /// The errors of the description ([`PhysicsError::NotFinite`], [`PhysicsError::InvalidShape`],
    /// [`PhysicsError::SpeedTooHigh`] for a speed above [`MAX_GIVEN_SPEED`](crate::core::MAX_GIVEN_SPEED) or [`MAX_GIVEN_SPIN`](crate::core::MAX_GIVEN_SPIN)),
    /// or [`PhysicsError::CapacityExhausted`] when every slot is in use. A refused call changes
    /// nothing: no slot is used up.
    pub fn create_body(&mut self, desc: &BodyDesc<D>) -> Result<BodyHandle<D>, PhysicsError> {
        let body = Body::from_desc(desc)?;
        let body_is_static = body.kind() == BodyKind::Static;
        if !self.broadphase.can_hold(body.kind(), &body.bounds()) {
            return Err(PhysicsError::NotFinite);
        }
        let handle = self
            .handles
            .insert(BodyTag::new())
            .map_err(|_| PhysicsError::CapacityExhausted)?;
        if let Err(error) = self.place(handle, body) {
            // Not reachable: the pool, the slot vector and both trees have the same capacity and
            // the box was checked above.
            self.handles.remove(handle);
            return Err(error);
        }
        self.islands.reset_slot(handle.index() as usize);
        if body_is_static {
            // A new static body may rest against, or under, a sleeping one; which, the manifolds of
            // the next step say, but a static body is not part of any island, so wake them all.
            self.wake_all();
        }
        self.contacts_stale = true;
        self.boxes_stale = true;
        Ok(handle)
    }

    /// Stores `body` in the slot of `handle` and in the tree of its kind.
    fn place(&mut self, handle: BodyHandle<D>, body: Body<D>) -> Result<(), PhysicsError> {
        let slot = self
            .slots
            .get_mut(handle.index() as usize)
            .ok_or(PhysicsError::CapacityExhausted)?;
        let proxy = self
            .broadphase
            .insert(body.kind(), &body.bounds(), handle.index())?;
        *slot = Some(Slot {
            handle,
            body,
            proxy,
        });
        Ok(())
    }

    /// Destroys a body; its slot is reused by a later body with a higher generation, unless the
    /// generation cannot advance any more: such a slot is retired for good and the number of bodies
    /// that can exist at once then falls below `capacity`. The pair list keeps the pairs of the
    /// destroyed body until the next [`World::find_pairs`] or [`World::step`].
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn destroy_body(&mut self, handle: BodyHandle<D>) -> Result<(), PhysicsError> {
        let slot = live_slot(&self.slots, handle)?;
        self.broadphase.remove(slot.body.kind(), slot.proxy)?;
        self.wake_around(handle);
        let (joints, slots, islands) = (&mut self.joints, &mut self.slots, &mut self.islands);
        joints.destroy_touching(handle.index(), |other| {
            wake_island_in(slots, islands, other.index() as usize);
        });
        self.handles.remove(handle);
        if let Some(slot) = self.slots.get_mut(handle.index() as usize) {
            *slot = None;
        }
        self.islands.reset_slot(handle.index() as usize);
        self.contacts_stale = true;
        self.boxes_stale = true;
        Ok(())
    }

    /// Creates a joint between two live bodies. Allocates nothing. The island of both bodies wakes
    /// (a new joint changes what holds them), and unless [`JointDesc::collide_connected`] is set
    /// the two bodies make no manifold with each other from the next step on.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`] for a body that is gone; [`PhysicsError::InvalidJoint`] when
    /// the two bodies are the same body or both static, or the shape is out of range;
    /// [`PhysicsError::NotFinite`] for a number that is not finite;
    /// [`PhysicsError::JointCapacityExhausted`] when every joint slot is in use. A refused call
    /// changes nothing.
    pub fn create_joint(&mut self, desc: &JointDesc<D>) -> Result<JointHandle<D>, PhysicsError> {
        let first = live_slot(&self.slots, desc.first)?.body.kind();
        let second = live_slot(&self.slots, desc.second)?.body.kind();
        let both_static = first == BodyKind::Static && second == BodyKind::Static;
        if desc.first == desc.second || both_static {
            return Err(PhysicsError::InvalidJoint);
        }
        let handle = self.joints.create(desc)?;
        self.rouse_dynamic(desc.first);
        self.rouse_dynamic(desc.second);
        self.contacts_stale = true;
        Ok(handle)
    }

    /// Destroys a joint; the island of its bodies wakes, since they lose a support.
    ///
    /// # Errors
    /// [`PhysicsError::StaleJoint`].
    pub fn destroy_joint(&mut self, handle: JointHandle<D>) -> Result<(), PhysicsError> {
        let entry = self.joints.destroy(handle)?;
        self.rouse_dynamic(entry.first);
        self.rouse_dynamic(entry.second);
        self.contacts_stale = true;
        Ok(())
    }

    /// True when `handle` names a live joint of this world.
    #[must_use]
    pub fn contains_joint(&self, handle: JointHandle<D>) -> bool {
        self.joints.get(handle).is_ok()
    }

    /// The number of live joints.
    #[must_use]
    pub fn joint_count(&self) -> usize {
        self.joints.len()
    }

    /// The most joints the world can hold.
    #[must_use]
    pub fn joint_capacity(&self) -> usize {
        self.joints.capacity()
    }

    /// A live joint: its bodies, shape and contact flag.
    ///
    /// # Errors
    /// [`PhysicsError::StaleJoint`].
    pub fn joint(&self, handle: JointHandle<D>) -> Result<&JointEntry<D>, PhysicsError> {
        self.joints.get(handle)
    }

    /// Every live joint, in slot-index order.
    #[must_use]
    pub fn joints(&self) -> &[JointEntry<D>] {
        self.joints.live()
    }

    /// Rouses the body of `handle` unless it is static or gone.
    fn rouse_dynamic(&mut self, handle: BodyHandle<D>) {
        let dynamic =
            live_slot(&self.slots, handle).is_ok_and(|slot| slot.body.kind() == BodyKind::Dynamic);
        if dynamic {
            self.rouse(handle.index() as usize);
        }
    }

    /// The state of a body.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn body(&self, handle: BodyHandle<D>) -> Result<&Body<D>, PhysicsError> {
        live_slot(&self.slots, handle).map(|slot| &slot.body)
    }

    /// Every live body with its handle, in slot-index order.
    pub fn iter(&self) -> impl Iterator<Item = (BodyHandle<D>, &Body<D>)> {
        self.slots
            .iter()
            .flatten()
            .map(|slot| (slot.handle, &slot.body))
    }

    /// The pairs of bodies whose broadphase boxes overlapped at the last [`World::step`] or
    /// [`World::find_pairs`], in canonical order (see [`PairList`]).
    #[must_use]
    pub fn pairs(&self) -> &PairList<D> {
        self.broadphase.pairs()
    }

    /// The manifolds of the pairs of [`World::pairs`] whose shapes touch or are within the
    /// speculative margin, as the last [`World::step`] or [`World::collide`] made them, in the order
    /// of the pair list.
    #[must_use]
    pub fn manifolds(&self) -> &ManifoldList<D> {
        &self.manifolds
    }

    /// The deepest overlap among the manifolds of the last step (card 8-53), or `None` when no
    /// shapes overlap (a speculative contact that does not touch yet is not an overlap). A stack
    /// that a heavy body squashes shows here before it topples, and no speed bound sees it. It is
    /// found when asked, by one pass over [`World::manifolds`]: a step stores and costs nothing
    /// for it, and a call allocates nothing. The first of equal depths in manifold order wins. It
    /// reads the manifolds as they are, so before the first step it is `None`. Creating or
    /// destroying a body does not remake them until the next [`World::step`] or
    /// [`World::collide`], so until then the report can name a body destroyed since (its handle
    /// is stale), and a step refused as an error after such a change has already remade them;
    /// otherwise a refused step leaves the report as it was.
    #[must_use]
    pub fn deepest_overlap(&self) -> Option<Overlap<D>> {
        self.manifolds
            .as_slice()
            .iter()
            .map(|entry| Overlap {
                first: entry.first,
                second: entry.second,
                depth: D::overlap_depth(&entry.manifold),
            })
            .filter(|overlap| overlap.depth > 0.0)
            .fold(None, |best: Option<Overlap<D>>, overlap| match best {
                Some(found) if found.depth >= overlap.depth => Some(found),
                _ => Some(overlap),
            })
    }

    /// The box the broadphase holds for a body: its tight box grown by the margin when the box was
    /// stored (it is stored again only when the body leaves it), or the tight box itself for a
    /// static body.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn broadphase_bounds(&self, handle: BodyHandle<D>) -> Result<D::Bounds, PhysicsError> {
        let slot = live_slot(&self.slots, handle)?;
        self.broadphase.bounds(slot.body.kind(), slot.proxy)
    }

    /// A hash of the structure of both trees (see `Tree::structure_hash`); two worlds built and
    /// stepped by the same calls have the same one. It is not part of [`World::state_hash`].
    #[must_use]
    pub fn broadphase_hash(&self) -> u64 {
        self.broadphase.structure_hash()
    }

    /// Finds the pairs again from the boxes the trees hold now. [`World::step`] does this after
    /// moving the bodies; call it after creating or destroying bodies to see their pairs without a
    /// step. Allocates nothing.
    pub fn find_pairs(&mut self) {
        self.broadphase.find_pairs(&self.slots);
    }

    /// Chooses how the contact solver executes the next steps: serially or through a scheduler,
    /// with the scalar reference or the lane path (see [`SolverExecution`]). No choice changes
    /// the state hash of any step; the default is [`SolverExecution::SERIAL`], the reference.
    pub fn set_execution(&mut self, execution: SolverExecution) {
        self.contact_run = ContactRun::new(&execution, self.broadphase.pairs().capacity());
        self.broadphase
            .set_execution(&execution, self.capacity as usize);
        self.solver.set_execution(execution);
    }

    /// The solver, for tests that reorder its constraints.
    #[cfg(test)]
    pub(crate) fn solver_mut(&mut self) -> &mut D::Solver {
        &mut self.solver
    }

    /// Makes the manifolds again from the pairs the pair list holds now and the bodies as they are
    /// now. [`World::step`] does this after finding the pairs; call it after [`World::find_pairs`]
    /// to see the contacts of a scene without a step. Applies no force. Allocates nothing.
    pub fn collide(&mut self) {
        self.collide_for(self.step_dt);
    }

    /// [`World::collide`] with the contacts reached for a step of `dt` seconds.
    fn collide_for(&mut self, dt: f32) {
        // The same floating-point state on every path: a scheduled chunk takes it, so the serial
        // loop must too, whatever the caller left in the control registers.
        let _guard = FpGuard::deterministic();
        self.manifolds.clear();
        let (slots, joints, margin) = (&self.slots, &self.joints, self.speculative_margin);
        let pairs = self.broadphase.pairs().as_slice();
        let contact = |pair: &Pair<D>| contact_of(slots, joints, pair, margin, dt);
        let parallel = self
            .contact_run
            .as_ref()
            .is_some_and(|run| run.run(pairs, &contact, &mut self.manifolds));
        if !parallel {
            let manifolds = &mut self.manifolds;
            pairs
                .iter()
                .filter_map(contact)
                .for_each(|entry| manifolds.push(entry));
        }
        self.islands
            .build(&self.slots, self.manifolds.as_slice(), self.joints.live());
        self.contacts_stale = false;
    }

    /// True when the body sleeps (see [`SleepConfig`]).
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn is_asleep(&self, handle: BodyHandle<D>) -> Result<bool, PhysicsError> {
        live_slot(&self.slots, handle).map(|slot| slot.body.is_asleep())
    }

    /// Wakes the island of a dynamic body, if it sleeps, and restarts the rest timer of the body,
    /// so the island cannot fall asleep again at once. Allocates nothing.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`], [`PhysicsError::StaticBody`].
    pub fn wake(&mut self, handle: BodyHandle<D>) -> Result<(), PhysicsError> {
        if live_slot(&self.slots, handle)?.body.kind() == BodyKind::Static {
            return Err(PhysicsError::StaticBody);
        }
        self.rouse(handle.index() as usize);
        Ok(())
    }

    /// The island of a dynamic body as of the last [`World::step`] or [`World::collide`]: the handle
    /// of the lowest-slot body of the set of dynamic bodies joined to it by manifolds, so two bodies
    /// are in one island exactly when this returns the same handle. `None` for a static body, which
    /// is in no island. A body created since then is alone in its island until the next step. After
    /// [`World::destroy_body`] of the lowest body of an island, and before the next step, the
    /// others still name that slot and the answer is the handle of the body that reused it, or
    /// their own handle when the slot is empty.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn island_of(&self, handle: BodyHandle<D>) -> Result<Option<BodyHandle<D>>, PhysicsError> {
        let slot = live_slot(&self.slots, handle)?;
        if slot.body.kind() == BodyKind::Static {
            return Ok(None);
        }
        let label = self.islands.label_of(handle.index() as usize);
        let lowest = label
            .and_then(|label| self.slots.get(label as usize))
            .and_then(Option::as_ref)
            .map_or(handle, |lowest| lowest.handle);
        Ok(Some(lowest))
    }

    /// The number of islands (a lone dynamic body is one) as of the last step or collide.
    #[must_use]
    pub fn island_count(&self) -> usize {
        self.islands.count()
    }

    /// The number of sleeping bodies.
    #[must_use]
    pub fn sleeping_count(&self) -> usize {
        self.slots
            .iter()
            .flatten()
            .filter(|slot| slot.body.is_asleep())
            .count()
    }

    /// How many seconds the body has rested (moved at or below the sleep speed limits) without
    /// interruption, as the step counted them; zero while it sleeps.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`].
    pub fn rest_time(&self, handle: BodyHandle<D>) -> Result<f32, PhysicsError> {
        let slot = live_slot(&self.slots, handle)?;
        if slot.body.is_asleep() {
            return Ok(0.0);
        }
        Ok(self.islands.rest_of(handle.index() as usize))
    }

    /// Counters of the last solve: constraints solved and not solved, colours used, overflow
    /// constraints. They do not vary with the machine.
    #[must_use]
    pub fn solver_stats(&self) -> SolverStats {
        self.solver.stats()
    }

    /// A change by the caller reached the body in `index`: its rest timer restarts and, if it
    /// sleeps, its island wakes.
    fn rouse(&mut self, index: usize) {
        self.islands.restart(index);
        let asleep = self
            .slots
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(|slot| slot.body.is_asleep());
        if asleep {
            self.wake_island(index);
        }
    }

    /// Wakes every sleeping body in the island of the body in `index`.
    fn wake_island(&mut self, index: usize) {
        wake_island_in(&mut self.slots, &mut self.islands, index);
    }

    /// Wakes every sleeping body.
    fn wake_all(&mut self) {
        let islands = &mut self.islands;
        for (index, slot) in self
            .slots
            .iter_mut()
            .enumerate()
            .filter_map(|(index, slot)| slot.as_mut().map(|slot| (index, slot)))
            .filter(|(_, slot)| slot.body.is_asleep())
        {
            slot.body.wake_up();
            islands.restart(index);
        }
    }

    /// `handle` is about to be destroyed: the island of the body wakes, and so does the island of
    /// every body that has a manifold with it (a static body that goes away takes its support from
    /// them).
    fn wake_around(&mut self, handle: BodyHandle<D>) {
        self.wake_island(handle.index() as usize);
        for other in self
            .manifolds
            .as_slice()
            .iter()
            .filter_map(|entry| partner(entry, handle))
        {
            wake_island_in(&mut self.slots, &mut self.islands, other.index() as usize);
        }
    }

    /// Sets the linear velocity of a dynamic body. A sleeping body wakes with its island.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`], [`PhysicsError::StaticBody`], [`PhysicsError::NotFinite`],
    /// [`PhysicsError::SpeedTooHigh`] for a speed above [`MAX_GIVEN_SPEED`](crate::core::MAX_GIVEN_SPEED). A refused call changes nothing.
    pub fn set_linear_velocity(
        &mut self,
        handle: BodyHandle<D>,
        velocity: D::Vec,
    ) -> Result<(), PhysicsError> {
        live_slot_mut(&mut self.slots, handle)?
            .body
            .set_linear_velocity(velocity)?;
        self.rouse(handle.index() as usize);
        self.boxes_stale = true;
        Ok(())
    }

    /// Sets the angular velocity of a dynamic body.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`], [`PhysicsError::StaticBody`], [`PhysicsError::NotFinite`],
    /// [`PhysicsError::SpeedTooHigh`] for a speed above [`MAX_GIVEN_SPIN`](crate::core::MAX_GIVEN_SPIN). A refused call changes nothing.
    pub fn set_angular_velocity(
        &mut self,
        handle: BodyHandle<D>,
        velocity: D::Ang,
    ) -> Result<(), PhysicsError> {
        live_slot_mut(&mut self.slots, handle)?
            .body
            .set_angular_velocity(velocity)?;
        self.rouse(handle.index() as usize);
        Ok(())
    }

    /// Adds a force (newtons) acting through the centre of mass during the next step only.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`], [`PhysicsError::StaticBody`], [`PhysicsError::NotFinite`].
    pub fn apply_force(
        &mut self,
        handle: BodyHandle<D>,
        force: D::Vec,
    ) -> Result<(), PhysicsError> {
        live_slot_mut(&mut self.slots, handle)?
            .body
            .apply_force(force)?;
        self.rouse(handle.index() as usize);
        Ok(())
    }

    /// Adds a torque (newton metres) acting during the next step only.
    ///
    /// # Errors
    /// [`PhysicsError::StaleHandle`], [`PhysicsError::StaticBody`], [`PhysicsError::NotFinite`].
    pub fn apply_torque(
        &mut self,
        handle: BodyHandle<D>,
        torque: D::Ang,
    ) -> Result<(), PhysicsError> {
        live_slot_mut(&mut self.slots, handle)?
            .body
            .apply_torque(torque)?;
        self.rouse(handle.index() as usize);
        Ok(())
    }

    /// Advances the world by `dt` seconds: the contact solver moves every dynamic body (bodies in
    /// contact over sub-steps, with friction and restitution; the others by one step of semi-implicit
    /// Euler), then the boxes move in the broadphase, the pairs are found again
    /// ([`World::pairs`]) and the manifolds made again ([`World::manifolds`]) for the bodies as they
    /// are now; the next step solves those. The caller passes the same `dt` every step (the fixed
    /// step of the application); allocates nothing.
    ///
    /// Sleeping ([`SleepConfig`]): a sleeping body is not moved and is not solved, its contacts are
    /// kept as they are, and an awake body that touches it wakes its island first; after the
    /// solve, islands that have rested for the time to sleep fall asleep. The solver visits the
    /// contacts colour by colour ([`crate::core::Colouring`]).
    ///
    /// # Errors
    /// [`PhysicsError::InvalidTimeStep`] when `dt` is not finite and above zero;
    /// [`PhysicsError::NotFinite`] when the step would make a position, rotation, velocity or
    /// impulse overflow, or a broadphase box not representable; [`PhysicsError::Diverged`] when a
    /// body would end with a speed above [`MAX_SPEED`](crate::core::MAX_SPEED) or
    /// [`MAX_SPIN`](crate::core::MAX_SPIN) (only under [`SpeedPolicy::Refuse`], the default; under
    /// [`SpeedPolicy::Clamp`] such a body is brought back to the limits instead, see
    /// [`World::set_speed_policy`]). In those two cases the forces and torques applied for
    /// the step are dropped (they act in the next step only) and nothing else changes (the solver
    /// works on copies of the bodies and the new state is committed only when all of it is valid).
    /// [`PhysicsError::InvalidTimeStep`] changes nothing at all. A pair list that is too small is not an error of the step: see
    /// [`PairList::is_complete`].
    pub fn step(&mut self, dt: f32) -> Result<(), PhysicsError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(PhysicsError::InvalidTimeStep);
        }
        self.diverged.clear();
        self.regrow_boxes(dt);
        if self.contacts_stale {
            self.find_pairs();
            self.collide_for(dt);
        }
        for (copy, slot) in self.scratch.iter_mut().zip(&self.slots) {
            *copy = slot.as_ref().map(|slot| slot.body);
        }
        // Islands that an awake body touches wake before the solve; on the copies, so a refused step
        // wakes nothing.
        self.islands.wake_touched(&mut self.scratch);
        let frame = StepFrame {
            gravity: self.gravity,
            dt,
            gyroscopic: self.gyroscopic,
        };
        self.solver.solve(
            &mut self.scratch,
            self.manifolds.as_slice(),
            self.joints.live(),
            frame,
        );
        let thinnest = thinnest_shape(&self.slots);
        self.limit_travel(dt);
        let broadphase = &self.broadphase;
        let stays_finite = self.solver.is_finite()
            && self.scratch.iter().flatten().all(|body| {
                body.motion_is_finite()
                    && broadphase.can_hold(body.kind(), &body.swept_bounds(dt, thinnest))
            });
        if !stays_finite {
            self.note_unfit();
            return Err(self.refuse(PhysicsError::NotFinite));
        }
        // Under the clamp policy (card 8-50) a body beyond the limits is brought back to them.
        let clamped = self.clamp_scratch();
        // Finite but absurd: a diverged scene (card 8-25). Refused as a whole, like an overflow.
        if !self.scratch.iter().flatten().all(Body::motion_is_bounded) {
            self.note_diverged();
            return Err(self.refuse(PhysicsError::Diverged));
        }
        for (slot, copy) in self.slots.iter_mut().zip(&self.scratch) {
            store(slot, copy.as_ref());
        }
        self.solver.commit();
        self.clamped = clamped;
        // `can_hold` was checked above for every body, so this cannot fail on a committed step; the
        // check and the move must stay equivalent for the step to remain atomic.
        self.broadphase.move_proxies(&self.slots, dt, thinnest)?;
        self.mark_grown(dt, thinnest);
        self.step_dt = dt;
        self.steps += 1;
        if self.sleep.enabled {
            self.islands.tick(&self.slots, &self.sleep, dt);
        }
        self.find_pairs();
        self.collide();
        if self.sleep.enabled {
            self.islands.sleep(&mut self.slots, &self.sleep);
        }
        Ok(())
    }

    /// Remembers which bodies of the step's copies are beyond the bounds, in slot order.
    fn note_diverged(&mut self) {
        name_bodies(&self.slots, &self.scratch, &mut self.diverged, |copy| {
            !copy.motion_is_bounded()
        });
    }

    /// Remembers which bodies of the step's copies are not finite or cannot be held by the
    /// broadphase (card 8-38), in slot order: the culprits of a step refused as
    /// [`PhysicsError::NotFinite`]. A solver that overflowed with every body still finite names
    /// nobody.
    fn note_unfit(&mut self) {
        let broadphase = &self.broadphase;
        name_bodies(&self.slots, &self.scratch, &mut self.diverged, |copy| {
            !(copy.motion_is_finite() && broadphase.can_hold(copy.kind(), &copy.bounds()))
        });
    }

    /// The bodies behind the last step's refusal, in slot order: those whose speed passed
    /// [`MAX_SPEED`](crate::core::MAX_SPEED) or [`MAX_SPIN`](crate::core::MAX_SPIN) when the step
    /// was refused as [`PhysicsError::Diverged`] (card 8-49), and those whose new state was not a
    /// finite number or left the space the broadphase can hold when it was refused as
    /// [`PhysicsError::NotFinite`] (card 8-38: a huge force or torque on one body names that
    /// body); empty after a step that succeeded. A body that overflowed only through a contact with
    /// the culprit is named too. A refusal of `NotFinite` names nobody when only the solver
    /// overflowed and every body stayed finite. A call with a time step that is not valid is not
    /// a step and leaves the list as it was. The list is a snapshot: it still names a body that was
    /// destroyed since (a destroyed handle never names a later body), and changing the speed policy
    /// does not clear it; only the next step does.
    ///
    /// The world is unchanged by a refused step, so these bodies still have the speeds they had
    /// before it; the speed that crossed the bound is the result of a contact or a force of that
    /// step. Setting such a body's velocity down may not be enough when its neighbours keep the
    /// same contact (card 8-48); destroying it removes that contact, which was enough in the
    /// chains tested (a fast body that is left may still hit something else), and choosing
    /// [`SpeedPolicy::Clamp`] avoids the refusal.
    #[must_use]
    pub fn diverged_bodies(&self) -> &[BodyHandle<D>] {
        &self.diverged
    }

    /// Grows the boxes of the broadphase for the step time `dt` and the thinnest shape of the world
    /// now, when a body was made, destroyed or given a velocity since then or either of the two
    /// changed (a refused step keeps the boxes it grew, and says so in `grown_dt`), and
    /// marks the pairs to be found again (card 9-60): a fast body made just before the step, or a
    /// step longer than the last, would otherwise be looked for with a box grown for another step.
    /// A box the broadphase cannot hold leaves all of them as they are.
    fn regrow_boxes(&mut self, dt: f32) {
        let thinnest = thinnest_shape(&self.slots);
        let same = dt.to_bits() == self.grown_dt.to_bits()
            && thinnest.to_bits() == self.grown_thinnest.to_bits();
        if same && !self.boxes_stale && !self.contacts_stale {
            return;
        }
        let broadphase = &self.broadphase;
        let fits = self.slots.iter().flatten().all(|slot| {
            broadphase.can_hold(slot.body.kind(), &slot.body.swept_bounds(dt, thinnest))
        });
        if fits
            && self
                .broadphase
                .move_proxies(&self.slots, dt, thinnest)
                .is_ok()
        {
            self.mark_grown(dt, thinnest);
            self.contacts_stale = true;
        }
    }

    /// Records that the boxes were grown for the step time `dt` and the thinnest shape `thinnest`.
    fn mark_grown(&mut self, dt: f32, thinnest: f32) {
        self.grown_dt = dt;
        self.grown_thinnest = thinnest;
        self.boxes_stale = false;
    }

    /// Holds back every body of the step's copies that moved far enough ([`is_far`]) or
    /// turned a point farther than its own thinnest size into a shape thinner than that ([`Follow`],
    /// [`is_searched`], card 9-74), and every body such a body meets, to where they first meet
    /// (cards 9-59, 9-61); each keeps the rest of its velocity, and the two are parted along the
    /// normal as the contact solver would part them: momentum kept, bouncing by their restitution
    /// (cards 9-62, 9-63). This goes in rounds, at most [`TRAVEL_ROUNDS`], until one holds nothing
    /// back (card 9-67).
    fn limit_travel(&mut self, dt: f32) {
        self.held.fill(None);
        self.reshaped.fill(false);
        if !D::follow_limit().is_finite() {
            return;
        }
        list_followed(
            &self.slots,
            &self.scratch,
            (&mut self.followed, &mut self.turn_only),
        );
        if self.followed.is_empty() {
            return;
        }
        // Card 9-104: the bodies an earlier round holds back are added to it as the rounds go.
        self.reach.clone_from(&self.followed);
        self.make_groups();
        // Stops at the first round that holds nothing back.
        (0..TRAVEL_ROUNDS).all(|round| self.travel_round(round > 0, dt));
    }

    /// One round of [`Self::limit_travel`]: every body's first hit on the paths as they now are,
    /// then the holding back and parting of the bodies that have one; false when none has (card
    /// 9-67: a later round searches the pairs the rounds before left inside each other, on the
    /// paths they shortened, so a body that chases one held back by a third is held too, instead of
    /// ending the step inside it).
    fn travel_round(&mut self, later: bool, dt: f32) -> bool {
        list_paths(&self.slots, &self.scratch, &mut self.paths);
        let lists = &mut self.sweeps;
        let (live, widest) = list_swept::<D>(&self.paths, &mut lists.swept, &mut lists.wide);
        let followed_widest = list_followed_swept::<D>(
            &self.paths,
            &self.reach,
            &mut lists.followed_swept,
            &mut lists.followed_wide,
        );
        let travel = Travel {
            swept: Sweep {
                sorted: lists.swept.get(..live).unwrap_or_default(),
                widest,
                wide: &lists.wide,
            },
            followed_swept: Sweep {
                sorted: &lists.followed_swept,
                widest: followed_widest,
                wide: &lists.followed_wide,
            },
            paths: &self.paths,
            slots: &self.slots,
            scratch: &self.scratch,
            joints: &self.joints,
            followed: &self.followed,
            turn_only: &self.turn_only,
            margin: self.speculative_margin,
            later,
            reshaped: &self.reshaped,
        };
        for (index, held) in self.held.iter_mut().enumerate() {
            *held = travel_fraction(&travel, index);
        }
        if self.held.iter().all(Option::is_none) {
            return false;
        }
        for (part, held) in self.parts.iter_mut().zip(&self.held) {
            *part = held.map(|(fraction, _, _)| fraction);
        }
        join_parts(&mut self.parts, self.joints.live(), &self.scratch);
        for (reshaped, part) in self.reshaped.iter_mut().zip(&self.parts) {
            *reshaped |= part.is_some();
        }
        self.reach_the_held();
        for index in 0..self.scratch.len() {
            self.hold_back(index);
        }
        for index in 0..self.scratch.len() {
            self.part(index, dt);
        }
        true
    }

    /// Adds the bodies this round held back to [`Self::reach`], which keeps them for the rest of
    /// the step (card 9-104).
    fn reach_the_held(&mut self) {
        let held = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part.is_some());
        for (index, _) in held {
            insert_sorted(&mut self.reach, index);
        }
    }

    /// Puts the copy in `index` at the fraction of its way that `limit_travel` worked out for it
    /// (its own, or that of a body it is joined to, card 9-72), turned back to its orientation
    /// there (card 9-71).
    fn hold_back(&mut self, index: usize) {
        let start = self.slots[index]
            .as_ref()
            .map(|slot| (slot.body.position(), slot.body.rotation()));
        if let (Some(fraction), Some((position, rotation)), Some(copy)) =
            (self.parts[index], start, self.scratch[index].as_mut())
        {
            copy.retreat(position, fraction);
            copy.turn_back(rotation, fraction);
        }
    }

    /// Parts the copy in `index` from what it met at its time of impact, if the two still close
    /// (card 9-63: one push on both, in slot order, from the speeds they have by then), at the pose
    /// where they touch, at most a step of `dt` on (card 9-92, [`time_to_touch`]): the two are moved
    /// there for the push and put back where they were held, and the push acts at the middle of the
    /// points of their contact within [`TOUCH_REACHED`] of the nearest (a rigid hit acts where they
    /// touch: a thin plate that lands near upright touches with one edge of its narrow face, and the
    /// middle of that face, the other edge 2.4 mm above the slab, gave it 0.07 m of arm for 0.04). A
    /// pair that does not touch by then is not pushed and is left to its contact. This is done only
    /// for a pair one body of which is followed for its turn alone ([`Follow::Turning`]); any other
    /// pair is parted where it was held, as before: parting every pair where it touches moved 14
    /// recorded tests, and a row of eight boxes hit at 450 m/s passed through itself. A pair that
    /// touches at once is moved by no time, but its rotations are normalised again for the push
    /// (the last bits only); where they were held is put back exactly.
    fn part(&mut self, index: usize, dt: f32) {
        let Some(&Some((_, normal, other))) = self.held.get(index) else {
            return;
        };
        let margin = self.speculative_margin;
        let turning = |slot: usize| self.turn_only.get(slot).copied().flatten().is_some();
        if !(turning(index) || turning(other)) {
            self.push_apart((index, other), normal, margin);
            return;
        }
        let (Some(Some(first)), Some(Some(second))) =
            (self.scratch.get(index), self.scratch.get(other))
        else {
            return;
        };
        let Some((time, gap, normal)) = time_to_touch(first, second, (dt, margin)) else {
            return;
        };
        let held = [
            (index, first.position(), first.rotation()),
            (other, second.position(), second.rotation()),
        ];
        let (near, far) = (ahead(first, time), ahead(second, time));
        let touching = [
            (index, near.position, near.rotation),
            (other, far.position, far.rotation),
        ];
        self.place_copies(touching);
        self.push_apart(
            (index, other),
            normal,
            gap.max(0.0) + margin * TOUCH_REACHED,
        );
        self.place_copies(held);
    }

    /// Puts each copy of `poses` (slot, position, orientation) there (card 9-92).
    fn place_copies(&mut self, poses: [(usize, D::Vec, D::Rot); 2]) {
        for pose in poses {
            place_copy(&mut self.scratch, pose);
        }
    }

    /// The push of [`Self::part`] on the copy in `index` and what it met, where they now are, at the
    /// middle of the points of their contact within `reach`. A pair that began the step in touch,
    /// whose contact point does not close (the two turn) but whose centres do, is pushed apart by the
    /// closing of the centres (card 9-133).
    fn push_apart(&mut self, (index, other): (usize, usize), normal: D::Vec, reach: f32) {
        let (Some(Some(first)), Some(Some(second))) =
            (self.scratch.get(index), self.scratch.get(other))
        else {
            return;
        };
        let point = D::meeting_point(&first.placed(), &second.placed(), reach);
        let levers: Levers<D> = point.and_then(|point| {
            Some((
                D::lever(first, point, normal)?,
                D::lever(second, point, normal)?,
            ))
        });
        let friction = (first.friction() * second.friction()).sqrt();
        // Two bodies of one group that meet are parted as single bodies.
        let apart = self.group.get(index) != self.group.get(other);
        let (group1, group2) = (self.grouped(index, apart), self.grouped(other, apart));
        let Some((push, [first, second])) = self.parting_of(
            (index, other),
            [first, second],
            [group1, group2],
            (levers, normal),
        ) else {
            return;
        };
        let (turn_first, turn_second) = (first.lever, second.lever);
        self.shove_group((index, group1), normal, -push, turn_first);
        self.shove_group((other, group2), normal, push, turn_second);
        if let (Some(point), None, None) = (point, group1, group2) {
            let most = friction * push;
            self.brake((index, group1), (other, group2), (point, normal, most));
        }
    }

    /// The push that parts the copies in `index` and `other` (`bodies`, in `groups`) along `normal`,
    /// and the two sides it acts on. Card 9-133: where the contact point of a pair that began the
    /// step in touch parts (the two turn) but their centres close, the pair is parted by the closing
    /// of the centres, without a turn; else it would stay held every step with its speeds unchanged.
    fn parting_of<'a>(
        &self,
        (index, other): (usize, usize),
        bodies: [&'a Body<D>; 2],
        groups: [Option<usize>; 2],
        (levers, normal): (Levers<D>, D::Vec),
    ) -> Option<(f32, [Side<'a, D>; 2])> {
        let threshold = self.restitution_threshold;
        let sides = [
            self.side(bodies[0], groups[0], levers.map(|(lever, _)| lever)),
            self.side(bodies[1], groups[1], levers.map(|(_, lever)| lever)),
        ];
        if let Some(push) = parting_push(&sides[0], &sides[1], normal, threshold) {
            return Some((push, sides));
        }
        if levers.is_none() || !self.began_in_touch(index, other) {
            return None;
        }
        let plain = [
            self.side(bodies[0], groups[0], None),
            self.side(bodies[1], groups[1], None),
        ];
        let push = parting_push(&plain[0], &plain[1], normal, threshold)?;
        Some((push, plain))
    }

    /// Whether the bodies in slots `index` and `other` began the step in touch: inside each other
    /// or within the speculative margin (card 9-133). Such a pair is a contact, not a hit: its
    /// contact is as the step began.
    fn began_in_touch(&self, index: usize, other: usize) -> bool {
        let placed = |slot: usize| {
            self.slots
                .get(slot)
                .and_then(Option::as_ref)
                .map(|slot| slot.body.placed())
        };
        let margin = self.speculative_margin;
        match (placed(index), placed(other)) {
            (Some(first), Some(second)) => D::gap_between(&first, &second, margin).is_some(),
            _ => false,
        }
    }

    /// Brakes the slide of the copies in `index` and `other` past each other at `point`, across
    /// `normal`, by one push along the slide of at most `most` (card 9-90: the friction of the pair
    /// times the parting push, as the contact solver brakes a slide), so a fast body that hits a
    /// floor leaves it rolling, as its contact would have made it; the push stops the slide at
    /// most, so it adds no energy. Card 9-90 called it only for a pair one body of which cannot
    /// move; card 9-105 calls it for every pair that is not in a joint group, and undoes it when
    /// either body is beyond the bounds of motion afterwards (the brake stops the whole slide in
    /// one push, which gave a light ball hit off its centre by a heavy one more spin than the
    /// bound); card 9-120 keeps the largest part of the brake that leaves both bodies within the
    /// speeds a body may be given ([`MAX_GIVEN_SPEED`](crate::core::MAX_GIVEN_SPEED), the room the
    /// solver needs), found by halving, and puts the velocities back bit for bit when no part
    /// fits, instead of undoing the whole brake with a push the other way. A group is pushed
    /// without a turn, so a slide from its spin cannot be stopped and the push would only shove
    /// the group along (the independent review). It runs only after
    /// [`parting_push`] gave a push, so the pair moves under a push; a slide of zero has no
    /// direction and is left alone.
    fn brake(
        &mut self,
        (index, group1): (usize, Option<usize>),
        (other, group2): (usize, Option<usize>),
        (point, normal, most): (D::Vec, D::Vec, f32),
    ) {
        let (Some(Some(first)), Some(Some(second))) =
            (self.scratch.get(index), self.scratch.get(other))
        else {
            return;
        };
        let Some(slide) = D::slide(first, second, point, normal) else {
            return;
        };
        let speed = slide.length_squared().sqrt();
        if speed <= 0.0 {
            return;
        }
        let along = slide * (1.0 / speed);
        let first = self.side(first, group1, D::lever(first, point, along));
        let second = self.side(second, group2, D::lever(second, point, along));
        let (moving, reach) = give(&first, &second);
        let amount = (speed / (moving + reach)).min(most);
        let run = BrakeRun {
            ends: [(index, group1), (other, group2)],
            along,
            turns: [first.lever, second.lever],
            saved: self.velocities_of(index, other),
        };
        self.braked_by(&run, amount);
        if self.pair_is_bounded(index, other) {
            return;
        }
        // The brake stops the whole slide in one push; a fast slide gives a light body more spin
        // than the bound (card 9-105). The largest part of that push that leaves the pair within
        // the given speeds (half the bounds, the room the solver needs) is found by halving.
        let (kept, _) = (0..PARTIAL_ROUNDS).fold((0.0_f32, amount), |(kept, over), _| {
            let middle = 0.5 * (kept + over);
            self.braked_by(&run, middle);
            let fits = self.pair_is_given(index, other);
            (choose(fits, middle, kept), choose(fits, over, middle))
        });
        if kept > 0.0 {
            self.braked_by(&run, kept);
        } else {
            self.put_back(&run);
        }
    }

    /// Puts the pair of `run` where it was before the brake and brakes it by `share` (an amount of
    /// push along the slide, at most the whole of it).
    fn braked_by(&mut self, run: &BrakeRun<D>, share: f32) {
        self.put_back(run);
        let [(index, group1), (other, group2)] = run.ends;
        self.shove_group((index, group1), run.along, -share, run.turns[0]);
        self.shove_group((other, group2), run.along, share, run.turns[1]);
    }

    /// The velocities of the copies in `index` and `other` (an empty slot has none).
    fn velocities_of(&self, index: usize, other: usize) -> [Option<(D::Vec, D::Ang)>; 2] {
        [index, other].map(|slot| self.scratch.get(slot)?.as_ref().map(Body::velocities))
    }

    /// Puts back the velocities of the pair of `run` taken by [`Self::velocities_of`].
    fn put_back(&mut self, run: &BrakeRun<D>) {
        let copies = &mut self.scratch;
        for (&(slot, _), saved) in run.ends.iter().zip(run.saved) {
            restore(copies.get_mut(slot), saved);
        }
    }

    /// True when the copies in `index` and `other` are within the speeds a body may be given (a
    /// slot that is empty counts as within).
    fn pair_is_given(&self, index: usize, other: usize) -> bool {
        [index, other]
            .into_iter()
            .filter_map(|slot| self.scratch.get(slot)?.as_ref())
            .all(Body::motion_is_given)
    }

    /// True when the copies in `index` and `other` are within the bounds of motion (a slot that
    /// is empty counts as within).
    fn pair_is_bounded(&self, index: usize, other: usize) -> bool {
        [index, other]
            .into_iter()
            .filter_map(|slot| self.scratch.get(slot)?.as_ref())
            .all(Body::motion_is_bounded)
    }

    /// The group of the body in `index` when it has more than one body and `apart` (card 9-72).
    fn grouped(&self, index: usize, apart: bool) -> Option<usize> {
        let root = *self.group.get(index)?;
        let &(mass, count) = self.group_mass.get(root)?;
        (apart && count > 1 && mass > 0.0).then_some(root)
    }

    /// The [`Side`] of `body` for the push: its group's mass and no lever when `group` is one.
    fn side<'a>(
        &self,
        body: &'a Body<D>,
        group: Option<usize>,
        lever: Option<Lever<D>>,
    ) -> Side<'a, D> {
        let mass = group
            .and_then(|root| self.group_mass.get(root))
            .map(|&(mass, _)| mass);
        match mass {
            Some(mass) if mass > 0.0 => Side {
                body,
                inverse_mass: 1.0 / mass,
                lever: None,
            },
            _ => Side {
                body,
                inverse_mass: body.inverse_mass(),
                lever,
            },
        }
    }

    /// Gives the push of `amount` to the body in `index`, or alike to every body of its `group`
    /// (card 9-72: the same change of velocity, the push over the group's mass, so the group's
    /// momentum changes by the push and its joints are not torn).
    fn shove_group(
        &mut self,
        (index, group): (usize, Option<usize>),
        normal: D::Vec,
        amount: f32,
        lever: Option<Lever<D>>,
    ) {
        let Some(root) = group else {
            self.shove_one(index, normal, amount, lever);
            return;
        };
        let Some(&(mass, _)) = self.group_mass.get(root) else {
            return;
        };
        let change = amount / mass;
        self.group
            .iter()
            .zip(self.scratch.iter_mut())
            .filter(|&(&slot, _)| slot == root)
            .filter_map(|(_, copy)| copy.as_mut())
            .for_each(|body| body.push_along(normal, change));
    }

    /// [`shove`] on the body in `index` alone.
    fn shove_one(&mut self, index: usize, normal: D::Vec, amount: f32, lever: Option<Lever<D>>) {
        if let Some(Some(body)) = self.scratch.get_mut(index) {
            shove(body, normal, amount, lever);
        }
    }

    /// Works out the joint groups of the step (card 9-72): dynamic bodies joined directly or along
    /// a chain of joints share the smallest slot among them, and that slot holds their mass.
    fn make_groups(&mut self) {
        for (index, root) in self.group.iter_mut().enumerate() {
            *root = index;
        }
        let movable = |index: usize| matches!(self.scratch.get(index), Some(Some(body)) if body.inverse_mass() > 0.0);
        let joined = self.joints.live().iter().filter_map(ends_of);
        for (a, b) in joined.filter(|&(a, b)| movable(a) && movable(b)) {
            unite(&mut self.group, a, b);
        }
        self.group_mass.fill((0.0, 0));
        for index in 0..self.group.len() {
            let root = root_of(&self.group, index);
            self.group[index] = root;
            let mass = self
                .scratch
                .get(index)
                .and_then(Option::as_ref)
                .map(Body::mass);
            count_in(&mut self.group_mass, root, mass);
        }
    }

    /// Clamps the dynamic bodies of the step's copies to the limits of the policy and returns how
    /// many it changed; nothing happens under [`SpeedPolicy::Refuse`].
    fn clamp_scratch(&mut self) -> usize {
        let SpeedPolicy::Clamp { linear, angular } = self.speed_policy else {
            return 0;
        };
        self.scratch
            .iter_mut()
            .flatten()
            .map(|body| body.clamp_motion(linear, angular))
            .filter(|&changed| changed)
            .count()
    }

    /// Chooses what a step does with a speed beyond the bounds ([`SpeedPolicy`]); a world
    /// starts with [`SpeedPolicy::Refuse`]. Takes effect from the next step and changes no body.
    ///
    /// # Errors
    /// [`PhysicsError::InvalidSpeedLimit`] for a limit that is not finite, not above zero or above
    /// [`MAX_GIVEN_SPEED`](crate::core::MAX_GIVEN_SPEED) or
    /// [`MAX_GIVEN_SPIN`](crate::core::MAX_GIVEN_SPIN); the policy is then unchanged.
    pub fn set_speed_policy(&mut self, policy: SpeedPolicy) -> Result<(), PhysicsError> {
        policy.validate()?;
        self.speed_policy = policy;
        Ok(())
    }

    /// What a step does with a speed beyond the bounds.
    #[must_use]
    pub fn speed_policy(&self) -> SpeedPolicy {
        self.speed_policy
    }

    /// How many bodies the last successful step clamped (zero under [`SpeedPolicy::Refuse`], and
    /// before the first step). A refused step leaves it as it was.
    #[must_use]
    pub fn clamped_bodies(&self) -> usize {
        self.clamped
    }

    /// What a refused step does: the forces and torques applied for it are dropped (a force acts
    /// in the next step only, and this one has been refused; kept, a huge force would make every
    /// later step fail too, card 8-36); nothing else changes. Returns `error`.
    fn refuse(&mut self, error: PhysicsError) -> PhysicsError {
        for slot in self.slots.iter_mut().flatten() {
            slot.body.clear_forces();
        }
        error
    }

    /// A hash of the simulation state: capacity, gravity, then every live body (handle, then all
    /// state) in slot-index order, floats by bit pattern, then the warm start of the solver (the
    /// impulses of the last step's contacts; nothing when there are none). A sleeping body adds one
    /// tag byte after its state, so the sleep flag is covered and a world in which nothing sleeps
    /// adds nothing for sleeping. The rest timers are not hashed: they only decide when a body
    /// falls asleep, which the flag then shows. Equal inputs give equal hashes on every
    /// run; any change of a live body's state changes it. It does not cover the order in which freed
    /// slots will be reused, so two worlds that reached the same live bodies by different destroy
    /// orders hash equal and may hand out different handles on the next create.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_u32(self.capacity);
        self.gravity.write_bits(&mut hasher);
        for slot in self.slots.iter().flatten() {
            hasher.write_u32(slot.handle.index());
            hasher.write_u32(slot.handle.generation());
            slot.body.write_bits(&mut hasher);
        }
        self.solver.write_bits(&mut hasher);
        // Only a clamping world adds its limits, so a world that refuses (the default) hashes as
        // it did before the policy existed.
        if let SpeedPolicy::Clamp { linear, angular } = self.speed_policy {
            hasher.write_u8(1);
            hasher.write_f32(linear);
            hasher.write_f32(angular);
        }
        hasher.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{BodyKind, Dim};
    use crate::core::{MAX_GIVEN_SPEED, MAX_GIVEN_SPIN, MAX_PAIRS};
    use crate::d2::{Aabb2, D2, Rot2, Shape2};
    use base::math::Vec2;
    use base::pool::Handle;

    type World2 = World<D2>;
    type Desc2 = BodyDesc<D2>;

    const DT: f32 = 1.0 / 60.0;
    const G: f32 = -9.8;

    #[test]
    fn a_dimension_without_limits_never_counts_a_way_as_far() {
        assert!(!is_far::<D2>(1.0e6, 1.0e6));
    }

    #[test]
    fn a_way_is_far_past_half_a_metre_alone_or_past_a_metre_with_its_turn() {
        use crate::d3::D3;
        assert!(!is_far::<D3>(0.5, 0.0), "half a metre is not far");
        assert!(is_far::<D3>(0.5001, 0.0), "past half a metre is far");
        assert!(!is_far::<D3>(0.5, 0.5), "a metre with the turn is not far");
        assert!(
            is_far::<D3>(0.3, 0.7001),
            "past a metre with the turn is far"
        );
    }

    fn world(max_bodies: u32, gravity: Vec2) -> World2 {
        match World::new(WorldConfig {
            max_bodies,
            gravity,
            max_pairs: 256,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 256,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        }) {
            Ok(world) => world,
            Err(error) => panic!("world must build: {error}"),
        }
    }

    fn circle(radius: f32) -> Shape2 {
        Shape2::Circle { radius }
    }

    fn dynamic(x: f32, y: f32) -> Desc2 {
        Desc2::new(BodyKind::Dynamic, Vec2::new(x, y), circle(0.5))
    }

    fn create(world: &mut World2, desc: &Desc2) -> BodyHandle<D2> {
        match world.create_body(desc) {
            Ok(handle) => handle,
            Err(error) => panic!("body must be created: {error}"),
        }
    }

    fn state(world: &World2, handle: BodyHandle<D2>) -> Body<D2> {
        match world.body(handle) {
            Ok(body) => *body,
            Err(error) => panic!("body must exist: {error}"),
        }
    }

    fn step_n(world: &mut World2, steps: u32) {
        for _ in 0..steps {
            assert_eq!(world.step(DT), Ok(()));
        }
    }

    fn stale<T>(result: Result<T, PhysicsError>) -> bool {
        result.err() == Some(PhysicsError::StaleHandle)
    }

    /// Bit-for-bit equality of two floats (the tests compare exact results on purpose).
    fn same(a: f32, b: f32) -> bool {
        a.to_bits() == b.to_bits()
    }

    /// A static floor (slot 0) and a light ball (slot 1) that slides over it at 2400 m/s, the
    /// copies of the step in `scratch` and the groups made, ready for [`World::brake`] (card 9-120).
    fn sliding_ball() -> Result<World<crate::d3::D3>, PhysicsError> {
        use crate::d3::{D3, Shape3};
        use base::math::Vec3;
        let mut world = World::<D3>::new(WorldConfig {
            max_bodies: 4,
            gravity: Vec3::ZERO,
            max_pairs: 16,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 16,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DISABLED,
        })?;
        world.create_body(&BodyDesc::<D3>::new(
            BodyKind::Static,
            Vec3::new(0.0, -1.0, 0.0),
            Shape3::Box {
                half_extents: Vec3::new(50.0, 1.0, 50.0),
            },
        ))?;
        world.create_body(&BodyDesc::<D3> {
            linear_velocity: Vec3::new(2400.37, -100.7, 0.31),
            density: 0.001,
            ..BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::new(0.0, 0.5, 0.0),
                Shape3::Sphere { radius: 0.5 },
            )
        })?;
        for (copy, slot) in world.scratch.iter_mut().zip(&world.slots) {
            *copy = slot.as_ref().map(|slot| slot.body);
        }
        world.make_groups();
        Ok(world)
    }

    /// The brake of the ball of [`sliding_ball`] at the point under it, with no limit of friction.
    fn brake_the_ball(world: &mut World<crate::d3::D3>) {
        use base::math::Vec3;
        world.brake(
            (0, None),
            (1, None),
            (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), f32::MAX),
        );
    }

    #[test]
    fn a_brake_that_would_give_the_ball_more_spin_than_the_bound_stops_as_much_of_the_slide_as_the_given_spin_allows()
    -> Result<(), PhysicsError> {
        // Card 9-120: the whole brake gives this light ball far more than 2000 rad/s; what it keeps
        // is the largest part that leaves it within the spin a body may be given (1000 rad/s).
        let mut world = sliding_ball()?;
        brake_the_ball(&mut world);
        let ball = world.scratch[1].as_ref().ok_or(PhysicsError::StaleHandle)?;
        let spin = ball.angular_velocity().length();
        assert!(
            spin > 0.99 * MAX_GIVEN_SPIN && spin <= MAX_GIVEN_SPIN,
            "spin {spin}"
        );
        assert!(
            ball.linear_velocity().x < 2400.0 - 100.0,
            "slide not braked"
        );
        assert!(ball.motion_is_bounded());
        Ok(())
    }

    #[test]
    fn a_brake_with_no_room_for_any_spin_puts_the_velocities_back_bit_for_bit()
    -> Result<(), PhysicsError> {
        // Card 9-120: the ball already turns beyond the given spin the way the brake turns it, so
        // no part of the brake fits; the velocities are the ones it had, not the ones a push and
        // its opposite leave (which differ in the last bits).
        use base::math::Vec3;
        let mut world = sliding_ball()?;
        if let Some(Some(ball)) = world.scratch.get_mut(1) {
            ball.push_turn(Vec3::new(0.3, 0.0, -1900.1237));
        }
        let before = world.scratch[1].ok_or(PhysicsError::StaleHandle)?;
        brake_the_ball(&mut world);
        let after = world.scratch[1].ok_or(PhysicsError::StaleHandle)?;
        let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        assert_eq!(
            bits(after.linear_velocity()),
            bits(before.linear_velocity())
        );
        assert_eq!(
            bits(after.angular_velocity()),
            bits(before.angular_velocity())
        );
        Ok(())
    }

    #[test]
    fn a_brake_with_no_room_leaves_a_minus_zero_as_it_was() -> Result<(), PhysicsError> {
        // Card 9-120 (review): a push of nothing still adds a zero to every component, which turns
        // a minus zero into a plus zero; the bits of the velocities are put back and left alone.
        use base::math::Vec3;
        let mut world = sliding_ball()?;
        if let Some(Some(ball)) = world.scratch.get_mut(1) {
            ball.restore_velocities((
                Vec3::new(2400.37, -100.7, -0.0),
                Vec3::new(-0.0, -0.0, -1900.1237),
            ));
        }
        let before = world.scratch[1].ok_or(PhysicsError::StaleHandle)?;
        brake_the_ball(&mut world);
        let after = world.scratch[1].ok_or(PhysicsError::StaleHandle)?;
        let bits = |v: Vec3| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()];
        assert_eq!(
            bits(after.linear_velocity()),
            bits(before.linear_velocity())
        );
        assert_eq!(
            bits(after.angular_velocity()),
            bits(before.angular_velocity())
        );
        Ok(())
    }

    #[test]
    fn the_time_of_impact_keeps_the_path_of_every_body_and_none_for_an_empty_slot()
    -> Result<(), PhysicsError> {
        // Card 9-78: the paths are worked out once a round, not once a pair (3D: 2D follows none).
        use crate::d3::{D3, Shape3};
        use base::math::Vec3;
        let mut world = World::<D3>::new(WorldConfig {
            max_bodies: 8,
            gravity: Vec3::ZERO,
            max_pairs: 64,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 64,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DISABLED,
        })?;
        let cube = |x: f32, velocity: Vec3| BodyDesc::<D3> {
            linear_velocity: velocity,
            angular_velocity: Vec3::new(0.0, 0.0, 1.0),
            ..BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::new(x, 0.0, 0.0),
                Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            )
        };
        let fast = world.create_body(&cube(0.0, Vec3::new(120.0, 0.0, 0.0)))?;
        let gone = world.create_body(&cube(50.0, Vec3::ZERO))?;
        let slow = world.create_body(&cube(-50.0, Vec3::new(0.0, 6.0, 0.0)))?;
        // A step with the body there, so its slot holds a path, then without it.
        world.step(DT)?;
        assert!(
            world
                .paths
                .get(gone.index() as usize)
                .is_some_and(Option::is_some)
        );
        world.destroy_body(gone)?;
        let before = [*world.body(fast)?, *world.body(slow)?];
        world.step(DT)?;
        for (handle, begun) in [fast, slow].into_iter().zip(before) {
            let path = path_of(&begun, world.body(handle)?);
            assert_eq!(world.paths.get(handle.index() as usize), Some(&Some(path)));
        }
        assert_eq!(world.paths.get(gone.index() as usize), Some(&None));
        Ok(())
    }

    #[test]
    fn a_body_made_in_a_freed_slot_between_steps_stops_a_fast_body() -> Result<(), PhysicsError> {
        // Card 9-84: the sweep keeps its order from one step to the next; a wall made in the slot
        // of a body destroyed far away must be found where it now is.
        use crate::d3::{D3, Shape3};
        use base::math::Vec3;
        let mut world = World::<D3>::new(WorldConfig {
            max_bodies: 4,
            gravity: Vec3::ZERO,
            max_pairs: 16,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 16,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DISABLED,
        })?;
        let fixed = |x: f32, half_extents: Vec3| {
            BodyDesc::new(
                BodyKind::Static,
                Vec3::new(x, 0.0, 0.0),
                Shape3::Box { half_extents },
            )
        };
        let fast = world.create_body(&BodyDesc::<D3> {
            linear_velocity: Vec3::new(120.0, 0.0, 0.0),
            ..BodyDesc::new(
                BodyKind::Dynamic,
                Vec3::ZERO,
                Shape3::Box {
                    half_extents: Vec3::splat(0.5),
                },
            )
        })?;
        let far = world.create_body(&fixed(-50.0, Vec3::splat(0.5)))?;
        world.step(DT)?;
        let start = world.body(fast)?.position().x;
        world.destroy_body(far)?;
        // Two metres a step: without the time of impact the body would end past the wall.
        let wall_at = start + 1.2;
        let wall = world.create_body(&fixed(wall_at, Vec3::new(0.05, 3.0, 3.0)))?;
        assert_eq!(wall.index(), far.index());
        world.step(DT)?;
        let end = world.body(fast)?.position().x;
        assert!(
            end < wall_at,
            "the body went from {start} to {end}, past the wall at {wall_at}"
        );
        Ok(())
    }

    /// A 3D body of `shape` at `position`, moving at `velocity` and turning at `spin`.
    fn moving_3d(
        shape: &crate::d3::Shape3,
        position: base::math::Vec3,
        (velocity, spin): (base::math::Vec3, base::math::Vec3),
    ) -> Body<crate::d3::D3> {
        let desc = BodyDesc::<crate::d3::D3> {
            linear_velocity: velocity,
            angular_velocity: spin,
            ..BodyDesc::new(BodyKind::Dynamic, position, *shape)
        };
        match Body::from_desc(&desc) {
            Ok(body) => body,
            Err(error) => panic!("body must build: {error}"),
        }
    }

    #[test]
    fn the_touch_of_two_balls_counts_the_speed_of_both_and_is_found_up_to_the_horizon() {
        // Card 9-92: balls of radius 0.5 whose centres are `gap + 1` apart and close at 2 m/s.
        use crate::d3::Shape3;
        use base::math::Vec3;
        let ball = Shape3::Sphere { radius: 0.5 };
        let pair = |gap: f32| {
            let first = moving_3d(&ball, Vec3::ZERO, (Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO));
            let at = Vec3::new(gap + 1.0, 0.0, 0.0);
            let second = moving_3d(&ball, at, (Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO));
            (first, second)
        };
        let margin = DEFAULT_SPECULATIVE_MARGIN;
        // A touch exactly at the horizon is found; one just past it is not.
        let (first, second) = pair(2.0);
        let touch = time_to_touch(&first, &second, (1.0, margin));
        assert_eq!(touch.map(|(time, gap, _)| (time, gap)), Some((1.0, 0.0)));
        assert_eq!(time_to_touch(&first, &second, (0.999, margin)), None);
        // A touch far off: the search looks as far as the bodies can close by the horizon (at least
        // 2 m/s for 4 s, not less).
        let (first, second) = pair(7.99);
        let touch = time_to_touch(&first, &second, (4.0, margin));
        let time = touch.map_or(0.0, |(time, _, _)| time);
        assert!((time - 3.995).abs() <= 1e-3, "touch at {time}");
    }

    #[test]
    fn the_touch_of_a_turning_bar_counts_its_turn_times_its_reach_and_is_not_passed() {
        // Card 9-92: a bar 4 m long and 0.2 m thick turning at 10 rad/s about its middle lifts its
        // top face into a still ball 0.3 m above its axis and 1.5 m out, closing at about 15 m/s
        // there: more than its angular speed plus its reach (12), less than angular speed times reach (20).
        use crate::d3::{D3, Shape3};
        use base::math::Vec3;
        let bar = Shape3::Box {
            half_extents: Vec3::new(2.0, 0.1, 0.1),
        };
        let turning = moving_3d(&bar, Vec3::ZERO, (Vec3::ZERO, Vec3::new(0.0, 0.0, 10.0)));
        let ball = Shape3::Sphere { radius: 0.05 };
        let still = moving_3d(&ball, Vec3::new(1.5, 0.3, 0.0), (Vec3::ZERO, Vec3::ZERO));
        let margin = DEFAULT_SPECULATIVE_MARGIN;
        let touch = time_to_touch(&still, &turning, (0.02, margin));
        let Some((time, gap, _)) = touch else {
            panic!("the bar must reach the ball");
        };
        assert!(gap <= margin * TOUCH_REACHED && gap >= 0.0, "gap {gap}");
        // No earlier time on a fine grid has them touching: the first touch was not passed.
        let gap_at = |at: f32| {
            D3::gap_between(&ahead(&still, at), &ahead(&turning, at), 10.0).map(|(gap, _)| gap)
        };
        for sample in 0..1000_u16 {
            let at = time * f32::from(sample) / 1000.0;
            assert!(gap_at(at).is_some_and(|gap| gap > 0.0), "touching at {at}");
        }
        // The bar meets the ball when it has turned by 0.0992 rad (0.3 cos - 1.5 sin = 0.15); it
        // turns as one step of the engine does (the pair of its rotation moved on and normalised,
        // 2 atan(10 t / 2)), and gets there at 0.00993 s.
        assert!((0.0095..0.0105).contains(&time), "touch at {time}");
    }

    /// The calls of the depth that one step of a world of a fast box (along x, 120 m/s, at the
    /// origin) and a still box at `other` makes (card 9-96).
    fn depth_calls_of_a_fast_box_and_a_still_one(other: base::math::Vec3) -> u32 {
        use crate::d3::{D3, Shape3, depth_calls};
        use base::math::Vec3;
        let mut world = match World::<D3>::new(WorldConfig {
            max_bodies: 4,
            gravity: Vec3::ZERO,
            max_pairs: 16,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 16,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DISABLED,
        }) {
            Ok(world) => world,
            Err(error) => panic!("world must build: {error}"),
        };
        let shape = Shape3::Box {
            half_extents: Vec3::splat(0.5),
        };
        let fast = BodyDesc::<D3> {
            linear_velocity: Vec3::new(120.0, 0.0, 0.0),
            ..BodyDesc::new(BodyKind::Dynamic, Vec3::ZERO, shape)
        };
        let still = BodyDesc::<D3>::new(BodyKind::Static, other, shape);
        assert!(world.create_body(&fast).is_ok() && world.create_body(&still).is_ok());
        let before = depth_calls();
        assert_eq!(world.step(DT), Ok(()));
        depth_calls() - before
    }

    #[test]
    fn a_pair_in_touch_at_the_start_of_the_step_is_not_measured_for_its_depth() {
        // Card 9-96: the still box lies against the side of the way of the fast one, in touch: the
        // bounds say the pair is not inside each other, so the depth is not asked for.
        let calls = depth_calls_of_a_fast_box_and_a_still_one(base::math::Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(calls, 0);
    }

    #[test]
    fn the_depth_is_skipped_up_to_half_the_margin_of_overlap_and_asked_for_beyond_it() {
        // Card 9-96: the fast box slides along the face of a still one that it overlaps by 5 mm
        // (under half the margin of 2 cm) or by 2 cm on y: the first is ruled out, the second not.
        use base::math::Vec3;
        assert_eq!(
            depth_calls_of_a_fast_box_and_a_still_one(Vec3::new(0.0, 0.995, 0.0)),
            0
        );
        assert!(depth_calls_of_a_fast_box_and_a_still_one(Vec3::new(0.0, 0.98, 0.0)) > 0);
    }

    #[test]
    fn a_pair_inside_each_other_at_the_start_of_the_step_is_measured_for_its_depth() {
        // Card 9-96: a pair 0.5 m inside each other on every axis is no shallower than the limit.
        let calls = depth_calls_of_a_fast_box_and_a_still_one(base::math::Vec3::new(0.5, 0.5, 0.5));
        assert!(calls > 0, "calls: {calls}");
    }

    #[test]
    fn the_paths_near_a_span_are_those_that_meet_it_along_the_axis() {
        // Card 9-84: random spans, each checked against every other by brute force; spans that only
        // touch at an end meet.
        use base::rng::Pcg32;
        let mut rng = Pcg32::new(84, 1);
        let mut unit = || rng.next_f32();
        let mut spans: Vec<Swept> = (0..200)
            .map(|slot| {
                let low = unit() * 100.0 - 50.0;
                (low, low + unit() * 4.0, slot)
            })
            .collect();
        spans.push((10.0, 12.0, 200));
        spans.push((12.0, 13.0, 201));
        spans.push((8.0, 10.0, 202));
        assert_near_paths_meet(&spans);
    }

    /// Checks [`near_paths`] for every span of `spans` against every other, by brute force (card
    /// 9-84): spans meet when they share a point, ends included.
    fn assert_near_paths_meet(spans: &[Swept]) {
        let mut sorted = spans.to_vec();
        heap_sort_by_key(&mut sorted, sweep_key);
        let mut wide = Vec::new();
        for &entry in &sorted {
            note_widest(&mut wide, entry);
        }
        let widest = close_widest(&mut wide);
        leave_out(&mut sorted, &wide);
        let sweep = Sweep {
            sorted: &sorted,
            widest,
            wide: &wide,
        };
        for &(low, high, _) in spans {
            let mut near: Vec<usize> = near_paths(sweep, (low, high)).collect();
            heap_sort_by_key(&mut near, |&slot| slot);
            let meeting: Vec<usize> = spans
                .iter()
                .filter(|&&(start, end, _)| start <= high && end >= low)
                .map(|&(_, _, slot)| slot)
                .collect();
            assert_eq!(near, meeting, "span {low} to {high} of {spans:?}");
        }
    }

    #[test]
    fn the_paths_near_a_span_are_found_with_wide_paths_among_them() {
        // Card 9-98: a few very wide paths (a ground slab), more of them than are kept apart, among
        // narrow ones; each span is checked against every other by brute force, none found twice.
        use base::rng::Pcg32;
        let mut rng = Pcg32::new(98, 1);
        let mut unit = || rng.next_f32();
        let mut spans: Vec<Swept> = (0..300)
            .map(|slot| {
                let low = unit() * 100.0 - 50.0;
                let size = unit() * 3.0;
                // Every 25th path is 500 m wider than the others.
                let reach = size + 500.0 * f32::from(u8::from(slot % 25 == 0));
                (low, low + reach, slot)
            })
            .collect();
        spans.push((-40_000.0, 40_000.0, 300));
        assert_near_paths_meet(&spans);
        // Fewer paths than are kept apart: all of them are in the short list.
        assert_near_paths_meet(&spans[..WIDE_PATHS]);
    }

    #[test]
    fn a_wide_path_is_kept_apart_and_does_not_widen_the_sweep_of_the_others() {
        // Card 9-98: one slab 80 km wide among paths 1 m wide: the sweep reaches back by the width
        // of the narrow ones, the slab is in the short list. Fewer paths than the short list holds
        // all go in it (the widest first, the lower slot first among equals).
        use crate::d3::D3;
        let mut paths: Vec<Option<crate::d3::Aabb3>> = (0..40_u16)
            .map(|slot| Some(path_along_x(f32::from(slot), f32::from(slot) + 1.0)))
            .collect();
        paths.push(Some(path_along_x(-40_000.0, 40_000.0)));
        let mut swept = empty_sweep(paths.len());
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        let (live, widest) = list_swept::<D3>(&paths, &mut swept, &mut wide);
        assert_eq!(live, 41);
        assert!(same(widest, 1.0), "widest {widest}");
        // The paths as wide as the widest of the rest stay in the sweep: only the slab is apart.
        assert_eq!(wide, [(-40_000.0, 40_000.0, 40)]);
        // Another round gives the same; paths of about one width keep none apart, and a few paths
        // go all in the short list.
        let alike: Vec<Option<crate::d3::Aabb3>> = (0..40_u16)
            .map(|slot| {
                Some(path_along_x(
                    f32::from(slot),
                    f32::from(slot) + 1.0 + f32::from(slot % 3) * 0.4,
                ))
            })
            .collect();
        let mut alike_swept = empty_sweep(alike.len());
        let mut none_apart = Vec::with_capacity(WIDE_PATHS + 1);
        let (_, reach) = list_swept::<D3>(&alike, &mut alike_swept, &mut none_apart);
        assert!(
            none_apart.is_empty() && (reach - 1.8).abs() < 1e-3,
            "{none_apart:?} {reach}"
        );
        let (_, again) = list_swept::<D3>(&paths, &mut swept, &mut wide);
        assert!(same(again, 1.0));
        let mut few = empty_sweep(3);
        let mut kept = Vec::with_capacity(WIDE_PATHS + 1);
        let few_paths = [
            Some(path_along_x(0.0, 2.0)),
            Some(path_along_x(5.0, 6.0)),
            None,
        ];
        assert_eq!(list_swept::<D3>(&few_paths, &mut few, &mut kept), (2, 0.0));
        assert_eq!(kept, [(0.0, 2.0, 0), (5.0, 6.0, 1)]);
    }

    #[test]
    fn more_wide_paths_than_are_kept_apart_and_paths_of_infinite_width_are_found() {
        // Card 9-98: widths that grow by a factor of 3 over 15 paths (the 8 widest, each more than
        // twice the next, go apart), and 12 paths with both ends infinite as in 2D; each span is
        // checked against every other by brute force.
        let mut growing: Vec<Swept> = (0..15_u16)
            .scan(1.0_f32, |size, slot| {
                let low = f32::from(slot);
                let entry = (low, low + *size, usize::from(slot));
                *size *= 3.0;
                Some(entry)
            })
            .collect();
        growing.push((7.5, 7.75, 15));
        assert_near_paths_meet(&growing);
        let mut line: Vec<Swept> = (0..12)
            .map(|slot| (f32::NEG_INFINITY, f32::INFINITY, slot))
            .collect();
        line.push((1.0, 2.0, 12));
        assert_near_paths_meet(&line);
        assert_near_paths_meet(&line[..5]);
    }

    #[test]
    fn paths_as_wide_are_kept_in_the_order_noted_and_a_path_twice_the_rest_is_not_kept_apart() {
        // Card 9-98: of equal widths the first noted comes first; a path exactly twice as wide as
        // the narrowest held beyond the short list stays in the sweep, one wider goes apart.
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        note_widest(&mut wide, (0.0, 2.0, 0));
        note_widest(&mut wide, (5.0, 7.0, 1));
        assert_eq!(wide, [(0.0, 2.0, 0), (5.0, 7.0, 1)]);
        let narrow = |slot: usize| (0.0, 1.0, slot);
        let mut twice: Vec<Swept> = (0..10).map(narrow).collect();
        twice.push((0.0, 2.0, 10));
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        for &entry in &twice {
            note_widest(&mut wide, entry);
        }
        assert!(same(close_widest(&mut wide), 2.0));
        assert!(wide.is_empty(), "{wide:?}");
        let mut wider = twice.clone();
        wider.push((0.0, 2.5, 11));
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        for &entry in &wider {
            note_widest(&mut wide, entry);
        }
        assert!(same(close_widest(&mut wide), 2.0));
        assert_eq!(wide, [(0.0, 2.5, 11)]);
    }

    #[test]
    fn of_two_hits_at_the_same_time_the_one_of_the_lower_slot_is_earlier_in_either_order() {
        // Card 9-84: the hits of a followed body are no longer looked at in slot order.
        let normal = Vec2::new(1.0, 0.0);
        let (low, high): (Hit<D2>, Hit<D2>) = ((0.5, normal, 1), (0.5, normal, 3));
        assert_eq!(earlier::<D2>(low, high).2, 1);
        assert_eq!(earlier::<D2>(high, low).2, 1);
        assert_eq!(earlier::<D2>((0.25, normal, 3), low).2, 3);
        assert_eq!(earlier::<D2>(low, (0.25, normal, 3)).2, 3);
    }

    #[test]
    fn the_sweep_is_sorted_by_insertion_when_nearly_sorted_and_by_heap_past_the_budget() {
        // Card 9-84: one entry out of place takes one move; a list in reverse takes more than its
        // length and falls back to the heap sort; both end sorted by low end and then by slot.
        let sorted: Vec<Swept> = (0..20_u16)
            .map(|slot| (f32::from(slot / 2) - 5.0, 0.0, usize::from(slot)))
            .collect();
        let mut nearly = sorted.clone();
        nearly.swap(7, 8);
        assert!(!resort(&mut nearly, 1));
        assert_eq!(nearly, sorted);
        let mut reversed: Vec<Swept> = sorted.iter().rev().copied().collect();
        assert!(resort(&mut reversed, 20));
        assert_eq!(reversed, sorted);
        let mut reversed: Vec<Swept> = sorted.iter().rev().copied().collect();
        assert!(!resort(&mut reversed, 190));
        assert_eq!(reversed, sorted);
        // An entry already in place is not moved, even next to an equal one.
        let mut equal: Vec<Swept> = vec![(1.0, 2.0, 5), (1.0, 2.0, 5)];
        assert!(!resort(&mut equal, 0));
    }

    #[test]
    fn the_paths_near_a_span_are_found_at_the_edge_values() {
        // Card 9-84: points (no path is wider than nothing), the two zeros, ends far from the origin
        // and infinite ends, each checked against every other by brute force.
        let cases: [&[Swept]; 4] = [
            &[(5.0, 5.0, 0), (5.0, 5.0, 1), (6.0, 6.0, 2), (4.0, 4.0, 3)],
            &[
                (-0.0, 0.0, 0),
                (0.0, 0.0, 1),
                (-1.0, -0.0, 2),
                (0.0, 1.0, 3),
            ],
            &[
                (1.0e6, 1.0e6 + 0.125, 0),
                (1.0e6 + 0.125, 1.0e6 + 1.0, 1),
                (-1.0e6, 1.0e6, 2),
            ],
            &[
                (f32::NEG_INFINITY, 0.0, 0),
                (0.0, f32::INFINITY, 1),
                (f32::NEG_INFINITY, f32::INFINITY, 2),
                (3.0, 4.0, 3),
            ],
        ];
        for spans in cases {
            assert_near_paths_meet(spans);
        }
    }

    #[test]
    fn the_span_of_a_3d_path_is_along_x_and_of_a_2d_path_the_whole_line() {
        // Card 9-84: 3D sorts the paths along x; 2D keeps the default and so meets every path.
        use crate::d3::{Aabb3, D3};
        use base::math::Vec3;
        let path = Aabb3 {
            min: Vec3::new(1.0, 2.0, 3.0),
            max: Vec3::new(4.0, 5.0, 6.0),
        };
        assert_eq!(D3::span(&path), (1.0, 4.0));
        let flat = Aabb2 {
            min: Vec2::new(1.0, 2.0),
            max: Vec2::new(4.0, 5.0),
        };
        assert_eq!(D2::span(&flat), (f32::NEG_INFINITY, f32::INFINITY));
    }

    /// A 3D path from `low` to `high` along x (and from 0 to 1 across).
    fn path_along_x(low: f32, high: f32) -> crate::d3::Aabb3 {
        use base::math::Vec3;
        crate::d3::Aabb3 {
            min: Vec3::new(low, 0.0, 0.0),
            max: Vec3::new(high, 1.0, 1.0),
        }
    }

    #[test]
    fn a_path_starting_at_infinity_is_left_out_like_an_empty_slot() {
        // Card 9-99: a path whose low end is +inf (a body at infinite x, a step the world refuses)
        // has the key of an empty slot; with an empty slot of a lower number it fell past the live
        // part of the sorted list and an empty slot took its place. It is left out like a path
        // whose end is not a number, in both sweeps.
        use crate::d3::D3;
        let paths = [
            None,
            Some(path_along_x(f32::INFINITY, f32::INFINITY)),
            Some(path_along_x(0.0, 1.0)),
            Some(path_along_x(5.0, f32::INFINITY)),
        ];
        let mut swept = empty_sweep(paths.len());
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        let (live, _) = list_swept::<D3>(&paths, &mut swept, &mut wide);
        let slots: Vec<usize> = swept.iter().take(live).map(|entry| entry.2).collect();
        assert_eq!((live, slots), (2, vec![2, 3]));
        let mut followed = Vec::new();
        let mut followed_wide = Vec::with_capacity(WIDE_PATHS + 1);
        list_followed_swept::<D3>(&paths, &[1, 2, 3], &mut followed, &mut followed_wide);
        let followed_slots: Vec<usize> = followed.iter().map(|entry| entry.2).collect();
        assert_eq!(followed_slots, [2, 3]);
    }

    /// The numbers within three steps of `anchor` and of its negative (the bit patterns below zero
    /// are not numbers and are left out).
    fn near(anchor: f32) -> Vec<f32> {
        (-3..=3)
            .map(|step| f32::from_bits(anchor.to_bits().wrapping_add_signed(step)))
            .flat_map(|value| [value, -value])
            .filter(|value| !value.is_nan())
            .collect()
    }

    #[test]
    fn the_paths_near_a_span_are_found_with_ends_a_step_apart_across_binades_and_subnormals() {
        // Card 9-99: the search starts twice the widest path below the span "whatever the
        // rounding"; checked by brute force with ends one to three steps apart around a power of
        // two (two binades), around the smallest normal number, among the subnormals, around zero
        // and where one step is a metre, for paths of every width and for paths no wider than a few
        // steps (the short list then holds none).
        let anchors = [
            1.0,
            0.5,
            f32::MIN_POSITIVE,
            f32::from_bits(3),
            f32::from_bits(0),
            16_777_216.0,
        ];
        let ends: Vec<f32> = anchors.iter().flat_map(|&anchor| near(anchor)).collect();
        let pairs: Vec<(f32, f32)> = ends
            .iter()
            .flat_map(|&low| ends.iter().map(move |&high| (low, high)))
            .filter(|&(low, high)| high >= low)
            .collect();
        let every: Vec<Swept> = pairs
            .iter()
            .enumerate()
            .map(|(slot, &(low, high))| (low, high, slot))
            .collect();
        let narrow: Vec<Swept> = pairs
            .iter()
            .filter(|&&(low, high)| {
                high - low <= 4.0 * f32::EPSILON * low.abs().max(f32::MIN_POSITIVE)
            })
            .enumerate()
            .map(|(slot, &(low, high))| (low, high, slot))
            .collect();
        assert!(narrow.len() > 300, "{}", narrow.len());
        assert_near_paths_meet(&narrow);
        assert_near_paths_meet(&every);
        // Paths a subnormal below zero that end at 1: their width rounds to 1, so a search that
        // reached back only by the widest from a span at 1 would start at 0 and miss them.
        let mut crossing: Vec<Swept> = (0..12_u16)
            .map(|slot| (-f32::from_bits(1 + u32::from(slot)), 1.0, usize::from(slot)))
            .collect();
        crossing.push((1.0, 1.0, 12));
        assert_near_paths_meet(&crossing);
    }

    #[test]
    fn a_path_without_a_span_counts_as_an_empty_slot_in_both_sweeps() {
        // Card 9-84: a path whose end along the axis is not a number (a step the world then
        // refuses) would sort first and hide every other; it is left out like an empty slot, and
        // the widest counts only the paths kept.
        use crate::d3::D3;
        let paths = [
            Some(path_along_x(10.0, 13.0)),
            Some(path_along_x(f32::NAN, 1.0)),
            None,
            Some(path_along_x(0.0, 1.0)),
            Some(path_along_x(-2.0, f32::NAN)),
        ];
        let mut swept = empty_sweep(paths.len());
        let mut wide = Vec::with_capacity(WIDE_PATHS + 1);
        // Both paths kept are among the widest, so none is left for the sweep (card 9-98).
        assert_eq!(list_swept::<D3>(&paths, &mut swept, &mut wide), (2, 0.0));
        // Both are kept apart, so neither has an end in the sweep.
        let starts: Vec<(f32, usize)> = swept.iter().take(2).map(|e| (e.0, e.2)).collect();
        assert_eq!(starts, [(0.0, 3), (10.0, 0)]);
        assert!(swept.iter().take(2).all(|entry| entry.1.is_nan()));
        assert_eq!(wide, [(10.0, 13.0, 0), (0.0, 1.0, 3)]);
        let mut followed = Vec::new();
        let mut followed_wide = Vec::with_capacity(WIDE_PATHS + 1);
        let widest =
            list_followed_swept::<D3>(&paths, &[4, 3, 1, 0, 2], &mut followed, &mut followed_wide);
        assert!(same(widest, 0.0));
        let followed_starts: Vec<(f32, usize)> = followed.iter().map(|e| (e.0, e.2)).collect();
        assert_eq!(followed_starts, [(0.0, 3), (10.0, 0)]);
        assert_eq!(followed_wide, [(10.0, 13.0, 0), (0.0, 1.0, 3)]);
    }

    // ---- creation and capacity -------------------------------------------------------------

    #[test]
    fn a_world_is_built_with_its_capacity_and_is_empty() {
        let mut world = world(8, Vec2::new(0.0, G));
        assert_eq!(
            (world.capacity(), world.len(), world.is_empty()),
            (8, 0, true)
        );
        create(&mut world, &dynamic(0.0, 0.0));
        assert_eq!((world.len(), world.is_empty()), (1, false));
        let world = self::world(8, Vec2::new(0.0, G));
        assert_eq!(world.gravity(), Vec2::new(0.0, G));
        assert_eq!(world.step_count(), 0);
    }

    #[test]
    fn a_capacity_above_the_maximum_is_refused() {
        let config = WorldConfig::<D2> {
            max_bodies: MAX_BODIES + 1,
            gravity: Vec2::ZERO,
            max_pairs: 256,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 256,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        };
        assert!(matches!(
            World::new(config).err(),
            Some(PhysicsError::CapacityTooLarge { max }) if max == MAX_BODIES
        ));
    }

    #[test]
    fn a_gravity_that_is_not_finite_is_refused() {
        for gravity in [Vec2::new(f32::NAN, 0.0), Vec2::new(0.0, f32::INFINITY)] {
            let config = WorldConfig::<D2> {
                max_bodies: 1,
                gravity,
                max_pairs: 256,
                broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
                max_manifolds: 256,
                max_joints: 0,
                speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
                solver: SolverConfig::DEFAULT,
                sleep: SleepConfig::DEFAULT,
            };
            assert_eq!(World::new(config).err(), Some(PhysicsError::NotFinite));
        }
    }

    #[test]
    fn a_world_of_zero_capacity_refuses_every_body() {
        let mut world = world(0, Vec2::ZERO);
        assert_eq!(
            world.create_body(&dynamic(0.0, 0.0)).err(),
            Some(PhysicsError::CapacityExhausted)
        );
    }

    #[test]
    fn handles_are_issued_in_slot_order_with_generation_zero() {
        assert_eq!(std::mem::size_of::<BodyHandle<D2>>(), 8);
        let mut world = world(3, Vec2::ZERO);
        for expected in 0..3 {
            let handle = create(&mut world, &dynamic(0.0, 0.0));
            assert_eq!((handle.index(), handle.generation()), (expected, 0));
        }
        assert_eq!(world.len(), 3);
    }

    #[test]
    fn creating_past_the_capacity_is_an_error_value_and_changes_nothing() {
        let mut world = world(2, Vec2::ZERO);
        let first = create(&mut world, &dynamic(1.0, 0.0));
        create(&mut world, &dynamic(2.0, 0.0));
        let before = world.state_hash();
        assert_eq!(
            world.create_body(&dynamic(3.0, 0.0)).err(),
            Some(PhysicsError::CapacityExhausted)
        );
        assert_eq!((world.len(), world.state_hash()), (2, before));
        assert!(world.contains(first));
    }

    #[test]
    fn a_refused_description_uses_up_no_slot() {
        let mut world = world(1, Vec2::ZERO);
        let bad = Desc2::new(BodyKind::Dynamic, Vec2::ZERO, circle(-1.0));
        assert_eq!(
            world.create_body(&bad).err(),
            Some(PhysicsError::InvalidShape)
        );
        assert_eq!(world.len(), 0);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        assert_eq!((handle.index(), handle.generation()), (0, 0));
    }

    #[test]
    fn a_description_with_a_value_that_is_not_finite_is_refused() {
        let mut world = world(1, Vec2::ZERO);
        let nan = f32::NAN;
        let mut cases = [dynamic(0.0, 0.0); 6];
        cases[0].position = Vec2::new(nan, 0.0);
        cases[1].linear_velocity = Vec2::new(0.0, f32::INFINITY);
        cases[2].angular_velocity = nan;
        cases[3].rotation = Rot2::from_angle(nan);
        cases[4].linear_damping = nan;
        cases[5].angular_damping = f32::INFINITY;
        for desc in &cases {
            assert_eq!(world.create_body(desc).err(), Some(PhysicsError::NotFinite));
        }
        assert_eq!(world.len(), 0);
    }

    #[test]
    fn negative_damping_and_a_density_of_zero_are_refused() {
        let mut world = world(1, Vec2::ZERO);
        let mut damped = dynamic(0.0, 0.0);
        damped.linear_damping = -0.1;
        let mut spinning = dynamic(0.0, 0.0);
        spinning.angular_damping = -0.1;
        let mut weightless = dynamic(0.0, 0.0);
        weightless.density = 0.0;
        for desc in [damped, spinning, weightless] {
            assert_eq!(
                world.create_body(&desc).err(),
                Some(PhysicsError::InvalidShape)
            );
        }
    }

    #[test]
    fn a_shape_whose_inverse_mass_overflows_is_refused() {
        // A large box of almost no density: the mass is a denormal (inverse mass infinite) while the
        // inertia is large enough for a finite inverse inertia, so only the mass check can refuse it.
        let mut world = world(1, Vec2::ZERO);
        let mut thin = Desc2::new(
            BodyKind::Dynamic,
            Vec2::ZERO,
            Shape2::Box {
                half_extents: Vec2::new(100.0, 100.0),
            },
        );
        thin.density = 5e-44;
        assert_eq!(
            world.create_body(&thin).err(),
            Some(PhysicsError::InvalidShape)
        );
    }

    #[test]
    fn a_shape_whose_mass_and_inertia_underflow_is_refused() {
        // Mass 1e-39 is a denormal: valid, but its inverse is infinite.
        let mut world = world(1, Vec2::ZERO);
        let mut tiny = dynamic(0.0, 0.0);
        tiny.shape = circle(1e-2);
        tiny.density = 1e-36;
        assert_eq!(
            world.create_body(&tiny).err(),
            Some(PhysicsError::InvalidShape)
        );
    }

    #[test]
    fn the_body_reports_what_it_was_created_from() {
        let mut world = world(2, Vec2::ZERO);
        let mut desc = dynamic(1.0, 2.0);
        desc.rotation = Rot2::from_angle(0.5);
        desc.linear_velocity = Vec2::new(3.0, 4.0);
        desc.angular_velocity = 0.25;
        desc.density = 2.0;
        let handle = create(&mut world, &desc);
        let body = state(&world, handle);
        assert_eq!(body.kind(), BodyKind::Dynamic);
        assert_eq!(body.position(), Vec2::new(1.0, 2.0));
        assert_eq!(body.rotation(), Rot2::from_angle(0.5));
        assert_eq!(body.linear_velocity(), Vec2::new(3.0, 4.0));
        assert!(same(body.angular_velocity(), 0.25));
        assert_eq!(body.shape(), circle(0.5));
        let mass = 2.0 * std::f32::consts::PI * 0.25;
        assert!((body.mass() - mass).abs() < 1e-6);
        assert!((body.inverse_mass() * mass - 1.0).abs() < 1e-6);
        let inertia = 0.5 * mass * 0.25;
        assert!((body.inverse_inertia() * inertia - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_static_body_has_infinite_mass_and_ignores_its_velocity() {
        let mut world = world(1, Vec2::new(0.0, G));
        let mut desc = Desc2::new(BodyKind::Static, Vec2::new(1.0, 1.0), circle(1.0));
        desc.linear_velocity = Vec2::new(5.0, 5.0);
        desc.angular_velocity = 2.0;
        let handle = create(&mut world, &desc);
        let body = state(&world, handle);
        assert_eq!(body.kind(), BodyKind::Static);
        assert_eq!(
            (body.mass(), body.inverse_mass(), body.inverse_inertia()),
            (0.0, 0.0, 0.0)
        );
        assert_eq!(
            (body.linear_velocity(), body.angular_velocity()),
            (Vec2::ZERO, 0.0)
        );
    }

    #[test]
    fn a_static_body_with_an_invalid_shape_is_refused() {
        let mut world = world(1, Vec2::ZERO);
        let bad = Desc2::new(BodyKind::Static, Vec2::ZERO, circle(0.0));
        assert_eq!(
            world.create_body(&bad).err(),
            Some(PhysicsError::InvalidShape)
        );
    }

    fn cloned<T: Clone>(value: &T) -> T {
        value.clone()
    }

    #[test]
    fn descriptions_configs_and_bodies_are_plain_copyable_values() {
        let desc = dynamic(1.0, 2.0);
        let config = WorldConfig::<D2> {
            max_bodies: 3,
            gravity: Vec2::new(0.0, G),
            max_pairs: 256,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 256,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        };
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &cloned(&desc));
        let body = state(&world, handle);
        let copy = cloned(&body);
        assert_eq!(copy.position(), body.position());
        assert_eq!(cloned(&config).max_bodies, 3);
        let Ok(properties) = D2::mass_properties(&circle(1.0), 1.0) else {
            panic!("a unit circle has mass properties");
        };
        assert!(same(cloned(&properties).mass, properties.mass));
    }

    // ---- destruction, stale handles, slot reuse --------------------------------------------

    #[test]
    fn a_destroyed_body_is_gone_and_its_handle_is_stale() {
        let mut world = world(2, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        assert_eq!(world.destroy_body(handle), Ok(()));
        assert_eq!((world.len(), world.contains(handle)), (0, false));
        assert!(stale(world.body(handle)));
        assert!(stale(world.destroy_body(handle)));
        assert!(stale(world.set_linear_velocity(handle, Vec2::ZERO)));
        assert!(stale(world.set_angular_velocity(handle, 0.0)));
        assert!(stale(world.apply_force(handle, Vec2::ZERO)));
        assert!(stale(world.apply_torque(handle, 0.0)));
    }

    #[test]
    fn a_reused_slot_gets_the_next_generation_and_the_old_handle_stays_stale() {
        let mut world = world(1, Vec2::ZERO);
        let old = create(&mut world, &dynamic(1.0, 0.0));
        assert_eq!(world.destroy_body(old), Ok(()));
        let new = create(&mut world, &dynamic(2.0, 0.0));
        assert_eq!((new.index(), new.generation()), (0, 1));
        assert!(stale(world.body(old)));
        assert_eq!(state(&world, new).position(), Vec2::new(2.0, 0.0));
        assert!(!world.contains(old));
        assert!(world.contains(new));
    }

    #[test]
    fn a_forged_handle_is_stale_not_a_panic() {
        let mut world = world(2, Vec2::ZERO);
        let live = create(&mut world, &dynamic(0.0, 0.0));
        let far = Handle::from_raw(1_000_000, 0);
        let wrong_generation = Handle::from_raw(live.index(), live.generation() + 1);
        let never_used = Handle::from_raw(1, 0);
        for handle in [far, wrong_generation, never_used] {
            assert!(stale(world.body(handle)));
            assert!(stale(world.destroy_body(handle)));
        }
        assert!(world.contains(live));
    }

    #[test]
    fn the_free_slot_destroyed_last_is_reused_first() {
        let mut world = world(3, Vec2::ZERO);
        let handles: Vec<_> = (0..3_u8)
            .map(|i| create(&mut world, &dynamic(f32::from(i), 0.0)))
            .collect();
        assert_eq!(world.destroy_body(handles[0]), Ok(()));
        assert_eq!(world.destroy_body(handles[2]), Ok(()));
        assert_eq!(create(&mut world, &dynamic(9.0, 0.0)).index(), 2);
        assert_eq!(create(&mut world, &dynamic(9.0, 0.0)).index(), 0);
    }

    #[test]
    fn iteration_is_in_slot_order_and_skips_destroyed_bodies() {
        let mut world = world(4, Vec2::ZERO);
        let handles: Vec<_> = (0..4_u8)
            .map(|i| create(&mut world, &dynamic(f32::from(i), 0.0)))
            .collect();
        assert_eq!(world.destroy_body(handles[1]), Ok(()));
        let seen: Vec<(u32, f32)> = world
            .iter()
            .map(|(handle, body)| (handle.index(), body.position().x))
            .collect();
        assert_eq!(seen, vec![(0, 0.0), (2, 2.0), (3, 3.0)]);
    }

    // ---- motion setters ---------------------------------------------------------------------

    #[test]
    fn velocities_can_be_set_on_a_dynamic_body() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        assert_eq!(
            world.set_linear_velocity(handle, Vec2::new(1.0, 2.0)),
            Ok(())
        );
        assert_eq!(world.set_angular_velocity(handle, 3.0), Ok(()));
        let body = state(&world, handle);
        assert_eq!(
            (body.linear_velocity(), body.angular_velocity()),
            (Vec2::new(1.0, 2.0), 3.0)
        );
    }

    #[test]
    fn a_static_body_takes_no_motion() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(
            &mut world,
            &Desc2::new(BodyKind::Static, Vec2::ZERO, circle(1.0)),
        );
        let before = world.state_hash();
        let one = Vec2::new(1.0, 1.0);
        assert_eq!(
            world.set_linear_velocity(handle, one),
            Err(PhysicsError::StaticBody)
        );
        assert_eq!(
            world.set_angular_velocity(handle, 1.0),
            Err(PhysicsError::StaticBody)
        );
        assert_eq!(
            world.apply_force(handle, one),
            Err(PhysicsError::StaticBody)
        );
        assert_eq!(
            world.apply_torque(handle, 1.0),
            Err(PhysicsError::StaticBody)
        );
        assert_eq!(world.state_hash(), before);
    }

    #[test]
    fn values_that_are_not_finite_are_refused_and_change_nothing() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        let before = world.state_hash();
        let bad = Vec2::new(f32::NAN, 0.0);
        assert_eq!(
            world.set_linear_velocity(handle, bad),
            Err(PhysicsError::NotFinite)
        );
        assert_eq!(
            world.set_angular_velocity(handle, f32::NAN),
            Err(PhysicsError::NotFinite)
        );
        assert_eq!(world.apply_force(handle, bad), Err(PhysicsError::NotFinite));
        assert_eq!(
            world.apply_torque(handle, f32::INFINITY),
            Err(PhysicsError::NotFinite)
        );
        assert_eq!(world.state_hash(), before);
    }

    // ---- the step ---------------------------------------------------------------------------

    #[test]
    fn a_time_step_that_is_not_finite_and_above_zero_is_refused_and_changes_nothing() {
        let mut world = world(1, Vec2::new(0.0, G));
        create(&mut world, &dynamic(0.0, 0.0));
        let before = world.state_hash();
        for dt in [0.0, -DT, f32::NAN, f32::INFINITY] {
            assert_eq!(
                world.step(dt),
                Err(PhysicsError::InvalidTimeStep),
                "dt {dt}"
            );
        }
        assert_eq!((world.state_hash(), world.step_count()), (before, 0));
    }

    #[test]
    fn free_fall_follows_the_semi_implicit_euler_closed_form() {
        // v_n = n g dt, y_n = y_0 + g dt^2 n (n + 1) / 2.
        let mut world = world(1, Vec2::new(0.0, G));
        let handle = create(&mut world, &dynamic(0.0, 100.0));
        let steps = 120_u16;
        step_n(&mut world, u32::from(steps));
        let n = f32::from(steps);
        let body = state(&world, handle);
        let velocity = n * G * DT;
        let height = 100.0 + G * DT * DT * n * (n + 1.0) / 2.0;
        assert!((body.linear_velocity().y - velocity).abs() < 1e-3 * velocity.abs());
        assert!((body.position().y - height).abs() < 1e-4 * 100.0);
        assert!(same(body.linear_velocity().x, 0.0));
        assert!(same(body.position().x, 0.0));
        assert_eq!(world.step_count(), 120);
    }

    #[test]
    fn free_fall_stays_within_the_documented_error_of_the_continuous_solution() {
        // The scheme differs from y_0 + g t^2 / 2 by g t dt / 2 (first order in dt).
        for steps in [1_u16, 10, 60, 600] {
            let mut world = world(1, Vec2::new(0.0, G));
            let handle = create(&mut world, &dynamic(0.0, 0.0));
            step_n(&mut world, u32::from(steps));
            let time = f32::from(steps) * DT;
            let exact = 0.5 * G * time * time;
            let bound = 0.5 * G.abs() * time * DT;
            let error = (state(&world, handle).position().y - exact).abs();
            assert!(
                error <= bound * 1.01 + 1e-3,
                "t {time}: error {error} bound {bound}"
            );
        }
    }

    #[test]
    fn gravity_does_not_depend_on_mass() {
        let mut world = world(2, Vec2::new(0.0, G));
        let light = create(&mut world, &dynamic(0.0, 0.0));
        let mut heavy_desc = dynamic(1.0, 0.0);
        heavy_desc.density = 1000.0;
        let heavy = create(&mut world, &heavy_desc);
        step_n(&mut world, 30);
        assert_eq!(
            state(&world, light).position().y.to_bits(),
            state(&world, heavy).position().y.to_bits()
        );
    }

    #[test]
    fn a_static_body_does_not_fall() {
        let mut world = world(1, Vec2::new(0.0, G));
        let handle = create(
            &mut world,
            &Desc2::new(BodyKind::Static, Vec2::new(1.0, 2.0), circle(1.0)),
        );
        let before = world.state_hash();
        step_n(&mut world, 10);
        assert_eq!(state(&world, handle).position(), Vec2::new(1.0, 2.0));
        assert_eq!(world.state_hash(), before);
    }

    #[test]
    fn momentum_is_conserved_without_forces() {
        let mut world = world(2, Vec2::ZERO);
        let mut a = dynamic(0.0, 0.0);
        a.linear_velocity = Vec2::new(3.0, -1.0);
        a.density = 2.0;
        let mut b = dynamic(5.0, 0.0);
        b.linear_velocity = Vec2::new(-1.0, 0.5);
        let (ha, hb) = (create(&mut world, &a), create(&mut world, &b));
        let momentum = |world: &World2| {
            let (pa, pb) = (state(world, ha), state(world, hb));
            pa.linear_velocity() * pa.mass() + pb.linear_velocity() * pb.mass()
        };
        let before = momentum(&world);
        step_n(&mut world, 1000);
        let after = momentum(&world);
        assert_eq!(
            (before.x.to_bits(), before.y.to_bits()),
            (after.x.to_bits(), after.y.to_bits())
        );
        let body = state(&world, ha);
        assert_eq!(body.linear_velocity(), Vec2::new(3.0, -1.0));
        let expected = 3.0 * DT * 1000.0;
        assert!(
            (body.position().x - expected).abs() < 1e-2,
            "x {}",
            body.position().x
        );
    }

    #[test]
    fn a_force_acts_for_one_step_only_and_changes_momentum_by_force_times_time() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        let mass = state(&world, handle).mass();
        assert_eq!(world.apply_force(handle, Vec2::new(10.0, 0.0)), Ok(()));
        assert_eq!(world.apply_force(handle, Vec2::new(2.0, 0.0)), Ok(()));
        step_n(&mut world, 1);
        let velocity = state(&world, handle).linear_velocity().x;
        assert!(
            (velocity * mass - 12.0 * DT).abs() < 1e-5,
            "p {}",
            velocity * mass
        );
        step_n(&mut world, 5);
        assert!(same(state(&world, handle).linear_velocity().x, velocity));
    }

    #[test]
    fn a_torque_acts_for_one_step_only_and_spins_by_torque_over_inertia() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        let inv_inertia = state(&world, handle).inverse_inertia();
        assert_eq!(world.apply_torque(handle, 4.0), Ok(()));
        step_n(&mut world, 1);
        let spin = state(&world, handle).angular_velocity();
        assert!((spin - inv_inertia * 4.0 * DT).abs() < 1e-6);
        step_n(&mut world, 5);
        assert!(same(state(&world, handle).angular_velocity(), spin));
    }

    #[test]
    fn damping_scales_the_velocity_by_one_over_one_plus_dt_times_damping() {
        let mut world = world(1, Vec2::ZERO);
        let mut desc = dynamic(0.0, 0.0);
        desc.linear_velocity = Vec2::new(10.0, 0.0);
        desc.angular_velocity = 4.0;
        desc.linear_damping = 2.0;
        desc.angular_damping = 5.0;
        let handle = create(&mut world, &desc);
        step_n(&mut world, 1);
        let body = state(&world, handle);
        let linear = 10.0 / (1.0 + DT * 2.0);
        let angular = 4.0 / (1.0 + DT * 5.0);
        assert!((body.linear_velocity().x - linear).abs() < 1e-5);
        assert!((body.angular_velocity() - angular).abs() < 1e-5);
    }

    #[test]
    fn a_spinning_body_keeps_its_rotation_pair_normalised_and_turns_at_the_expected_rate() {
        let mut world = world(1, Vec2::ZERO);
        let mut desc = dynamic(0.0, 0.0);
        desc.angular_velocity = 3.0;
        let handle = create(&mut world, &desc);
        step_n(&mut world, 10_000);
        let (rot_cos, rot_sin) = state(&world, handle).rotation().direction();
        let length = rot_cos * rot_cos + rot_sin * rot_sin;
        assert!((length - 1.0).abs() < 1e-6, "length^2 {length}");
        // Each step multiplies by (1 + i w dt) and normalises; the same in f64, with no trig.
        let delta = f64::from(3.0_f32 * DT);
        let (mut cos, mut sin) = (1.0_f64, 0.0_f64);
        for _ in 0..10_000 {
            let (c, s) = (cos - sin * delta, sin + cos * delta);
            let length = (c * c + s * s).sqrt();
            (cos, sin) = (c / length, s / length);
        }
        assert!((f64::from(rot_cos) - cos).abs() < 1e-3);
        assert!((f64::from(rot_sin) - sin).abs() < 1e-3);
    }

    #[test]
    fn a_step_that_would_overflow_is_refused_and_changes_nothing() {
        let mut world = world(2, Vec2::ZERO);
        let calm = create(&mut world, &dynamic(0.0, 0.0));
        let fast = create(&mut world, &dynamic(1.0, 0.0));
        // A torque so large that the spin it gives overflows (a speed that high cannot be set any
        // more since card 8-36). The refused step drops it and changes nothing else.
        let before = world.state_hash();
        assert_eq!(world.apply_torque(fast, f32::MAX), Ok(()));
        assert_eq!(world.step(DT), Err(PhysicsError::NotFinite));
        assert_eq!(world.state_hash(), before);
        assert_eq!(world.step_count(), 0);
        assert!(same(state(&world, calm).position().y, 0.0));
        assert!(world.set_angular_velocity(fast, 1.0).is_ok());
        assert_eq!(world.step(DT), Ok(()));
        // A position that a step of an enormous (but finite) length carries past the largest float.
        let mut huge = dynamic(f32::MAX, 0.0);
        huge.linear_velocity = Vec2::new(MAX_GIVEN_SPEED, 0.0);
        let mut world = self::world(1, Vec2::ZERO);
        create(&mut world, &huge);
        assert_eq!(world.step(1.0e35), Err(PhysicsError::NotFinite));
    }

    #[test]
    fn forces_and_torques_whose_sum_overflows_are_refused() {
        let mut world = world(1, Vec2::ZERO);
        let handle = create(&mut world, &dynamic(0.0, 0.0));
        assert_eq!(world.apply_force(handle, Vec2::new(f32::MAX, 0.0)), Ok(()));
        let before = world.state_hash();
        assert_eq!(
            world.apply_force(handle, Vec2::new(f32::MAX, 0.0)),
            Err(PhysicsError::NotFinite)
        );
        assert_eq!(world.state_hash(), before);
        assert_eq!(world.apply_torque(handle, f32::MAX), Ok(()));
        let before = world.state_hash();
        assert_eq!(
            world.apply_torque(handle, f32::MAX),
            Err(PhysicsError::NotFinite)
        );
        assert_eq!(world.state_hash(), before);
    }

    // ---- the state hash ---------------------------------------------------------------------

    /// A small scene built the same way every time.
    fn scene() -> World2 {
        let mut world = world(8, Vec2::new(0.0, G));
        create(
            &mut world,
            &Desc2::new(
                BodyKind::Static,
                Vec2::ZERO,
                Shape2::Box {
                    half_extents: Vec2::new(10.0, 0.5),
                },
            ),
        );
        for i in 0..5_u8 {
            let mut desc = dynamic(f32::from(i), 3.0 + f32::from(i));
            desc.angular_velocity = 0.5 * f32::from(i);
            desc.linear_velocity = Vec2::new(1.0, 0.0);
            create(&mut world, &desc);
        }
        world
    }

    #[test]
    fn the_same_inputs_give_the_same_hash_after_every_step() {
        let (mut first, mut second) = (scene(), scene());
        assert_eq!(first.state_hash(), second.state_hash());
        for _ in 0..200 {
            assert_eq!(first.step(DT), Ok(()));
            assert_eq!(second.step(DT), Ok(()));
            assert_eq!(first.state_hash(), second.state_hash());
        }
    }

    #[test]
    fn stepping_changes_the_hash_and_the_hash_is_stable_between_calls() {
        let mut world = scene();
        let before = world.state_hash();
        assert_eq!(before, world.state_hash());
        step_n(&mut world, 1);
        assert_ne!(world.state_hash(), before);
    }

    #[test]
    fn changing_one_field_of_one_body_changes_the_hash() {
        let baseline = {
            let mut world = world(2, Vec2::ZERO);
            create(&mut world, &dynamic(0.0, 0.0));
            world.state_hash()
        };
        let mut variants: Vec<Desc2> = Vec::new();
        let mut push = |change: &dyn Fn(&mut Desc2)| {
            let mut desc = dynamic(0.0, 0.0);
            change(&mut desc);
            variants.push(desc);
        };
        push(&|d| d.kind = BodyKind::Static);
        push(&|d| d.position = Vec2::new(f32::from_bits(0.0_f32.to_bits() | 1), 0.0));
        push(&|d| d.position = Vec2::new(0.0, 1e-30));
        push(&|d| d.rotation = Rot2::from_angle(1e-3));
        push(&|d| d.linear_velocity = Vec2::new(1e-30, 0.0));
        push(&|d| d.linear_velocity = Vec2::new(0.0, 1e-30));
        push(&|d| d.angular_velocity = 1e-30);
        push(&|d| d.shape = circle(0.25));
        push(&|d| {
            d.shape = Shape2::Box {
                half_extents: Vec2::new(0.5, 0.5),
            }
        });
        push(&|d| d.density = 2.0);
        push(&|d| d.linear_damping = 0.1);
        push(&|d| d.angular_damping = 0.1);
        for (i, desc) in variants.iter().enumerate() {
            let mut world = world(2, Vec2::ZERO);
            create(&mut world, desc);
            assert_ne!(world.state_hash(), baseline, "variant {i}");
        }
    }

    #[test]
    fn pending_force_and_torque_and_the_world_settings_are_part_of_the_hash() {
        let build = |capacity: u32, gravity: Vec2| {
            let mut world = world(capacity, gravity);
            let handle = create(&mut world, &dynamic(0.0, 0.0));
            (world, handle)
        };
        let (base_world, _) = build(2, Vec2::ZERO);
        let baseline = base_world.state_hash();
        let (mut forced, handle) = build(2, Vec2::ZERO);
        assert_eq!(forced.apply_force(handle, Vec2::new(0.0, 1e-30)), Ok(()));
        assert_ne!(forced.state_hash(), baseline);
        let (mut torqued, handle) = build(2, Vec2::ZERO);
        assert_eq!(torqued.apply_torque(handle, 1e-30), Ok(()));
        assert_ne!(torqued.state_hash(), baseline);
        assert_ne!(build(3, Vec2::ZERO).0.state_hash(), baseline);
        assert_ne!(build(2, Vec2::new(0.0, 1e-30)).0.state_hash(), baseline);
    }

    #[test]
    fn the_handle_and_the_set_of_live_bodies_are_part_of_the_hash() {
        let mut world = world(2, Vec2::ZERO);
        let first = create(&mut world, &dynamic(0.0, 0.0));
        let with_one = world.state_hash();
        let second = create(&mut world, &dynamic(1.0, 0.0));
        let with_two = world.state_hash();
        assert_ne!(with_one, with_two);
        assert_eq!(world.destroy_body(second), Ok(()));
        assert_eq!(world.state_hash(), with_one);
        // The same body in the same slot with a newer generation is a different state.
        assert_eq!(world.destroy_body(first), Ok(()));
        create(&mut world, &dynamic(0.0, 0.0));
        assert_ne!(world.state_hash(), with_one);
    }

    #[test]
    fn two_bodies_swapped_in_slot_order_hash_differently() {
        let build = |a: f32, b: f32| {
            let mut world = world(2, Vec2::ZERO);
            create(&mut world, &dynamic(a, 0.0));
            create(&mut world, &dynamic(b, 0.0));
            world.state_hash()
        };
        assert_ne!(build(1.0, 2.0), build(2.0, 1.0));
    }

    // ---- broadphase and pairs ---------------------------------------------------------------

    fn broadphase_world(max_bodies: u32, max_pairs: u32, margin: f32) -> World2 {
        match World::new(WorldConfig {
            max_bodies,
            gravity: Vec2::ZERO,
            max_pairs,
            broadphase_margin: margin,
            max_manifolds: 256,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        }) {
            Ok(world) => world,
            Err(error) => panic!("world must build: {error}"),
        }
    }

    fn lone_body(kind: BodyKind) -> Body<D2> {
        match Body::from_desc(&Desc2::new(kind, Vec2::ZERO, circle(0.5))) {
            Ok(body) => body,
            Err(error) => panic!("body must build: {error}"),
        }
    }

    #[test]
    fn the_parting_push_counts_the_spin_at_the_point_in_the_closing_speed_and_the_turn_in_the_mass()
    {
        // Card 9-70. 2D has no `along`, so the closing speed here is the spin's alone: 3 - 1.
        let (first, second) = (lone_body(BodyKind::Dynamic), lone_body(BodyKind::Dynamic));
        let a = Lever::<D2> {
            turn: 2.0,
            reach: 0.5,
            spin_speed: 3.0,
        };
        let b = Lever::<D2> {
            turn: -1.0,
            reach: 0.25,
            spin_speed: 1.0,
        };
        let normal = Vec2::new(1.0, 0.0);
        let side = |body, lever| Side {
            body,
            inverse_mass: Body::inverse_mass(body),
            lever,
        };
        let push = parting_push(
            &side(&first, Some(a)),
            &side(&second, Some(b)),
            normal,
            100.0,
        );
        let mass = first.inverse_mass() + second.inverse_mass() + 0.75;
        assert_eq!(push, Some(2.0 / mass));
        assert_eq!(
            parting_push(&side(&first, None), &side(&second, None), normal, 100.0),
            None
        );
    }

    #[test]
    fn a_shove_turns_a_body_that_can_move_by_its_lever_and_leaves_a_static_one_as_it_was() {
        let lever = Lever::<D2> {
            turn: 2.0,
            reach: 0.5,
            spin_speed: 3.0,
        };
        let normal = Vec2::new(0.0, 1.0);
        let mut body = lone_body(BodyKind::Dynamic);
        shove(&mut body, normal, -0.5, Some(lever));
        assert!((body.angular_velocity() + 1.0).abs() <= f32::EPSILON);
        assert_eq!(
            body.linear_velocity(),
            normal * (-0.5 * body.inverse_mass())
        );
        let mut wall = lone_body(BodyKind::Static);
        shove(&mut wall, normal, -0.5, Some(lever));
        assert!(wall.angular_velocity().abs() <= 0.0);
        assert_eq!(wall.linear_velocity(), Vec2::ZERO);
    }

    fn body_at(world: &mut World2, kind: BodyKind, x: f32, radius: f32) -> BodyHandle<D2> {
        create(world, &Desc2::new(kind, Vec2::new(x, 0.0), circle(radius)))
    }

    /// The pair list as slot-index pairs.
    fn pair_indices(world: &World2) -> Vec<(u32, u32)> {
        world
            .pairs()
            .as_slice()
            .iter()
            .map(|pair| (pair.first.index(), pair.second.index()))
            .collect()
    }

    fn found(world: &mut World2) -> Vec<(u32, u32)> {
        world.find_pairs();
        pair_indices(world)
    }

    #[test]
    fn the_pair_list_of_a_world_has_room_for_the_counting_sort_of_every_slot() {
        let world = broadphase_world(37, 16, 0.1);
        assert_eq!(world.pairs().reserved_slots(), 37);
    }

    #[test]
    fn a_world_with_the_ground_in_a_low_slot_and_bodies_above_it_finds_the_sorted_list() {
        let mut world = broadphase_world(8, 64, 0.1);
        let ground = body_at(&mut world, BodyKind::Static, 0.0, 50.0);
        let boxes: Vec<_> = [0.0, 1.0, 2.0, 3.0, 4.0]
            .into_iter()
            .map(|x| body_at(&mut world, BodyKind::Dynamic, x, 0.6))
            .collect();
        let (low, high) = (ground.index(), boxes.last().map_or(0, |b| b.index()));
        let list = found(&mut world);
        assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(list.contains(&(low, high)));
        assert!(world.pairs().is_complete());
    }

    #[test]
    fn a_manifold_capacity_above_the_maximum_or_a_bad_speculative_margin_refuses_the_world() {
        let config = |max_manifolds, speculative_margin| WorldConfig::<D2> {
            max_bodies: 4,
            gravity: Vec2::ZERO,
            max_pairs: 4,
            broadphase_margin: 0.1,
            max_manifolds,
            max_joints: 0,
            speculative_margin,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        };
        assert_eq!(
            World::new(config(MAX_PAIRS + 1, 0.02)).err(),
            Some(PhysicsError::ManifoldCapacityTooLarge { max: MAX_PAIRS })
        );
        for margin in [-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                World::new(config(4, margin)).err(),
                Some(PhysicsError::InvalidMargin)
            );
        }
        assert!(World::new(config(MAX_PAIRS, 0.0)).is_ok());
        let world = World::new(config(7, DEFAULT_SPECULATIVE_MARGIN));
        assert_eq!(world.map(|w| w.manifolds().capacity()).ok(), Some(7));
    }

    #[test]
    fn a_step_makes_the_manifolds_of_the_pairs_and_collide_makes_them_again() {
        let mut world = world(4, Vec2::ZERO);
        let first = create(&mut world, &dynamic(0.0, 0.0));
        let second = create(&mut world, &dynamic(0.9, 0.0));
        create(&mut world, &dynamic(5.0, 0.0));
        assert!(world.manifolds().is_empty());
        step_n(&mut world, 1);
        let [entry] = world.manifolds().as_slice() else {
            panic!("one manifold expected");
        };
        assert_eq!((entry.first, entry.second), (first, second));
        let before = world.manifolds().hash();
        world.collide();
        assert_eq!(
            (world.manifolds().len(), world.manifolds().hash()),
            (1, before)
        );
        // Moving a body far away and finding the pairs again leaves nothing to collide.
        assert!(world.contains(second));
        assert_eq!(world.destroy_body(second), Ok(()));
        world.collide();
        assert!(world.manifolds().is_empty());
    }

    #[test]
    fn a_pair_capacity_above_the_maximum_or_a_bad_margin_refuses_the_world() {
        let config = |max_pairs, broadphase_margin| WorldConfig::<D2> {
            max_bodies: 4,
            gravity: Vec2::ZERO,
            max_pairs,
            broadphase_margin,
            max_manifolds: 256,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig::DEFAULT,
            sleep: SleepConfig::DEFAULT,
        };
        assert_eq!(
            World::new(config(MAX_PAIRS + 1, 0.1)).err(),
            Some(PhysicsError::PairCapacityTooLarge { max: MAX_PAIRS })
        );
        for margin in [-1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(
                World::new(config(4, margin)).err(),
                Some(PhysicsError::InvalidMargin)
            );
        }
        assert!(World::new(config(MAX_PAIRS, 0.0)).is_ok());
    }

    #[test]
    fn a_new_world_has_an_empty_complete_pair_list_of_the_configured_capacity() {
        let world = broadphase_world(4, 7, 0.1);
        assert_eq!(world.pairs().capacity(), 7);
        assert!(world.pairs().is_empty() && world.pairs().is_complete());
    }

    #[test]
    fn the_broadphase_box_of_a_dynamic_body_is_grown_by_the_margin_and_a_static_one_is_not() {
        let mut world = broadphase_world(4, 4, 0.5);
        let moving = body_at(&mut world, BodyKind::Dynamic, 2.0, 1.0);
        let fixed = body_at(&mut world, BodyKind::Static, 2.0, 1.0);
        let aabb =
            |x0: f32, y0: f32, x1: f32, y1: f32| Aabb2::new(Vec2::new(x0, y0), Vec2::new(x1, y1));
        assert_eq!(
            world.broadphase_bounds(moving),
            Ok(aabb(0.5, -1.5, 3.5, 1.5))
        );
        assert_eq!(
            world.broadphase_bounds(fixed),
            Ok(aabb(1.0, -1.0, 3.0, 1.0))
        );
        assert_eq!(world.destroy_body(moving), Ok(()));
        assert_eq!(
            world.broadphase_bounds(moving),
            Err(PhysicsError::StaleHandle)
        );
    }

    #[test]
    fn pairs_appear_only_after_find_pairs_or_a_step() {
        let mut world = broadphase_world(4, 4, 0.0);
        body_at(&mut world, BodyKind::Dynamic, 0.0, 1.0);
        body_at(&mut world, BodyKind::Dynamic, 1.0, 1.0);
        assert!(world.pairs().is_empty());
        assert_eq!(found(&mut world), vec![(0, 1)]);
        assert_eq!(world.step(DT), Ok(()));
        assert_eq!(pair_indices(&world), vec![(0, 1)]);
    }

    #[test]
    fn boxes_that_touch_exactly_pair_and_boxes_with_a_gap_do_not() {
        let mut world = broadphase_world(4, 4, 0.0);
        body_at(&mut world, BodyKind::Dynamic, 0.0, 0.5);
        body_at(&mut world, BodyKind::Dynamic, 1.0, 0.5); // touches the first at x = 0.5
        body_at(&mut world, BodyKind::Dynamic, 2.25, 0.5); // gap of 0.25 to the second
        assert_eq!(found(&mut world), vec![(0, 1)]);
    }

    #[test]
    fn a_margin_that_overflows_a_box_refuses_the_body_or_the_step_and_changes_nothing() {
        let mut world = broadphase_world(2, 4, f32::MAX);
        let far = BodyDesc::new(
            BodyKind::Dynamic,
            Vec2::new(3.0e38, 0.0),
            Shape2::Circle { radius: 1.0 },
        );
        assert_eq!(world.create_body(&far).err(), Some(PhysicsError::NotFinite));
        assert!(world.is_empty());
        let mut runner = BodyDesc::new(
            BodyKind::Dynamic,
            Vec2::ZERO,
            Shape2::Circle { radius: 1.0 },
        );
        runner.linear_velocity = Vec2::new(MAX_GIVEN_SPEED, 0.0);
        assert!(world.create_body(&runner).is_ok());
        let (hash, tree, steps) = (
            world.state_hash(),
            world.broadphase_hash(),
            world.step_count(),
        );
        // A step of 6e34 s carries it 3e38 m, past the box the margin allows.
        assert_eq!(world.step(6.0e34), Err(PhysicsError::NotFinite));
        assert_eq!(
            (
                world.state_hash(),
                world.broadphase_hash(),
                world.step_count()
            ),
            (hash, tree, steps)
        );
        // The slot was not used up by the refused body: the next one still gets generation 0.
        let again = world.create_body(&BodyDesc::new(
            BodyKind::Static,
            Vec2::ZERO,
            Shape2::Circle { radius: 1.0 },
        ));
        assert_eq!(again.map(base::pool::Handle::generation), Ok(0));
    }

    #[test]
    fn the_margin_makes_pairs_of_bodies_that_do_not_touch_yet() {
        let mut world = broadphase_world(4, 4, 0.5);
        body_at(&mut world, BodyKind::Dynamic, 0.0, 0.5);
        body_at(&mut world, BodyKind::Dynamic, 1.5, 0.5); // a gap of 0.5, but the grown boxes overlap
        body_at(&mut world, BodyKind::Dynamic, 4.0, 0.5); // a gap of 1.5 to the second, boxes apart
        assert_eq!(found(&mut world), vec![(0, 1)]);
    }

    #[test]
    fn two_static_bodies_never_pair_and_a_static_and_a_dynamic_body_do() {
        let mut world = broadphase_world(8, 8, 0.0);
        body_at(&mut world, BodyKind::Static, 0.0, 1.0); // slot 0
        body_at(&mut world, BodyKind::Static, 1.0, 1.0); // slot 1
        body_at(&mut world, BodyKind::Dynamic, 0.5, 1.0); // slot 2
        assert_eq!(found(&mut world), vec![(0, 2), (1, 2)]);
    }

    #[test]
    fn every_dynamic_pair_is_listed_once_with_the_lower_slot_first() {
        let mut world = broadphase_world(8, 8, 0.0);
        for _ in 0..4 {
            body_at(&mut world, BodyKind::Dynamic, 0.0, 1.0);
        }
        assert_eq!(
            found(&mut world),
            vec![(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]
        );
        for pair in world.pairs().as_slice() {
            assert!(pair.first.index() < pair.second.index());
        }
    }

    #[test]
    fn a_step_updates_the_pairs_of_bodies_that_moved() {
        let mut world = broadphase_world(4, 4, 0.0);
        let runner = body_at(&mut world, BodyKind::Dynamic, 0.0, 0.5);
        // Above the runner's path, with the boxes overlapping but not the circles: the solver
        // leaves the runner alone.
        create(
            &mut world,
            &Desc2::new(BodyKind::Dynamic, Vec2::new(5.0, 0.9), circle(0.5)),
        );
        assert_eq!(
            world.set_linear_velocity(runner, Vec2::new(4.0, 0.0)),
            Ok(())
        );
        assert_eq!(world.step(1.0), Ok(()));
        // x = 4: the runner's box reaches 4.5, where the other one starts.
        assert_eq!(pair_indices(&world), vec![(0, 1)]);
        assert_eq!(world.step(1.0), Ok(()));
        // x = 8: the runner has passed.
        assert!(pair_indices(&world).is_empty());
    }

    #[test]
    fn destroying_a_body_removes_its_pairs_at_the_next_find_and_its_slot_pairs_again_when_reused() {
        let mut world = broadphase_world(4, 4, 0.0);
        body_at(&mut world, BodyKind::Dynamic, 0.0, 1.0);
        let middle = body_at(&mut world, BodyKind::Dynamic, 1.0, 1.0);
        assert_eq!(found(&mut world), vec![(0, 1)]);
        assert_eq!(world.destroy_body(middle), Ok(()));
        assert_eq!(
            pair_indices(&world),
            vec![(0, 1)],
            "stale until the next find"
        );
        assert!(found(&mut world).is_empty());
        let again = body_at(&mut world, BodyKind::Dynamic, 1.0, 1.0);
        assert_eq!((again.index(), again.generation()), (1, 1));
        assert_eq!(found(&mut world), vec![(0, 1)]);
        assert_eq!(world.pairs().as_slice()[0].second, again);
    }

    #[test]
    fn a_full_pair_list_counts_the_pairs_it_could_not_take_and_the_step_still_succeeds() {
        let mut world = broadphase_world(8, 2, 0.0);
        for _ in 0..4 {
            body_at(&mut world, BodyKind::Dynamic, 0.0, 1.0);
        }
        assert_eq!(world.step(DT), Ok(()));
        let pairs = world.pairs();
        assert_eq!(
            (pairs.len(), pairs.missing(), pairs.is_complete()),
            (2, 4, false)
        );
        let mut roomy = broadphase_world(8, 6, 0.0);
        for _ in 0..4 {
            body_at(&mut roomy, BodyKind::Dynamic, 0.0, 1.0);
        }
        roomy.find_pairs();
        assert!(roomy.pairs().is_complete());
        assert_eq!(roomy.pairs().len(), 6);
    }

    /// A world of five bodies that move up at different speeds.
    fn moving_world() -> World2 {
        let mut world = broadphase_world(8, 8, 0.1);
        for i in 0..5_u8 {
            moving_body(&mut world, i);
        }
        world
    }

    /// A dynamic body at x = 0.8 i that moves up with speed i.
    fn moving_body(world: &mut World2, i: u8) {
        let body = body_at(world, BodyKind::Dynamic, f32::from(i) * 0.8, 0.5);
        assert_eq!(
            world.set_linear_velocity(body, Vec2::new(0.0, f32::from(i))),
            Ok(())
        );
    }

    #[test]
    fn the_broadphase_hash_is_the_same_for_the_same_calls_and_moves_with_the_bodies() {
        let (mut first, mut second) = (moving_world(), moving_world());
        assert_eq!(first.broadphase_hash(), second.broadphase_hash());
        for _ in 0..10 {
            assert_eq!(first.step(DT), Ok(()));
            assert_eq!(second.step(DT), Ok(()));
            assert_eq!(first.broadphase_hash(), second.broadphase_hash());
            assert_eq!(pair_indices(&first), pair_indices(&second));
        }
        let before = first.broadphase_hash();
        assert_eq!(first.step(1.0), Ok(()));
        assert_ne!(first.broadphase_hash(), before);
    }
}
