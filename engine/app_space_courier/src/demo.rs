//! The scripted demo flight, until the keyboard flies the astronaut (card S4c): push for 10 s,
//! coast for 18.5 s and push back for 10 s, which stops 19 m away within the delivery radius.

use crate::thrusters::Keys;

/// Steps of the push that starts the flight (10 s).
const PUSH_STEPS: u32 = 600;
/// Steps of the coast that follows (18.5 s).
const COAST_STEPS: u32 = 1110;
/// Steps of the push back that brakes (10 s).
const BRAKE_STEPS: u32 = 600;

/// The keys held at physics step `step` of the demo.
#[must_use]
pub fn keys(step: u32) -> Keys {
    let push = if step < PUSH_STEPS {
        1
    } else if (PUSH_STEPS + COAST_STEPS..PUSH_STEPS + COAST_STEPS + BRAKE_STEPS).contains(&step) {
        -1
    } else {
        0
    };
    Keys {
        push: [push, 0, 0],
        turn: [0, 0, 0],
    }
}
