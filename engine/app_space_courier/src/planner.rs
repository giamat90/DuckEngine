//! The planner of the fictional efficient drive (card 9-32, S3, choice C1 of the design note):
//! accelerate in a straight line towards the place where the target will be, flip at half the
//! time, brake to rest there. Sun gravity and the starting speed of the ship are ignored, and so
//! is the size of the bodies: the ship leaves the centre of the start body and stops at the
//! centre of the target.
//!
//! With constant acceleration `a` over a time `T` (half accelerating, half braking) the ship
//! covers `d = a T^2 / 4`. The target moves while the ship flies, so `d` is the distance from the
//! start to the target *at the arrival time*; the planner finds the `T` that satisfies
//! `a T^2 / 4 = |target(depart + T) - start|` by bisection (a trip that is too short always falls
//! short, one that is long enough always overshoots: the function crosses zero once for the slow
//! targets of the Solar System).
//!
//! Gas follows the rocket equation: `dv = a T`, `gas = m (1 - exp(-dv / v_exhaust))` for the wet
//! mass `m`. Positions are the ecliptic axes of [`crate::ephemeris`], metres and seconds since
//! J2000.0.

use crate::bodies::{Body, Vec3d};
use crate::ephemeris::{self, EphemerisError};

/// The acceleration of the standard drive, m/s^2 (about 5 milli-g: Earth to Mars takes about 24 days).
pub const DEFAULT_ACCELERATION: f64 = 0.05;
/// The longest trip the planner looks for, seconds (ten Julian years).
pub const MAX_TRIP: f64 = 10.0 * 365.25 * 86_400.0;
/// The first trip length tried when looking for the arrival, seconds (one day).
const FIRST_GUESS: f64 = 86_400.0;
/// Bisection steps at most (a halving of one `f64` interval ends sooner on its own).
const BISECTION_STEPS: u32 = 200;
/// The time step the velocity of a body is taken over, seconds.
const VELOCITY_STEP: f64 = 3_600.0;
/// Exhaust speed of the standard drive, m/s (1000 km/s, fictional).
const STANDARD_EXHAUST_SPEED: f64 = 1.0e6;
/// Mass of the astronaut with the ship, kg (the mass of the flight model).
const STANDARD_WET_MASS: f64 = 150.0;
/// Gas of the standard drive, kg: an Earth-Mars trip near opposition needs 15 to 22.
const STANDARD_GAS: f64 = 30.0;

/// The drive of the ship.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drive {
    /// Acceleration, m/s^2.
    pub acceleration: f64,
    /// Exhaust speed, m/s (fictional: far above any chemical rocket).
    pub exhaust_speed: f64,
    /// Mass of the ship with its gas, kg.
    pub wet_mass: f64,
    /// Gas on board, kg.
    pub gas: f64,
}

impl Drive {
    /// The drive of the game: [`DEFAULT_ACCELERATION`], an exhaust speed of 1000 km/s, the mass of
    /// the astronaut with the ship (150 kg) and 30 kg of gas.
    #[must_use]
    pub fn standard() -> Self {
        Self {
            acceleration: DEFAULT_ACCELERATION,
            exhaust_speed: STANDARD_EXHAUST_SPEED,
            wet_mass: STANDARD_WET_MASS,
            gas: STANDARD_GAS,
        }
    }

    /// Whether acceleration, exhaust speed and mass are finite and above zero and the gas is between
    /// zero and the mass.
    fn is_sound(&self) -> bool {
        let positive = [self.acceleration, self.exhaust_speed, self.wet_mass];
        positive.into_iter().all(|v| v.is_finite() && v > 0.0)
            && (0.0..=self.wet_mass).contains(&self.gas)
    }
}

/// Why there is no plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlanError {
    /// A value of the drive is not usable (not finite, or not above zero; the gas may be zero but
    /// not above the mass).
    BadDrive,
    /// The departure time or the start point is not a finite number.
    NotANumber,
    /// The start and the destination are the same body.
    SameBody,
    /// The ephemeris has no position for the start body at the departure (a later time the
    /// target needs, outside the ephemeris, is [`PlanError::NoArrival`]).
    Ephemeris(EphemerisError),
    /// The target is not reached within [`MAX_TRIP`], or its position runs out on the way.
    NoArrival,
    /// The trip needs more gas than the ship has.
    InsufficientGas {
        /// Gas the trip needs, kg.
        needed: f64,
        /// Gas on board, kg.
        available: f64,
    },
}

/// A planned trip: leave, flip, arrive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// Departure, seconds since J2000.0.
    pub depart: f64,
    /// The flip, half way in time.
    pub flip: f64,
    /// Arrival.
    pub arrive: f64,
    /// Where the ship starts.
    pub from: Vec3d,
    /// How the ship's frame drifts, m/s: the velocity the ship has from the start (zero for a
    /// start at rest). The thrust acts in this drifting frame.
    pub drift: Vec3d,
    /// Where the ship stops: the target's position at the arrival time.
    pub to: Vec3d,
    /// The length of the straight path in the drifting frame, metres.
    pub distance: f64,
    /// The speed at the flip, m/s, relative to the drifting frame.
    pub peak_speed: f64,
    /// Gas used, kg.
    pub gas_used: f64,
}

impl Plan {
    /// The acceleration that makes the path end exactly at `to` at `arrive`.
    fn acceleration(&self) -> f64 {
        let time = self.arrive - self.depart;
        if time > 0.0 {
            4.0 * self.distance / (time * time)
        } else {
            0.0
        }
    }

    /// How far along the path the ship is at `seconds`, metres.
    fn travelled(&self, seconds: f64) -> f64 {
        let time = self.arrive - self.depart;
        let since = (seconds - self.depart).clamp(0.0, time);
        let acceleration = self.acceleration();
        if since <= time / 2.0 {
            0.5 * acceleration * since * since
        } else {
            let left = time - since;
            self.distance - 0.5 * acceleration * left * left
        }
    }

    /// Where the ship is at `seconds` (at the start before the departure, at the end after the
    /// arrival).
    #[must_use]
    pub fn position_at(&self, seconds: f64) -> Vec3d {
        if seconds >= self.arrive {
            return self.to;
        }
        let since = (seconds - self.depart).max(0.0);
        let drifted = self.from.plus(self.drift.scaled(since));
        if self.distance <= 0.0 {
            return drifted;
        }
        let end = self.from.plus(self.drift.scaled(self.arrive - self.depart));
        let along = self.travelled(seconds) / self.distance;
        drifted.plus(self.to.minus(end).scaled(along))
    }

    /// The speed of the ship at `seconds` along its thrust path, m/s, relative to the drifting
    /// frame (the start velocity is not included).
    #[must_use]
    pub fn speed_at(&self, seconds: f64) -> f64 {
        let time = self.arrive - self.depart;
        let since = seconds - self.depart;
        if since <= 0.0 || since >= time {
            return 0.0;
        }
        let ahead = if since <= time / 2.0 {
            since
        } else {
            time - since
        };
        self.acceleration() * ahead
    }
}

/// The plan of a trip from `from` to the body `to`, leaving at `depart`.
///
/// # Errors
/// [`PlanError::SameBody`], a drive or time that is not usable, an ephemeris error, no arrival
/// within [`MAX_TRIP`] or the range of the ephemeris, or too little gas.
pub fn plan(from: Body, to: Body, depart: f64, drive: &Drive) -> Result<Plan, PlanError> {
    if from == to {
        return Err(PlanError::SameBody);
    }
    let point = ephemeris::position(from, depart).map_err(PlanError::Ephemeris)?;
    let velocity = velocity_of(from, depart, point)?;
    let departure = Departure {
        point,
        velocity,
        time: depart,
    };
    plan_from(&departure, |time| ephemeris::position(to, time).ok(), drive)
}

/// The velocity of `body` at `time` where it is at `point`, m/s: the difference over
/// [`VELOCITY_STEP`] seconds ahead, or behind when ahead is outside the ephemeris.
fn velocity_of(body: Body, time: f64, point: Vec3d) -> Result<Vec3d, PlanError> {
    if let Ok(ahead) = ephemeris::position(body, time + VELOCITY_STEP) {
        return Ok(ahead.minus(point).scaled(1.0 / VELOCITY_STEP));
    }
    let behind = ephemeris::position(body, time - VELOCITY_STEP).map_err(PlanError::Ephemeris)?;
    Ok(point.minus(behind).scaled(1.0 / VELOCITY_STEP))
}

/// The plan of a trip to a point that does not move.
///
/// # Errors
/// As [`plan_to_target`].
pub fn plan_to_point(
    from: Vec3d,
    to: Vec3d,
    depart: f64,
    drive: &Drive,
) -> Result<Plan, PlanError> {
    plan_to_target(from, depart, |_| Some(to), drive)
}

/// The plan of a trip from the point `from`, leaving at `depart`, to a target whose position at a
/// time is `target(time)` (`None` where it has none). The arrival is a time at which the path
/// reaches the target: the trip length is bracketed by doubling from one day (so the first
/// crossing is found when the gap between the path and the target closes once, as it does for
/// the planets; a target that overtakes the ship and is overtaken again inside one doubling step
/// can be missed) and bisected. A target with no position at a sampled time, or a position that is
/// not finite, ends the search with [`PlanError::NoArrival`], also when a shorter trip would have
/// ended before the positions run out.
///
/// # Errors
/// [`PlanError::BadDrive`] and [`PlanError::NotANumber`] for unusable values,
/// [`PlanError::NoArrival`] when no arrival is found within [`MAX_TRIP`] or the target has no
/// usable position, [`PlanError::InsufficientGas`] when the drive cannot carry the trip.
pub fn plan_to_target(
    from: Vec3d,
    depart: f64,
    target: impl Fn(f64) -> Option<Vec3d>,
    drive: &Drive,
) -> Result<Plan, PlanError> {
    let departure = Departure {
        point: from,
        velocity: Vec3d::new(0.0, 0.0, 0.0),
        time: depart,
    };
    plan_from(&departure, target, drive)
}

/// Where, when and how fast a trip starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Departure {
    /// The start point.
    pub point: Vec3d,
    /// The velocity the ship has there (m/s): it keeps it, the thrust is added to it. For a ship
    /// leaving a planet this is the planet's velocity; a start at rest is zero.
    pub velocity: Vec3d,
    /// The time, seconds since J2000.0.
    pub time: f64,
}

/// As [`plan_to_target`] for a ship that starts with a velocity: the path is the straight line of
/// the thrust in the frame that drifts with that velocity, so the trip length solves
/// `a T^2 / 4 = |target(t + T) - point - velocity T|`.
///
/// # Errors
/// As [`plan_to_target`], and [`PlanError::NotANumber`] for a velocity that is not finite.
pub fn plan_from(
    departure: &Departure,
    target: impl Fn(f64) -> Option<Vec3d>,
    drive: &Drive,
) -> Result<Plan, PlanError> {
    let Departure {
        point: from,
        velocity: drift,
        time: depart,
    } = *departure;
    if !drive.is_sound() {
        return Err(PlanError::BadDrive);
    }
    let numbers = [from.x, from.y, from.z, drift.x, drift.y, drift.z, depart];
    if !numbers.into_iter().all(f64::is_finite) {
        return Err(PlanError::NotANumber);
    }
    // The target and how far the ship, flying for `trip` seconds, would be past it (positive:
    // past). `None` when the target has no finite position then.
    let reach = |trip: f64| {
        let at = target(depart + trip)?;
        let gap = at.minus(from).minus(drift.scaled(trip)).length();
        let past = 0.25 * drive.acceleration * trip * trip - gap;
        (gap.is_finite() && !past.is_nan()).then_some((past, at))
    };
    let (trip, to) = find_trip(&reach)?;
    let delta_v = drive.acceleration * trip;
    let gas_used = -drive.wet_mass * (-delta_v / drive.exhaust_speed).exp_m1();
    if gas_used > drive.gas {
        return Err(PlanError::InsufficientGas {
            needed: gas_used,
            available: drive.gas,
        });
    }
    let distance = to.minus(from).minus(drift.scaled(trip)).length();
    Ok(Plan {
        depart,
        flip: depart + trip / 2.0,
        arrive: depart + trip,
        from,
        drift,
        to,
        distance,
        peak_speed: if trip > 0.0 {
            2.0 * distance / trip
        } else {
            0.0
        },
        gas_used,
    })
}

/// The trip length (and the target's position then) at which `reach` crosses zero: bracketed by
/// doubling up to [`MAX_TRIP`], then bisected.
fn find_trip(reach: &impl Fn(f64) -> Option<(f64, Vec3d)>) -> Result<(f64, Vec3d), PlanError> {
    let (past, at) = reach(0.0).ok_or(PlanError::NoArrival)?;
    if past >= 0.0 {
        return Ok((0.0, at));
    }
    let (mut low, mut high) = (0.0, FIRST_GUESS);
    let mut found = loop {
        let (past, at) = reach(high).ok_or(PlanError::NoArrival)?;
        if past >= 0.0 {
            break at;
        }
        if high >= MAX_TRIP {
            return Err(PlanError::NoArrival);
        }
        (low, high) = (high, (high * 2.0).min(MAX_TRIP));
    };
    for _ in 0..BISECTION_STEPS {
        let middle = 0.5 * (low + high);
        if middle <= low || middle >= high {
            break;
        }
        let (past, at) = reach(middle).ok_or(PlanError::NoArrival)?;
        if past < 0.0 {
            low = middle;
        } else {
            (high, found) = (middle, at);
        }
    }
    Ok((high, found))
}
