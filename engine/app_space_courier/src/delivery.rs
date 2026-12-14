//! The deliveries of the game, without a window (card 9-176, S7a): a mission is a route, a date,
//! a gas allowance and a deadline; the player chooses the acceleration (a gentle thrust saves gas
//! and takes longer), the planner of [`crate::planner`] gives the trip, the transit is jumped to
//! the arrival, and the docking is the flight of [`crate::eva`] from rest at the origin to the
//! dock. The verdict is a win with points or a loss.
//!
//! Points for a win, whole numbers up to 1000: 400 for the delivery, up to 300 for the share of
//! the mission's gas the trip did not use, up to 200 for the share of the deadline left over, and
//! up to 100 for the share of the docking gas left in the tank.

use crate::bodies::Body;
use crate::clock::DAY;
use crate::eva::{Eva, Outcome, Start};
use crate::planner::{self, Drive, Plan, PlanError};
use crate::thrusters::Keys;
use base::math::{Quat, Vec3};
use physics::d3::PhysicsError;

/// Gas in the tank at the start of the docking (kg): the 19 m of the demo cost about 6.
pub const DOCKING_GAS: f32 = 12.0;
/// Physics steps the docking may take before it counts as lost (five minutes).
pub const MAX_DOCK_STEPS: u32 = 18_000;
/// Points for the delivery itself.
const POINTS_DELIVERY: f64 = 400.0;
/// Points at most for the gas of the trip left over.
const POINTS_TRIP_GAS: f64 = 300.0;
/// Points at most for the time left before the deadline.
const POINTS_TIME: f64 = 200.0;
/// Points at most for the gas of the docking left over.
const POINTS_DOCKING_GAS: f64 = 100.0;
/// Seconds from J2000.0 (2000-01-01 12:00) to the start of a Julian date, as a constant.
const fn at_julian_date(jd: f64) -> f64 {
    (jd - crate::ephemeris::JD_J2000) * DAY
}

/// A delivery to make.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mission {
    /// The name shown to the player.
    pub name: &'static str,
    /// Where the parcel is picked up.
    pub from: Body,
    /// Where it goes.
    pub to: Body,
    /// The departure, seconds since J2000.0.
    pub depart: f64,
    /// Gas for the trip, kg.
    pub gas: f64,
    /// The longest trip that still counts, seconds.
    pub deadline: f64,
}

/// The three deliveries: to the Moon from the Earth (2026-12-14), to Mars from the Moon
/// (2027-01-01) and to Jupiter from the Earth (2027-06-01).
pub const MISSIONS: [Mission; 3] = [
    Mission {
        name: "MOON RUN",
        from: Body::Earth,
        to: Body::Moon,
        depart: at_julian_date(2_461_389.0),
        gas: 5.0,
        deadline: 3.0 * DAY,
    },
    Mission {
        name: "MARS RUN",
        from: Body::Moon,
        to: Body::Mars,
        depart: at_julian_date(2_461_407.0),
        gas: 30.0,
        deadline: 60.0 * DAY,
    },
    Mission {
        name: "JUPITER RUN",
        from: Body::Earth,
        to: Body::Jupiter,
        depart: at_julian_date(2_461_558.0),
        gas: 60.0,
        deadline: 150.0 * DAY,
    },
];

/// Why a delivery cannot be made or stepped.
#[derive(Debug)]
pub enum DeliveryError {
    /// There is no mission with that number.
    NoMission,
    /// The planner refused the trip.
    Plan(PlanError),
    /// The physics refused a step.
    Physics(PhysicsError),
}

/// Why a delivery was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loss {
    /// The trip took longer than the deadline.
    Late,
    /// The astronaut ran out of gas or drifted away before handing the parcel over (final at
    /// once: a slow drift into the dock after that does not count, unlike in [`Eva::outcome`]).
    Lost,
    /// The docking took more than [`MAX_DOCK_STEPS`] steps.
    TimedOut,
}

/// How a delivery ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Delivered, with these points (a whole number up to 1000).
    Won {
        /// The points.
        points: f64,
    },
    /// Not delivered.
    Lost(Loss),
}

/// Where a delivery stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The trip is planned and has not been flown.
    Transit,
    /// The ship is at the destination and the astronaut flies to the dock.
    Docking,
    /// There is a verdict.
    Over,
}

/// The start of the docking: at the origin, at rest, with [`DOCKING_GAS`].
#[must_use]
pub fn docking_start() -> Start {
    Start {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        gas: DOCKING_GAS,
    }
}

/// One delivery.
pub struct Delivery {
    mission: &'static Mission,
    plan: Plan,
    phase: Phase,
    eva: Option<Eva>,
    steps: u32,
    verdict: Option<Verdict>,
}

impl Delivery {
    /// The delivery of mission number `index` with `acceleration` (m/s^2).
    ///
    /// # Errors
    /// [`DeliveryError::NoMission`] for an unknown mission, [`DeliveryError::Plan`] when the
    /// planner refuses the trip (a thrust that is not usable, or too much gas needed).
    pub fn new(index: usize, acceleration: f64) -> Result<Self, DeliveryError> {
        let mission = MISSIONS.get(index).ok_or(DeliveryError::NoMission)?;
        let drive = Drive {
            acceleration,
            gas: mission.gas,
            ..Drive::standard()
        };
        let plan = planner::plan(mission.from, mission.to, mission.depart, &drive)
            .map_err(DeliveryError::Plan)?;
        Ok(Self {
            mission,
            plan,
            phase: Phase::Transit,
            eva: None,
            steps: 0,
            verdict: None,
        })
    }

    /// The mission.
    #[must_use]
    pub fn mission(&self) -> &'static Mission {
        self.mission
    }

    /// The planned trip.
    #[must_use]
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Where the delivery stands.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The verdict, once there is one.
    #[must_use]
    pub fn verdict(&self) -> Option<Verdict> {
        self.verdict
    }

    /// The docking flight, while there is one (it stays after a win or a loss in the docking).
    #[must_use]
    pub fn eva(&self) -> Option<&Eva> {
        self.eva.as_ref()
    }

    /// Physics steps of the docking run so far.
    #[must_use]
    pub fn docking_steps(&self) -> u32 {
        self.steps
    }

    /// Hash of the docking flight (zero before it starts).
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.eva.as_ref().map_or(0, Eva::state_hash)
    }

    /// Flies the transit at once and returns the arrival time (seconds since J2000.0): the docking
    /// starts, or, if the trip took longer than the deadline, the delivery is lost as late. After
    /// the transit this only returns the arrival time again.
    ///
    /// # Errors
    /// [`DeliveryError::Physics`] when the docking flight cannot be built.
    pub fn travel(&mut self) -> Result<f64, DeliveryError> {
        if self.phase != Phase::Transit {
            return Ok(self.plan.arrive);
        }
        if self.plan.arrive - self.plan.depart > self.mission.deadline {
            self.phase = Phase::Over;
            self.verdict = Some(Verdict::Lost(Loss::Late));
            return Ok(self.plan.arrive);
        }
        self.eva = Some(Eva::new(&docking_start()).map_err(DeliveryError::Physics)?);
        self.phase = Phase::Docking;
        Ok(self.plan.arrive)
    }

    /// Switches the attitude hold of the docking flight; nothing happens outside the docking.
    pub fn set_hold(&mut self, on: bool) {
        if self.phase != Phase::Docking {
            return;
        }
        if let Some(eva) = self.eva.as_mut() {
            eva.set_hold(on);
        }
    }

    /// Runs one physics step of the docking with `keys`; nothing happens outside the docking. The
    /// verdict comes when the parcel is handed over, when the flight is lost, or after
    /// [`MAX_DOCK_STEPS`] steps.
    ///
    /// # Errors
    /// [`DeliveryError::Physics`] when the physics refuses the step.
    pub fn dock_step(&mut self, keys: Keys) -> Result<(), DeliveryError> {
        if self.phase != Phase::Docking {
            return Ok(());
        }
        let Some(eva) = self.eva.as_mut() else {
            return Ok(());
        };
        eva.step(keys).map_err(DeliveryError::Physics)?;
        self.steps += 1;
        let ended = match eva.outcome() {
            Outcome::Delivered => Some(Verdict::Won {
                points: self.points(),
            }),
            Outcome::Lost => Some(Verdict::Lost(Loss::Lost)),
            Outcome::Flying if self.steps >= MAX_DOCK_STEPS => Some(Verdict::Lost(Loss::TimedOut)),
            Outcome::Flying => None,
        };
        if ended.is_some() {
            self.phase = Phase::Over;
            self.verdict = ended;
        }
        Ok(())
    }

    /// The points of a delivery made now.
    fn points(&self) -> f64 {
        let trip = self.plan.arrive - self.plan.depart;
        let docking_gas = self.eva.as_ref().map_or(0.0, |eva| f64::from(eva.gas()));
        let trip_gas = (self.mission.gas - self.plan.gas_used) / self.mission.gas;
        // A win is never past the deadline (that is lost on arrival), so the share is not negative.
        let time = 1.0 - trip / self.mission.deadline;
        let docking = docking_gas / f64::from(DOCKING_GAS);
        (POINTS_DELIVERY
            + POINTS_TRIP_GAS * trip_gas
            + POINTS_TIME * time
            + POINTS_DOCKING_GAS * docking)
            .round()
    }
}
