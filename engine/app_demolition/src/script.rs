//! Scripted shots: the requests of a fixed demonstration, one frame at a time. A run with the
//! script needs no keyboard and takes one physics step per frame whatever the wall clock says, so
//! the same number of frames ends in the same state hash on every render device.

use crate::aim::Aim;
use crate::controls::Requests;

/// The shots of the demonstration: the frame to fire on and the aim to fire with.
pub const SHOTS: [(u32, Aim); 3] = [
    (30, Aim::fixed(0.0, 0.10, 35.0)),
    (330, Aim::fixed(0.15, 0.25, 30.0)),
    (630, Aim::fixed(-0.2, 0.10, 40.0)),
];

/// The requests of frame `frame` (counted from zero) of the demonstration.
#[must_use]
pub fn requests(frame: u32) -> Requests {
    SHOTS
        .iter()
        .find(|(at, _)| *at == frame)
        .map_or_else(Requests::default, |(_, aim)| Requests {
            fire: true,
            aim_to: Some(*aim),
            ..Requests::default()
        })
}

#[cfg(test)]
mod tests;
