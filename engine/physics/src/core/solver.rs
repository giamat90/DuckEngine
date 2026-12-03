//! The solver seam of the core: the tunables of the contact solver ([`SolverConfig`]), the trait
//! the instance implements ([`ContactSolver`]) and the solver of a world without contact response
//! ([`FreeSolver`]).
//!
//! The contact solver of the 2D instance follows the "soft step" design of `Box2D` v3 (owner choice
//! O2 of `wiki/architecture/physics-and-jobs-v0.md`): soft contact constraints, a few sub-steps per
//! step instead of iteration counts, a relax pass in every sub-step and restitution applied once
//! after the last sub-step. The constraint math is dimension specific and lives in the instance.

use super::body::Body;
use super::dim::Dim;
use super::error::PhysicsError;
use super::execution::SolverExecution;
use super::hash::StateHasher;
use super::joint::JointEntry;
use super::manifolds::ContactManifold;

/// The most sub-steps one step may be divided into (see [`SolverConfig::sub_steps`]).
pub const MAX_SUB_STEPS: u32 = 16;

/// The most relax passes per sub-step (see [`SolverConfig::relax_iterations`]).
pub const MAX_RELAX_ITERATIONS: u32 = 4;

/// Sub-steps per step: 4, the "4 sub-steps, 1 relax" of workload W1 (owner choice O9).
pub const DEFAULT_SUB_STEPS: u32 = 4;

/// Relax passes per sub-step: 1.
pub const DEFAULT_RELAX_ITERATIONS: u32 = 1;

/// Stiffness of a contact in hertz: 30, the value of `Box2D` v3 **\[K\]**. A contact against a static
/// body uses twice this.
pub const DEFAULT_CONTACT_HERTZ: f32 = 30.0;

/// Damping ratio of a contact: 10 (heavily over-damped, no bounce from the soft constraint), the
/// value of `Box2D` v3 **\[K\]**.
pub const DEFAULT_CONTACT_DAMPING_RATIO: f32 = 10.0;

/// Stiffness of a rigid joint (the point of a revolute joint, a distance joint without a spring)
/// in hertz: 60, the value of `Box2D` v3 **\[K\]**. It is capped at a quarter of the sub-step rate,
/// which is 60 Hz at the default four sub-steps of 60 Hz steps, so the default sits on the cap.
pub const DEFAULT_JOINT_HERTZ: f32 = 60.0;

/// Damping ratio of a rigid joint: 2, the value of `Box2D` v3.0 **\[K\]** (later versions use 5).
/// Chosen again against the chain scene in `reviews/4-16.md`.
pub const DEFAULT_JOINT_DAMPING_RATIO: f32 = 2.0;

/// The fastest a contact pushes two overlapping shapes apart, in metres per second: 3, the value of
/// `Box2D` v3 **\[K\]**. It keeps a deep overlap from throwing the bodies away.
pub const DEFAULT_CONTACT_PUSH_SPEED: f32 = 3.0;

/// A body must approach faster than this, in metres per second, to bounce: 1, the value of `Box2D`
/// v3 **\[K\]**. Slower approaches are inelastic, so a resting body does not jitter.
pub const DEFAULT_RESTITUTION_THRESHOLD: f32 = 1.0;

/// The overlap, in metres, a contact tolerates without pushing: 1 millimetre. `Box2D` v3 uses 5
/// millimetres **\[K\]**, but every level of a stack rests about 1.5 slops into the one below, and
/// the checkpoint measurement of card 4-13 (`reviews/4-13.md`) shows that with 5 millimetres a
/// pyramid ten boxes high sinks by 0.059 m at the top, over the 0.05 m a settled stack may move,
/// against 0.017 m with 1 millimetre. The slop only has to be above the floating-point noise of the
/// manifold (about 1e-6 m) to keep resting contacts from switching on and off.
pub const DEFAULT_LINEAR_SLOP: f32 = 0.001;

/// Sub-steps of [`SolverConfig::STIFF_CONTACTS`]: eight, twice the default.
const STIFF_SUB_STEPS: u32 = 8;

/// Contact stiffness of [`SolverConfig::STIFF_CONTACTS`] in hertz: 120, the cap at eight sub-steps
/// of 60 Hz steps (a quarter of the sub-step rate), four times the default.
const STIFF_CONTACT_HERTZ: f32 = 120.0;

/// Relax passes of [`SolverConfig::STIFF_CONTACTS`]: two. With one, a column with a heavy body on a
/// light one keeps creeping at the preset's stiffness (0.05 to 0.2 m/s after 20 s).
const STIFF_RELAX_ITERATIONS: u32 = 2;

/// Contact damping ratio of [`SolverConfig::STIFF_CONTACTS`]: five. With the default ratio of ten
/// at 120 Hz a pyramid of 44 rows keeps moving (0.19 m/s after 300 steps, asleep at step 1230);
/// with five it is at rest (0.0001 m/s), and no time cost showed in the sweep of card 8-59 (card 8-68,
/// `wiki/spikes/speed-bounds-scan.md` sections 18 and 20). The response is not monotone: of the
/// ratios tried, 0.2 to 5 calm it, 10, 30 and 100 do not.
const STIFF_CONTACT_DAMPING_RATIO: f32 = 5.0;

/// The tunables of the contact solver. All are fixed when the world is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverConfig {
    /// How many sub-steps one step is divided into, from 1 to [`MAX_SUB_STEPS`]
    /// ([`DEFAULT_SUB_STEPS`]).
    pub sub_steps: u32,
    /// How many relax passes follow each sub-step, from 0 to [`MAX_RELAX_ITERATIONS`]
    /// ([`DEFAULT_RELAX_ITERATIONS`]).
    pub relax_iterations: u32,
    /// Stiffness of a contact in hertz, above zero ([`DEFAULT_CONTACT_HERTZ`]). It is capped at a
    /// quarter of the sub-step rate, below which the soft constraint is stable.
    pub contact_hertz: f32,
    /// Damping ratio of a contact, zero or more ([`DEFAULT_CONTACT_DAMPING_RATIO`]).
    pub contact_damping_ratio: f32,
    /// The fastest a contact pushes overlapping shapes apart, in metres per second, zero or more
    /// ([`DEFAULT_CONTACT_PUSH_SPEED`]).
    pub contact_push_speed: f32,
    /// The approach speed, in metres per second, above which a contact bounces, zero or more
    /// ([`DEFAULT_RESTITUTION_THRESHOLD`]).
    pub restitution_threshold: f32,
    /// The overlap, in metres, that is not pushed apart, zero or more ([`DEFAULT_LINEAR_SLOP`]).
    pub linear_slop: f32,
    /// Stiffness of a rigid joint in hertz, above zero ([`DEFAULT_JOINT_HERTZ`]). Capped like the
    /// contact stiffness at a quarter of the sub-step rate.
    pub joint_hertz: f32,
    /// Damping ratio of a rigid joint, zero or more ([`DEFAULT_JOINT_DAMPING_RATIO`]).
    pub joint_damping_ratio: f32,
    /// Whether a 3D body keeps its angular momentum instead of its angular velocity (card 8-26),
    /// `false` by default: with the term on, a torque-free body whose principal moments differ
    /// tumbles as a real one does (a box spun about its middle axis flips); with it off the
    /// angular velocity is kept, as before. 2D has no such term and ignores this.
    pub gyroscopic: bool,
    /// Whether a 3D contact is stiffer the more load it carried in the last step (card 8-56),
    /// `false` by default. With the option on, a contact between two dynamic bodies that carried
    /// `n` times the weight of its effective mass (at the standard gravity, for one sub-step) is
    /// `sqrt(n)` times as stiff as [`SolverConfig::contact_hertz`] up to the cap of a quarter of the
    /// sub-step rate, and then twice that against a static body, as for every contact; a contact that carried no
    /// more than its own weight is as stiff as before. The contacts that carry a heavy top are the
    /// ones of the column under it, whose two bodies have a mass ratio of about one, which is why
    /// the stiffness follows the load and not the mass ratio. Costs one square root per contact
    /// per step. 2D ignores this.
    pub load_scaled_contacts: bool,
    /// Whether the normal impulses of all the points of a 3D contact are solved together (card
    /// 9-77), `false` by default. The default solves the points one after another, so a hit that
    /// is the same at every point of a face pushes more at the points solved first and turns the
    /// bodies: three equal boxes in a row hit head-on at 5 m/s turn at up to 0.4 rad/s, at 59 m/s
    /// at up to 2.5, with no friction or bounce. With the option such a hit turns nothing: the
    /// impulses come from the matrix that couples the points (a face couples them through one push
    /// and two tilts), and when a point would pull or be left closing, the smaller sets of points
    /// are tried in a fixed order. Friction stays point by point, and points on one line are solved one after another.
    /// The option runs every contact pass on the calling thread whatever the execution, and a step
    /// of the 3D benchmark pyramid took about 1.5 times as long with it (one machine). It moves
    /// other scenes too: a bridge of planks under a heavy load opens two to three times as wide at
    /// its joints, and some columns under a heavy top settle in fewer runs
    /// (`wiki/spikes/speed-bounds-scan.md` section 25). 2D ignores this.
    pub block_contacts: bool,
}

impl SolverConfig {
    /// The documented defaults.
    pub const DEFAULT: Self = Self {
        sub_steps: DEFAULT_SUB_STEPS,
        relax_iterations: DEFAULT_RELAX_ITERATIONS,
        contact_hertz: DEFAULT_CONTACT_HERTZ,
        contact_damping_ratio: DEFAULT_CONTACT_DAMPING_RATIO,
        contact_push_speed: DEFAULT_CONTACT_PUSH_SPEED,
        restitution_threshold: DEFAULT_RESTITUTION_THRESHOLD,
        linear_slop: DEFAULT_LINEAR_SLOP,
        joint_hertz: DEFAULT_JOINT_HERTZ,
        joint_damping_ratio: DEFAULT_JOINT_DAMPING_RATIO,
        gyroscopic: false,
        load_scaled_contacts: false,
        block_contacts: false,
    };

    /// Stiffer contacts for stacks that carry a heavy body (card 8-54): eight sub-steps, two relax
    /// passes, a contact stiffness of 120 Hz and a contact damping ratio of 5 (card 8-68),
    /// everything else as in [`SolverConfig::DEFAULT`].
    ///
    /// A contact gives way by the weight it carries over its stiffness, so a light box under a
    /// heavy one sinks into it; the default 30 Hz lets a column of eight boxes under a top 50 times
    /// as dense come apart, and this preset keeps it standing (see the scan of card 8-39 and
    /// `wiki/spikes/speed-bounds-scan.md` section 13). It costs twice the sub-steps of the default and one more relax pass,
    /// and **assumes steps of 60 Hz**: at a longer step the stiffness is capped at a quarter of the
    /// sub-step rate (at 30 Hz steps it still settled the tall stacks it was tried on: `tests/stack_mass_ratio.rs`).
    /// The ratio of 5 (the default is 10) stops a very tall pyramid from ringing at this stiffness;
    /// in 3D, five boxes under a top 70 times as dense settle in 4 of 5 offsets at 30 Hz steps (all
    /// five with the default ratio), which is why the ratio is not lower. The default is unchanged.
    pub const STIFF_CONTACTS: Self = Self {
        sub_steps: STIFF_SUB_STEPS,
        relax_iterations: STIFF_RELAX_ITERATIONS,
        contact_hertz: STIFF_CONTACT_HERTZ,
        contact_damping_ratio: STIFF_CONTACT_DAMPING_RATIO,
        ..Self::DEFAULT
    };

    /// Checks every field against its range.
    ///
    /// # Errors
    /// [`PhysicsError::InvalidSolverConfig`] when a count is out of range or a number is not finite
    /// or outside its range.
    pub fn validate(&self) -> Result<(), PhysicsError> {
        let counts = (1..=MAX_SUB_STEPS).contains(&self.sub_steps)
            && self.relax_iterations <= MAX_RELAX_ITERATIONS;
        let numbers = self.contact_hertz.is_finite()
            && self.contact_hertz > 0.0
            && is_zero_or_more(self.contact_damping_ratio)
            && is_zero_or_more(self.contact_push_speed)
            && is_zero_or_more(self.restitution_threshold)
            && is_zero_or_more(self.linear_slop)
            && self.joint_hertz.is_finite()
            && self.joint_hertz > 0.0
            && is_zero_or_more(self.joint_damping_ratio);
        if counts && numbers {
            Ok(())
        } else {
            Err(PhysicsError::InvalidSolverConfig)
        }
    }
}

impl Default for SolverConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

fn is_zero_or_more(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}

/// Counters of the last [`ContactSolver::solve`]. They are counts of work done, so they do not vary
/// with the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SolverStats {
    /// Constraints that were solved: those with at least one awake dynamic body.
    pub solved: usize,
    /// Constraints that were not solved because every body of them sleeps or is static; their
    /// warm start is carried over to the next step unchanged.
    pub frozen: usize,
    /// Colours in use (the overflow set is not counted).
    pub colours: usize,
    /// Solved constraints that found no free colour and were solved serially after the colours.
    pub overflow: usize,
    /// Joints that were solved: those with at least one awake dynamic body. Joints are solved
    /// serially before the contacts of every pass, not coloured.
    pub joints_solved: usize,
    /// Joints that were not solved because every body of them sleeps or is static.
    pub joints_frozen: usize,
}

/// What a solver needs to know of the step besides the bodies and contacts.
pub struct StepFrame<D: Dim> {
    /// Acceleration of gravity.
    pub gravity: D::Vec,
    /// Length of the step in seconds, finite and above zero.
    pub dt: f32,
    /// Whether bodies keep their angular momentum ([`SolverConfig::gyroscopic`]).
    pub gyroscopic: bool,
}

/// Moves the bodies of one step and answers their contacts. One value lives in each world.
pub trait ContactSolver<D: Dim>: Sized {
    /// A solver for a world of `max_bodies` bodies, `max_manifolds` manifolds and `max_joints`
    /// joints. Allocates all it needs now; nothing allocates later.
    ///
    /// # Errors
    /// [`PhysicsError::InvalidSolverConfig`] when `config` is not valid.
    fn new(
        config: SolverConfig,
        max_bodies: u32,
        max_manifolds: u32,
        max_joints: u32,
    ) -> Result<Self, PhysicsError>;

    /// Advances the copies in `bodies` (indexed by slot, `None` for a free slot) by one step under
    /// `contacts`, which are the manifolds of the bodies as they are, and `joints`, the live joints
    /// in slot order (a joint ties two bodies, which are in one island). Forces and torques are used
    /// and cleared. A sleeping body is not moved. The world has woken every sleeping body that an
    /// awake body touches before the call, so a manifold has either two awake ends or none (a
    /// static end counts as either). The result is not committed: it becomes the warm start of the next step only in
    /// [`ContactSolver::commit`], so a step that is refused can be dropped.
    fn solve(
        &mut self,
        bodies: &mut [Option<Body<D>>],
        contacts: &[ContactManifold<D>],
        joints: &[JointEntry<D>],
        frame: StepFrame<D>,
    );

    /// Chooses how the next solves execute (see [`SolverExecution`]); no choice changes a result
    /// bit. A solver with nothing to parallelise ignores it.
    fn set_execution(&mut self, execution: SolverExecution) {
        let _ = execution;
    }

    /// True when everything the last [`ContactSolver::solve`] kept for the next step is finite.
    fn is_finite(&self) -> bool;

    /// Keeps what the last [`ContactSolver::solve`] made for the next step.
    fn commit(&mut self);

    /// The counters of the last [`ContactSolver::solve`].
    fn stats(&self) -> SolverStats;

    /// Writes what the solver carries from step to step (the warm start) into `hasher`, nothing
    /// when it carries nothing.
    fn write_bits(&self, hasher: &mut StateHasher);
}

/// A solver that answers no contact: every body moves freely by one step of semi-implicit Euler.
/// It is the solver of the test instance of the generic core and the reference for a world in which
/// nothing touches.
pub struct FreeSolver;

impl<D: Dim> ContactSolver<D> for FreeSolver {
    fn new(
        config: SolverConfig,
        _max_bodies: u32,
        _max_manifolds: u32,
        _max_joints: u32,
    ) -> Result<Self, PhysicsError> {
        config.validate()?;
        Ok(Self)
    }

    fn solve(
        &mut self,
        bodies: &mut [Option<Body<D>>],
        _contacts: &[ContactManifold<D>],
        _joints: &[JointEntry<D>],
        frame: StepFrame<D>,
    ) {
        for body in bodies.iter_mut().flatten() {
            body.integrate(frame.gravity, frame.dt, frame.gyroscopic);
        }
    }

    fn is_finite(&self) -> bool {
        true
    }

    fn stats(&self) -> SolverStats {
        SolverStats::default()
    }

    fn commit(&mut self) {}

    fn write_bits(&self, _hasher: &mut StateHasher) {}
}

#[cfg(test)]
mod tests {
    use super::super::soft::HERTZ_LIMIT_FRACTION;
    use super::*;

    fn invalid(change: impl FnOnce(&mut SolverConfig)) -> bool {
        let mut config = SolverConfig::DEFAULT;
        change(&mut config);
        config.validate() == Err(PhysicsError::InvalidSolverConfig)
    }

    #[test]
    fn the_defaults_are_valid_and_documented_values() {
        let config = SolverConfig::default();
        assert_eq!(config, SolverConfig::DEFAULT);
        assert_eq!(config.validate(), Ok(()));
        assert_eq!((config.sub_steps, config.relax_iterations), (4, 1));
        assert_eq!(
            (config.contact_hertz, config.contact_damping_ratio),
            (30.0, 10.0)
        );
        assert_eq!(
            (config.contact_push_speed, config.restitution_threshold),
            (3.0, 1.0)
        );
        assert_eq!(config.linear_slop.to_bits(), 0.001_f32.to_bits());
        assert_eq!(
            (config.joint_hertz, config.joint_damping_ratio),
            (60.0, 2.0)
        );
    }

    #[test]
    fn the_stiff_contact_preset_is_valid_and_differs_from_the_defaults_in_four_fields() {
        let preset = SolverConfig::STIFF_CONTACTS;
        assert_eq!(preset.validate(), Ok(()));
        assert_eq!((preset.sub_steps, preset.relax_iterations), (8, 2));
        assert_eq!(preset.contact_hertz.to_bits(), 120.0_f32.to_bits());
        assert_eq!(preset.contact_damping_ratio.to_bits(), 5.0_f32.to_bits());
        // The stiffness sits on the cap of a contact at 60 Hz steps: a quarter of the sub-step rate.
        let sub_step_rate = f32::from(u8::try_from(preset.sub_steps).unwrap_or(0)) * 60.0;
        assert_eq!(
            preset.contact_hertz.to_bits(),
            (sub_step_rate * HERTZ_LIMIT_FRACTION).to_bits()
        );
        let same_as_default = SolverConfig {
            sub_steps: DEFAULT_SUB_STEPS,
            relax_iterations: DEFAULT_RELAX_ITERATIONS,
            contact_hertz: DEFAULT_CONTACT_HERTZ,
            contact_damping_ratio: DEFAULT_CONTACT_DAMPING_RATIO,
            ..preset
        };
        assert_eq!(same_as_default, SolverConfig::DEFAULT);
    }

    #[test]
    fn the_counts_have_their_ranges() {
        assert!(invalid(|c| c.sub_steps = 0));
        assert!(invalid(|c| c.sub_steps = MAX_SUB_STEPS + 1));
        assert!(!invalid(|c| c.sub_steps = MAX_SUB_STEPS));
        assert!(!invalid(|c| c.sub_steps = 1));
        assert!(invalid(|c| c.relax_iterations = MAX_RELAX_ITERATIONS + 1));
        assert!(!invalid(|c| c.relax_iterations = MAX_RELAX_ITERATIONS));
        assert!(!invalid(|c| c.relax_iterations = 0));
    }

    #[test]
    fn the_numbers_must_be_finite_and_in_range() {
        assert!(invalid(|c| c.contact_hertz = 0.0));
        assert!(invalid(|c| c.contact_hertz = -1.0));
        assert!(invalid(|c| c.contact_hertz = f32::NAN));
        assert!(invalid(|c| c.contact_hertz = f32::INFINITY));
        assert!(invalid(|c| c.contact_damping_ratio = -0.1));
        assert!(invalid(|c| c.contact_damping_ratio = f32::NAN));
        assert!(!invalid(|c| c.contact_damping_ratio = 0.0));
        assert!(invalid(|c| c.contact_push_speed = -0.1));
        assert!(invalid(|c| c.contact_push_speed = f32::INFINITY));
        assert!(!invalid(|c| c.contact_push_speed = 0.0));
        assert!(invalid(|c| c.restitution_threshold = -0.1));
        assert!(invalid(|c| c.restitution_threshold = f32::NAN));
        assert!(!invalid(|c| c.restitution_threshold = 0.0));
        assert!(invalid(|c| c.linear_slop = -0.1));
        assert!(invalid(|c| c.linear_slop = f32::NAN));
        assert!(!invalid(|c| c.linear_slop = 0.0));
    }

    #[test]
    fn the_joint_numbers_must_be_finite_and_in_range() {
        assert!(invalid(|c| c.joint_hertz = 0.0));
        assert!(invalid(|c| c.joint_hertz = f32::NAN));
        assert!(invalid(|c| c.joint_hertz = f32::INFINITY));
        assert!(invalid(|c| c.joint_damping_ratio = -0.1));
        assert!(invalid(|c| c.joint_damping_ratio = f32::NAN));
        assert!(!invalid(|c| c.joint_damping_ratio = 0.0));
    }
}
