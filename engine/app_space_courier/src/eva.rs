//! The astronaut flight: one body in zero gravity, a dock, a gas tank.

use crate::hold::{BAND, pulse, rotation_vector};
use crate::thrusters::{Command, Keys, PUSH_FORCE, TURN_TORQUE, Tank};
use base::math::{Quat, Vec3};
use physics::d3::{
    BodyDesc, BodyHandle, BodyKind, DEFAULT_BROADPHASE_MARGIN, DEFAULT_SPECULATIVE_MARGIN,
    PhysicsError, Shape3, SleepConfig, SolverConfig, World, WorldConfig,
};

/// The fixed step of the flight (s).
pub const DT: f32 = 1.0 / 60.0;
/// Where the centre of the astronaut should end: 1 m before the face of the dock.
pub const GOAL: Vec3 = Vec3::new(19.0, 0.0, 0.0);
/// Delivered within this distance of [`GOAL`] (m) ...
pub const DELIVERY_RADIUS: f32 = 0.5;
/// ... and under this speed (m/s).
pub const DELIVERY_SPEED: f32 = 0.1;
/// Further than this from the goal the astronaut is lost (m).
pub const LOST_DISTANCE: f32 = 100.0;
/// Mass of the astronaut with suit and pack (kg).
pub const MASS: f32 = 150.0;

const RADIUS: f32 = 0.25;
const HALF_HEIGHT: f32 = 0.25;
/// The centre of the dock: a box of 2 m with its face at x = 20.
pub const DOCK_CENTRE: Vec3 = Vec3::new(21.0, 0.0, 0.0);
const DOCK_HALF: f32 = 1.0;

/// How the flight stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still flying.
    Flying,
    /// The parcel was handed over.
    Delivered,
    /// Out of gas before the delivery, or too far away.
    Lost,
}

/// Where and how a flight starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// Place of the centre (m).
    pub position: Vec3,
    /// Orientation.
    pub rotation: Quat,
    /// Angular velocity in world axes (rad/s).
    pub spin: Vec3,
    /// Gas in the tank (kg).
    pub gas: f32,
}

/// The flight.
pub struct Eva {
    world: World,
    astronaut: BodyHandle,
    tank: Tank,
    /// The attitude to keep, set when the hold takes over (`None` while a turn key is down).
    target: Option<Quat>,
    hold: bool,
    delivered: bool,
    last: Command,
}

fn capsule_volume() -> f32 {
    let pi = core::f32::consts::PI;
    pi * RADIUS * RADIUS * 2.0 * HALF_HEIGHT + 4.0 / 3.0 * pi * RADIUS * RADIUS * RADIUS
}

fn axis(keys: [i8; 3]) -> Vec3 {
    let share = |k: i8| f32::from(k.clamp(-1, 1));
    Vec3::new(share(keys[0]), share(keys[1]), share(keys[2]))
}

impl Eva {
    /// A flight from `start`.
    ///
    /// # Errors
    /// A [`PhysicsError`] when the world cannot be built.
    pub fn new(start: &Start) -> Result<Self, PhysicsError> {
        let mut world = World::new(WorldConfig {
            max_bodies: 4,
            gravity: Vec3::ZERO,
            max_pairs: 16,
            broadphase_margin: DEFAULT_BROADPHASE_MARGIN,
            max_manifolds: 16,
            max_joints: 0,
            speculative_margin: DEFAULT_SPECULATIVE_MARGIN,
            solver: SolverConfig {
                gyroscopic: true,
                ..SolverConfig::DEFAULT
            },
            // A body drifting at under 0.05 m/s would be put to sleep and freeze.
            sleep: SleepConfig::DISABLED,
        })?;
        world.create_body(&BodyDesc::new(
            BodyKind::Static,
            DOCK_CENTRE,
            Shape3::Box {
                half_extents: Vec3::new(DOCK_HALF, DOCK_HALF, DOCK_HALF),
            },
        ))?;
        let mut desc = BodyDesc::new(
            BodyKind::Dynamic,
            start.position,
            Shape3::Capsule {
                half_height: HALF_HEIGHT,
                radius: RADIUS,
            },
        );
        desc.density = MASS / capsule_volume();
        desc.rotation = start.rotation;
        desc.angular_velocity = start.spin;
        let astronaut = world.create_body(&desc)?;
        Ok(Self {
            world,
            astronaut,
            tank: Tank::new(start.gas),
            target: None,
            hold: true,
            delivered: false,
            last: Command::default(),
        })
    }

    /// The command of the pilot for `keys`: the keys push; a turn key turns; with no turn key the
    /// hold (when on) keeps the attitude it found when the last turn key was let go.
    fn command(&mut self, keys: Keys) -> Result<Command, PhysicsError> {
        let push = axis(keys.push);
        let turn_keys = axis(keys.turn);
        if turn_keys != Vec3::ZERO {
            self.target = None;
            return Ok(Command {
                push,
                turn: turn_keys,
            });
        }
        if !self.hold {
            return Ok(Command {
                push,
                turn: Vec3::ZERO,
            });
        }
        let body = self.world.body(self.astronaut)?;
        let q = body.rotation();
        let target = *self.target.get_or_insert(q);
        let error = rotation_vector(q.conjugate() * target);
        let rate = q.conjugate().rotate(body.angular_velocity());
        let inv = body.inverse_inertia();
        let turn = Vec3::new(
            pulse(error.x, rate.x, TURN_TORQUE * inv.x, BAND),
            pulse(error.y, rate.y, TURN_TORQUE * inv.y, BAND),
            pulse(error.z, rate.z, TURN_TORQUE * inv.z, BAND),
        );
        Ok(Command { push, turn })
    }

    /// One step of [`DT`] with `keys` held.
    ///
    /// # Errors
    /// A [`PhysicsError`] when the physics refuses the step.
    pub fn step(&mut self, keys: Keys) -> Result<(), PhysicsError> {
        let wanted = self.command(keys)?;
        let real = self.tank.burn(wanted, DT);
        self.last = real;
        let q = self.world.body(self.astronaut)?.rotation();
        self.world
            .apply_force(self.astronaut, q.rotate(real.push * PUSH_FORCE))?;
        self.world
            .apply_torque(self.astronaut, q.rotate(real.turn * TURN_TORQUE))?;
        self.world.step(DT)?;
        self.delivered = self.delivered
            || (self.distance_to_goal() <= DELIVERY_RADIUS
                && self.velocity().length() <= DELIVERY_SPEED);
        Ok(())
    }

    fn body(&self) -> Option<&physics::d3::Body> {
        self.world.body(self.astronaut).ok()
    }

    /// Mass of the astronaut (kg).
    #[must_use]
    pub fn mass(&self) -> f32 {
        self.body().map_or(0.0, physics::d3::Body::mass)
    }

    /// Place of the centre (m).
    #[must_use]
    pub fn position(&self) -> Vec3 {
        self.body().map_or(Vec3::ZERO, physics::d3::Body::position)
    }

    /// Velocity (m/s).
    #[must_use]
    pub fn velocity(&self) -> Vec3 {
        self.body()
            .map_or(Vec3::ZERO, physics::d3::Body::linear_velocity)
    }

    /// Angular velocity in world axes (rad/s).
    #[must_use]
    pub fn spin(&self) -> Vec3 {
        self.body()
            .map_or(Vec3::ZERO, physics::d3::Body::angular_velocity)
    }

    /// Orientation.
    #[must_use]
    pub fn rotation(&self) -> Quat {
        self.body()
            .map_or(Quat::IDENTITY, physics::d3::Body::rotation)
    }

    /// Gas left (kg).
    #[must_use]
    pub fn gas(&self) -> f32 {
        self.tank.gas()
    }

    /// Distance of the centre from [`GOAL`] (m).
    #[must_use]
    pub fn distance_to_goal(&self) -> f32 {
        (GOAL - self.position()).length()
    }

    /// How the flight stands: delivered once the parcel was handed over (it stays delivered), lost
    /// when the tank is empty or the astronaut is far away, flying otherwise. Lost is not final:
    /// an astronaut that drifts into the goal slowly after the gas ran out is still delivered.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        if self.delivered {
            Outcome::Delivered
        } else if self.tank.is_empty() || self.distance_to_goal() > LOST_DISTANCE {
            Outcome::Lost
        } else {
            Outcome::Flying
        }
    }

    /// Hash of the physics state.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.world.state_hash()
    }

    /// Switches the automatic attitude hold on or off (on by default).
    pub fn set_hold(&mut self, on: bool) {
        self.hold = on;
        self.target = None;
    }

    /// Whether the automatic attitude hold is on.
    #[must_use]
    pub fn hold(&self) -> bool {
        self.hold
    }

    /// The command of the last step, in body axes (what the thrusters really gave).
    #[must_use]
    pub fn last_command(&self) -> Command {
        self.last
    }
}
