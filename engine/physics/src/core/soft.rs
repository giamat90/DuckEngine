//! The soft constraint of a contact, shared by the contact solvers of every dimension: the spring
//! coefficients ([`Softness`]), how one sweep reads them ([`Sweep`]) and two small helpers of the
//! impulse maths. Plain `f32` operations in a fixed order: no fused multiply-add, no `sin`, `cos`.

use std::f32::consts::TAU;

/// The cap on the stiffness of a contact as a fraction of the sub-step rate: above a quarter of the
/// rate the soft constraint is no longer stable.
pub(crate) const HERTZ_LIMIT_FRACTION: f32 = 0.25;

/// A contact against a static body is this many times stiffer than one between two dynamic bodies
/// (the static body cannot give way).
pub(crate) const STATIC_STIFFNESS_FACTOR: f32 = 2.0;

/// The coefficients of a soft constraint for one sub-step length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Softness {
    /// Velocity per metre of error that the constraint asks for.
    pub bias_rate: f32,
    /// How much of the impulse that would remove the error at once is applied.
    pub mass_scale: f32,
    /// How much of the impulse accumulated so far is given back.
    pub impulse_scale: f32,
}

impl Softness {
    /// A spring of `hertz` and `damping_ratio` integrated implicitly over a step of `h` seconds.
    pub(crate) fn new(hertz: f32, damping_ratio: f32, h: f32) -> Self {
        let omega = TAU * hertz;
        let a1 = 2.0 * damping_ratio + h * omega;
        let a2 = h * omega * a1;
        let a3 = 1.0 / (1.0 + a2);
        Self {
            bias_rate: omega / a1,
            mass_scale: a2 * a3,
            impulse_scale: a3,
        }
    }
}

/// How a sweep over the constraints treats the soft constraint.
#[derive(Clone, Copy)]
pub(crate) struct Sweep {
    /// One over the sub-step length.
    pub inv_h: f32,
    /// True for the solve, false for the relax pass.
    pub use_bias: bool,
    pub push_speed: f32,
    pub slop: f32,
    pub restitution_threshold: f32,
}

impl Sweep {
    /// The velocity bias and the two scales for a point at `separation`.
    pub(crate) fn terms(&self, separation: f32, softness: &Softness) -> (f32, f32, f32) {
        if separation > 0.0 {
            // Speculative: the bodies may close the gap within one sub-step and no more.
            (separation * self.inv_h, 1.0, 0.0)
        } else if self.use_bias {
            let pull = softness.bias_rate * (separation + self.slop).min(0.0);
            (
                pull.max(-self.push_speed),
                softness.mass_scale,
                softness.impulse_scale,
            )
        } else {
            (0.0, 1.0, 0.0)
        }
    }
}

/// `1 / k`, or zero when the effective mass is not positive (two bodies that cannot move).
pub(crate) fn inverse_or_zero(k: f32) -> f32 {
    if k > 0.0 { 1.0 / k } else { 0.0 }
}

/// `value` limited to `[-bound, bound]`; zero when the bound is not a number or negative.
pub(crate) fn limited(value: f32, bound: f32) -> f32 {
    if bound >= 0.0 {
        value.clamp(-bound, bound)
    } else {
        0.0
    }
}

/// How a sweep over the joints treats the soft constraint.
#[derive(Clone, Copy)]
pub(crate) struct JointSweep {
    /// The sub-step length.
    pub h: f32,
    /// One over the sub-step length.
    pub inv_h: f32,
    /// True for the solve, false for the relax pass.
    pub use_bias: bool,
    /// The softness of a rigid joint.
    pub rigid: Softness,
}

impl JointSweep {
    /// The velocity bias and the two scales of a one-sided limit with `error` (negative when the
    /// limit is violated).
    pub(crate) fn limit_terms(&self, error: f32) -> (f32, f32, f32) {
        if error > 0.0 {
            // Speculative: the bodies may close the gap within one sub-step and no more.
            (error * self.inv_h, 1.0, 0.0)
        } else if self.use_bias {
            (
                self.rigid.bias_rate * error,
                self.rigid.mass_scale,
                self.rigid.impulse_scale,
            )
        } else {
            (0.0, 1.0, 0.0)
        }
    }
}

/// The rigid softness of the joints for a sub-step of `h` seconds.
pub(crate) fn rigid_softness(
    hertz: f32,
    damping_ratio: f32,
    cap_fraction: f32,
    h: f32,
) -> Softness {
    Softness::new(hertz.min(cap_fraction / h), damping_ratio, h)
}

/// One one-sided limit: `(mass, error, speed)` is the effective mass, the distance to the limit
/// (negative when violated) and the speed at which the distance closes (negative). Accumulates into
/// `total`, which may not go below zero, and returns the impulse applied.
pub(crate) fn one_sided(total: &mut f32, state: (f32, f32, f32), sweep: &JointSweep) -> f32 {
    let (mass, error, speed) = state;
    let (bias, mass_scale, impulse_scale) = sweep.limit_terms(error);
    let impulse = -mass * mass_scale * (speed + bias) - impulse_scale * *total;
    let new = (*total + impulse).max(0.0);
    let applied = new - *total;
    *total = new;
    applied
}

/// The acceleration, in metres per second squared, that the load of a contact is measured against
/// when contacts follow their load (card 8-56): the standard gravity. It is a constant of the solver
/// and not the gravity of the world, so that a world without gravity scales by what its contacts
/// carry and not by nothing.
pub(crate) const LOAD_REFERENCE_ACCELERATION: f32 = 9.806_65;

/// How the stiffness of a contact follows the load it carried in the last step (card 8-56).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LoadScaling {
    /// Stiffness of a contact between two dynamic bodies that carried no more than its own weight.
    pub hertz: f32,
    /// The most stiffness a contact may have: a quarter of the sub-step rate.
    pub cap: f32,
    pub damping_ratio: f32,
    /// The sub-step length.
    pub h: f32,
}

impl LoadScaling {
    /// The load of a contact: the normal impulse it carried in one sub-step, as a multiple of the
    /// impulse of the weight of its effective mass (one over `inverse_mass_sum`) in the same time.
    pub(crate) fn load(&self, carried: f32, inverse_mass_sum: f32) -> f32 {
        carried * inverse_mass_sum / (LOAD_REFERENCE_ACCELERATION * self.h)
    }

    /// The softness of a contact that carried `load`: the stiffness grows with its square root
    /// (a spring that gives way by the same share of its own weight under `n` times the load needs
    /// `n` times the stiffness, which is `sqrt(n)` times the frequency), up to the cap, and is
    /// doubled against a static body as for every contact. A load of one or less, or not a number,
    /// leaves the base stiffness. A square root is correctly rounded by IEEE 754, so the result is
    /// the same on every platform.
    pub(crate) fn softness(&self, load: f32, against_static: bool) -> Softness {
        let hertz = (self.hertz * load.max(1.0).sqrt()).min(self.cap);
        let hertz = if against_static {
            STATIC_STIFFNESS_FACTOR * hertz
        } else {
            hertz
        };
        Softness::new(hertz, self.damping_ratio, self.h)
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "the values compared are exact by construction: sums of small integers, or zero"
)]
mod tests {
    use super::*;

    const EPS: f32 = 1e-5;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= EPS * b.abs().max(1.0)
    }

    fn sweep(use_bias: bool) -> Sweep {
        Sweep {
            inv_h: 240.0,
            use_bias,
            push_speed: 3.0,
            slop: 0.001,
            restitution_threshold: 1.0,
        }
    }

    #[test]
    fn softness_is_the_implicit_spring_of_the_hertz_and_ratio() {
        // omega = 2 pi 30, zeta 10, h = 1/240: a1 = 20 + h omega, a2 = h omega a1, a3 = 1/(1 + a2).
        let soft = Softness::new(30.0, 10.0, 1.0 / 240.0);
        let omega = f64::from(TAU) * 30.0;
        let h = 1.0 / 240.0_f64;
        let a1 = 20.0 + h * omega;
        let a2 = h * omega * a1;
        let a3 = 1.0 / (1.0 + a2);
        assert!((f64::from(soft.bias_rate) - omega / a1).abs() < 1e-3);
        assert!((f64::from(soft.mass_scale) - a2 * a3).abs() < 1e-5);
        assert!((f64::from(soft.impulse_scale) - a3).abs() < 1e-5);
        // A stiffer spring pulls harder and gives back less.
        let stiff = Softness::new(60.0, 10.0, 1.0 / 240.0);
        assert!(stiff.bias_rate > soft.bias_rate);
        assert!(stiff.impulse_scale < soft.impulse_scale);
        assert!(stiff.mass_scale > soft.mass_scale);
    }

    #[test]
    fn a_gap_is_closed_at_most_in_one_sub_step_and_without_softness() {
        let soft = Softness::new(30.0, 10.0, 1.0 / 240.0);
        for use_bias in [true, false] {
            let (bias, mass, impulse) = sweep(use_bias).terms(0.01, &soft);
            assert!(near(bias, 2.4));
            assert_eq!((mass, impulse), (1.0, 0.0));
        }
    }

    #[test]
    fn overlap_inside_the_slop_is_left_alone() {
        let soft = Softness::new(30.0, 10.0, 1.0 / 240.0);
        let (bias, mass, impulse) = sweep(true).terms(-0.0005, &soft);
        assert!(near(bias, 0.0));
        assert_eq!((mass, impulse), (soft.mass_scale, soft.impulse_scale));
        let (bias, mass, impulse) = sweep(true).terms(0.0, &soft);
        assert!(near(bias, 0.0));
        assert_eq!((mass, impulse), (soft.mass_scale, soft.impulse_scale));
    }

    #[test]
    fn overlap_beyond_the_slop_is_pushed_out_at_the_spring_rate_up_to_the_push_speed() {
        let soft = Softness::new(30.0, 10.0, 1.0 / 240.0);
        let (bias, mass, impulse) = sweep(true).terms(-0.003, &soft);
        assert!(near(bias, soft.bias_rate * -0.002));
        assert_eq!((mass, impulse), (soft.mass_scale, soft.impulse_scale));
        let (deep, _, _) = sweep(true).terms(-10.0, &soft);
        assert!(near(deep, -3.0));
    }

    #[test]
    fn the_relax_pass_has_no_bias_and_full_mass_for_overlap() {
        let soft = Softness::new(30.0, 10.0, 1.0 / 240.0);
        assert_eq!(sweep(false).terms(-0.5, &soft), (0.0, 1.0, 0.0));
    }

    #[test]
    fn limited_clamps_to_the_bound_and_gives_zero_for_a_bad_bound() {
        assert!(near(limited(5.0, 2.0), 2.0));
        assert!(near(limited(-5.0, 2.0), -2.0));
        assert!(near(limited(1.0, 2.0), 1.0));
        assert!(near(limited(1.0, 0.0), 0.0));
        assert!(near(limited(1.0, -1.0), 0.0));
        assert!(near(limited(1.0, f32::NAN), 0.0));
        assert!(limited(f32::NAN, 1.0).is_nan());
    }

    #[test]
    fn the_inverse_of_a_mass_is_zero_when_nothing_can_move() {
        assert!(near(inverse_or_zero(4.0), 0.25));
        assert!(near(inverse_or_zero(0.0), 0.0));
        assert!(near(inverse_or_zero(-1.0), 0.0));
        assert!(near(inverse_or_zero(f32::NAN), 0.0));
    }

    const H: f32 = 1.0 / 240.0;

    fn joint_sweep(use_bias: bool) -> JointSweep {
        JointSweep {
            h: H,
            inv_h: 1.0 / H,
            use_bias,
            rigid: Softness {
                bias_rate: 10.0,
                mass_scale: 0.5,
                impulse_scale: 0.25,
            },
        }
    }

    #[test]
    fn a_limit_not_reached_is_speculative_and_a_violated_one_is_soft() {
        // Not reached: the bodies may close the gap in one sub-step; no bias scale, no softness.
        let speculative = (0.5 * joint_sweep(true).inv_h, 1.0, 0.0);
        assert_eq!(joint_sweep(true).limit_terms(0.5), speculative);
        assert_eq!(joint_sweep(false).limit_terms(0.5), speculative);
        // Violated: soft with the bias in the solve pass, rigid and bias free in the relax pass.
        assert_eq!(joint_sweep(true).limit_terms(-0.5), (-5.0, 0.5, 0.25));
        assert_eq!(joint_sweep(false).limit_terms(-0.5), (0.0, 1.0, 0.0));
        // Exactly at the limit counts as reached (the soft branch).
        assert_eq!(joint_sweep(true).limit_terms(0.0), (0.0, 0.5, 0.25));
    }

    #[test]
    fn the_joint_softness_is_capped_at_a_fraction_of_the_sub_step_rate() {
        let capped = rigid_softness(1000.0, 2.0, 0.25, H);
        assert_eq!(capped, Softness::new(60.0, 2.0, H));
        let below = rigid_softness(30.0, 2.0, 0.25, H);
        assert_eq!(below, Softness::new(30.0, 2.0, H));
    }

    #[test]
    fn a_one_sided_limit_accumulates_and_never_pulls() {
        let mut total = 0.0;
        // Violated by 0.1 and closing at 2 m/s the wrong way: it pushes.
        let applied = one_sided(&mut total, (2.0, 0.0, -2.0), &joint_sweep(false));
        assert_eq!(applied, 4.0);
        assert_eq!(total, 4.0);
        // Now moving away at 1 m/s: the impulse would be negative and takes back at most the total.
        let applied = one_sided(&mut total, (2.0, 0.0, 1.0), &joint_sweep(false));
        assert_eq!(applied, -2.0);
        assert_eq!(total, 2.0);
        let applied = one_sided(&mut total, (2.0, 0.0, 10.0), &joint_sweep(false));
        assert_eq!(applied, -2.0, "it stops at zero");
        assert_eq!(total, 0.0);
    }

    #[test]
    fn a_violated_soft_limit_scales_the_mass_and_gives_back_part_of_the_total() {
        // mass 2, violated by 0.5, closing at 2 m/s, with 1 already accumulated; the soft terms of
        // the solve pass are (bias -5, mass scale 0.5, impulse scale 0.25):
        // impulse = -2 * 0.5 * (-2 - 5) - 0.25 * 1 = 6.75.
        let mut total = 1.0;
        let applied = one_sided(&mut total, (2.0, -0.5, -2.0), &joint_sweep(true));
        assert_eq!(applied, 6.75);
        assert_eq!(total, 7.75);
    }

    fn scaling() -> LoadScaling {
        LoadScaling {
            hertz: 30.0,
            cap: 120.0,
            damping_ratio: 10.0,
            h: H,
        }
    }

    #[test]
    fn a_contact_that_carries_its_own_weight_has_a_load_of_one() {
        // Two bodies of 1 kg and 3 kg: inverse masses 1 and 1/3, effective mass 0.75 kg.
        let inverse_sum = 1.0 + 1.0 / 3.0;
        let weight_impulse = 0.75 * LOAD_REFERENCE_ACCELERATION * H;
        let load = scaling().load(weight_impulse, inverse_sum);
        assert!((load - 1.0).abs() < 1.0e-5, "{load}");
        assert_eq!(scaling().load(0.0, inverse_sum), 0.0);
        let double = scaling().load(2.0 * weight_impulse, inverse_sum);
        assert!((double - 2.0).abs() < 1.0e-5, "{double}");
    }

    #[test]
    fn the_stiffness_grows_with_the_square_root_of_the_load_up_to_the_cap() {
        let at = |load| scaling().softness(load, false);
        assert_eq!(at(1.0), Softness::new(30.0, 10.0, H));
        assert_eq!(at(4.0), Softness::new(60.0, 10.0, H));
        assert_eq!(at(9.0), Softness::new(90.0, 10.0, H));
        assert_eq!(at(16.0), Softness::new(120.0, 10.0, H));
        assert_eq!(at(1000.0), Softness::new(120.0, 10.0, H), "capped");
        assert_eq!(at(f32::INFINITY), Softness::new(120.0, 10.0, H));
    }

    #[test]
    fn a_load_of_one_or_less_or_not_a_number_leaves_the_base_stiffness() {
        let base = Softness::new(30.0, 10.0, H);
        for load in [0.0, 0.5, 1.0, f32::NAN, -3.0] {
            assert_eq!(scaling().softness(load, false), base, "{load}");
        }
    }

    #[test]
    fn the_reference_acceleration_is_the_standard_gravity_of_the_3d_world() {
        // A copy on purpose (a world without gravity still scales by what its contacts carry).
        assert_eq!(LOAD_REFERENCE_ACCELERATION, -crate::d3::STANDARD_GRAVITY.y);
    }

    #[test]
    fn against_a_static_body_the_stiffness_is_doubled_after_the_cap() {
        let at = |load| scaling().softness(load, true);
        assert_eq!(at(1.0), Softness::new(60.0, 10.0, H));
        assert_eq!(at(4.0), Softness::new(120.0, 10.0, H));
        assert_eq!(at(1000.0), Softness::new(240.0, 10.0, H));
    }
}
