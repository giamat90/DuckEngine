//! The map: where the ship is in the solar system, which body it looks at, and the game clock.
//! The flight does not run while the map is shown.

use crate::bodies::{Body, Vec3d, position, ship, stand_in};
use crate::clock::GameClock;
use crate::controls::Requests;
use base::math::Vec3;
use render::camera::PerspectiveCamera;
use std::time::Duration;

/// The map camera's field of view, radians (about 29 degrees).
const FOV: f32 = 0.5;
const NEAR: f32 = 1.0;
const FAR: f32 = 1000.0;

/// The map of the solar system as seen from the ship.
#[derive(Clone, Copy, Debug)]
pub struct Map {
    clock: GameClock,
    focus: usize,
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Map {
    /// The map at the start of the game, looking at the Earth.
    #[must_use]
    pub fn new() -> Self {
        Self {
            clock: GameClock::new(),
            focus: 1,
        }
    }

    /// The game clock.
    #[must_use]
    pub fn clock(&self) -> &GameClock {
        &self.clock
    }

    /// The body looked at.
    #[must_use]
    pub fn focus(&self) -> Body {
        Body::ALL[self.focus]
    }

    /// Where the ship is.
    #[must_use]
    pub fn ship(&self) -> Vec3d {
        ship(self.clock.seconds())
    }

    /// How far the focus is, metres.
    #[must_use]
    pub fn distance_to_focus(&self) -> f64 {
        let t = self.clock.seconds();
        position(self.focus(), t).minus(self.ship()).length()
    }

    /// Takes in what the player asked for: a rate, the next body.
    pub fn apply(&mut self, requests: &Requests) {
        if let Some(level) = requests.map.compression {
            self.clock.set_level(level);
        }
        if requests.map.next_focus {
            self.focus = (self.focus + 1) % Body::ALL.len();
        }
    }

    /// Lets `ticks` nanoseconds of real time pass.
    pub fn advance(&mut self, ticks: u64) {
        self.clock
            .advance(Duration::from_nanos(ticks).as_secs_f64());
    }

    /// The camera: at the ship (the stand-ins are placed from it), looking at the focus.
    #[must_use]
    pub fn camera(&self, aspect: f32) -> PerspectiveCamera {
        let target = stand_in(self.ship(), self.focus(), self.clock.seconds())
            .map_or(Vec3::new(1.0, 0.0, 0.0), |s| s.position);
        PerspectiveCamera {
            position: Vec3::ZERO,
            target,
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y: FOV,
            aspect,
            near: NEAR,
            far: FAR,
        }
    }
}
