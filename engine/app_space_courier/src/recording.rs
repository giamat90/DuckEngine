//! What a file written by `--record` holds: the flight of the practice (a [`Replay`]), or a
//! delivery (card 9-177): the mission and the thrust that were chosen, then the replay of the
//! docking. The delivery is not in the replay itself, because a replay has no mission, so the
//! delivery file puts two lines in front of it:
//!
//! ```text
//! duck-courier-delivery 1
//! mission 2
//! thrust 1
//! duck-courier-replay 1
//! ...
//! ```
//!
//! The text is read from disk, so it is checked like a replay: the size limit, canonical numbers,
//! a mission and a thrust that exist, nothing left over.

use crate::delivery::MISSIONS;
use crate::game::THRUSTS;
use crate::replay::{HEADER, MAX_FILE_BYTES, ParseError, Replay, parse_u32, single};
use core::fmt;

/// The first line of a delivery file.
pub const DELIVERY_HEADER: &str = "duck-courier-delivery";
/// The version of the delivery text this code writes and reads.
pub const DELIVERY_VERSION: u32 = 1;

/// A recorded delivery: its choices and the docking flight.
#[derive(Clone, Debug, PartialEq)]
pub struct DeliveryReplay {
    /// The number of the mission in [`MISSIONS`].
    pub mission: usize,
    /// The number of the thrust in [`THRUSTS`].
    pub thrust: usize,
    /// The docking flight (no steps, and the hash zero, for a trip that was late).
    pub replay: Replay,
}

/// A file a run can play back.
#[derive(Clone, Debug, PartialEq)]
pub enum Recording {
    /// The astronaut's flight of the practice.
    Flight(Replay),
    /// A delivery.
    Delivery(DeliveryReplay),
}

impl fmt::Display for DeliveryReplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{DELIVERY_HEADER} {DELIVERY_VERSION}")?;
        writeln!(f, "mission {}", self.mission)?;
        writeln!(f, "thrust {}", self.thrust)?;
        write!(f, "{}", self.replay)
    }
}

/// The number on the line `key`, below `limit`.
fn choice(line: Option<&str>, key: &str, limit: usize) -> Result<usize, ParseError> {
    let value = parse_u32(Some(&single(line, key)?))?;
    usize::try_from(value)
        .ok()
        .filter(|n| *n < limit)
        .ok_or(ParseError::Choice)
}

impl Recording {
    /// The text of the recording.
    #[must_use]
    pub fn to_text(&self) -> String {
        match self {
            Self::Flight(replay) => replay.to_text(),
            Self::Delivery(delivery) => delivery.to_string(),
        }
    }

    /// Reads a recording from `text`: a delivery file when its first line says so, else a flight.
    ///
    /// # Errors
    /// [`ParseError`] for anything that is not exactly a file this code could have written.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        if text.len() > MAX_FILE_BYTES {
            return Err(ParseError::TooLong);
        }
        if !text.starts_with(DELIVERY_HEADER) {
            return Replay::parse(text).map(Self::Flight);
        }
        let mut lines = text.splitn(4, '\n');
        let mut head = lines.next().unwrap_or("").split_whitespace();
        if head.next() != Some(DELIVERY_HEADER) {
            return Err(ParseError::Header);
        }
        if parse_u32(head.next())? != DELIVERY_VERSION || head.next().is_some() {
            return Err(ParseError::Version);
        }
        let mission = choice(lines.next(), "mission", MISSIONS.len())?;
        let thrust = choice(lines.next(), "thrust", THRUSTS.len())?;
        let rest = lines.next().unwrap_or("");
        if !rest.starts_with(HEADER) {
            return Err(ParseError::Header);
        }
        Ok(Self::Delivery(DeliveryReplay {
            mission,
            thrust,
            replay: Replay::parse(rest)?,
        }))
    }
}
