//! The game clock and its time compression: game seconds that pass faster than real ones.

use core::fmt;

/// The rates of the compression keys 1 to 5: game seconds per real second (1 s, 1 min, 1 h,
/// 1 day, 1 week a second).
pub const LEVELS: [f64; 5] = [1.0, 60.0, 3600.0, 86_400.0, 604_800.0];
/// Seconds in a day.
pub const DAY: f64 = 86_400.0;

/// The last game time, seconds: 2050-01-01, the end of the dates the ephemeris knows. The clock
/// stops there.
pub const END_SECONDS: f64 = crate::ephemeris::LAST_SECONDS;

/// Game time since the start of the game and the rate it runs at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameClock {
    seconds: f64,
    level: usize,
}

impl Default for GameClock {
    fn default() -> Self {
        Self::new()
    }
}

impl GameClock {
    /// A clock at time zero running in real time.
    #[must_use]
    pub fn new() -> Self {
        Self {
            seconds: 0.0,
            level: 0,
        }
    }

    /// A clock at `seconds` since J2000.0 (a time that is not a number, or past the end, is the
    /// end of the game) running in real time.
    #[must_use]
    pub fn at(seconds: f64) -> Self {
        Self {
            seconds: if seconds.is_nan() {
                END_SECONDS
            } else {
                seconds.min(END_SECONDS)
            },
            level: 0,
        }
    }

    /// Game seconds since the start.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// Game days since the start.
    #[must_use]
    pub fn days(&self) -> f64 {
        self.seconds / DAY
    }

    /// The rate: game seconds per real second.
    #[must_use]
    pub fn rate(&self) -> f64 {
        LEVELS.get(self.level).copied().unwrap_or(1.0)
    }

    /// Takes the rate of level `level` (from zero); `false`, and no change, for a level there is
    /// not.
    pub fn set_level(&mut self, level: usize) -> bool {
        let there = level < LEVELS.len();
        if there {
            self.level = level;
        }
        there
    }

    /// Lets `real_seconds` pass; a negative or not finite time changes nothing.
    pub fn advance(&mut self, real_seconds: f64) {
        if real_seconds.is_finite() && real_seconds >= 0.0 {
            self.seconds = (self.seconds + real_seconds * self.rate()).min(END_SECONDS);
        }
    }
}

impl fmt::Display for GameClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DAY {:.1}", self.days())
    }
}
