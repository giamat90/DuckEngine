//! Keys to thruster pulses, and the gas tank.

use base::math::Vec3;

/// Force of one push thruster (N).
pub const PUSH_FORCE: f32 = 10.0;
/// Torque of one turn couple (N m): two thrusters of [`PUSH_FORCE`] 0.4 m from the centre.
pub const TURN_TORQUE: f32 = 8.0;
/// Cold gas leaves the nozzle at this speed (m/s), an assumption of the scene.
pub const EXHAUST_SPEED: f32 = 70.0;
/// Gas needed by a turn couple, per newton metre of torque: two thrusters, 0.4 m arm.
const COUPLE_FORCE_PER_TORQUE: f32 = 2.0 * PUSH_FORCE / TURN_TORQUE;

/// The thruster keys: for each body axis -1, 0 or +1 (a larger value counts as 1 or -1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// Push along the body axes x, y, z.
    pub push: [i8; 3],
    /// Turn about the body axes x, y, z.
    pub turn: [i8; 3],
}

/// The share of the step each thruster fires, from -1 to +1, in body axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Command {
    /// Push along the body axes.
    pub push: Vec3,
    /// Turn about the body axes.
    pub turn: Vec3,
}

impl Command {
    /// The gas this command burns in `dt` seconds (kg): exhaust impulse over the exhaust speed.
    #[must_use]
    pub fn gas(&self, dt: f32) -> f32 {
        let push = self.push.x.abs() + self.push.y.abs() + self.push.z.abs();
        let turn = self.turn.x.abs() + self.turn.y.abs() + self.turn.z.abs();
        (push * PUSH_FORCE + turn * TURN_TORQUE * COUPLE_FORCE_PER_TORQUE) * dt / EXHAUST_SPEED
    }

    /// The command with every share multiplied by `factor`.
    #[must_use]
    pub fn scaled(&self, factor: f32) -> Self {
        Self {
            push: self.push * factor,
            turn: self.turn * factor,
        }
    }
}

/// The gas tank of the unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tank {
    gas: f32,
}

impl Tank {
    /// A tank holding `gas` kilograms (zero when `gas` is negative or not finite).
    #[must_use]
    pub fn new(gas: f32) -> Self {
        Self {
            gas: if gas.is_finite() { gas.max(0.0) } else { 0.0 },
        }
    }

    /// Gas left (kg).
    #[must_use]
    pub fn gas(&self) -> f32 {
        self.gas
    }

    /// True when nothing is left.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.gas <= 0.0
    }

    /// Burns the gas of `command` for `dt` seconds and returns the command the thrusters can
    /// really give: all of it while the tank lasts, the share that the last gas pays for, then none.
    pub fn burn(&mut self, command: Command, dt: f32) -> Command {
        let need = command.gas(dt);
        if !need.is_finite() {
            // A command that is not a number is not fired and burns nothing.
            return Command::default();
        }
        if need <= 0.0 {
            return command;
        }
        if need <= self.gas {
            self.gas -= need;
            return command;
        }
        let factor = self.gas / need;
        self.gas = 0.0;
        command.scaled(factor)
    }
}
