//! Record and replay (card 9-145). A replay is a whole game since its last reset, in a few lines of
//! text: the level, how many physics steps it ran, each shot (the step it was fired at and its aim)
//! and the hash of the physics state at the end. It holds no body states, because the engine is
//! deterministic: the same shots at the same steps give the same hash, on one machine and with any
//! number of workers (across Windows and Linux only with the `cross-platform-determinism` feature).
//!
//! The text is read from disk, so [`Replay::parse`] trusts nothing: a size limit, a limit on the
//! number of steps and shots, every number checked and every aim inside the limits of the cannon.

use crate::aim::Aim;
use crate::controls::Requests;
use crate::level::LEVELS;
use app_sandbox3d::sandbox::STEP_TICKS;
use core::fmt;

/// The first line of a replay file.
pub const HEADER: &str = "duck-demolition-replay";
/// The version of the text this code writes and reads.
pub const VERSION: u32 = 1;
/// The longest text accepted, bytes.
pub const MAX_FILE_BYTES: usize = 4096;
/// The most physics steps a replay may hold: 16 640 s at 60 Hz.
pub const MAX_STEPS: u64 = 1_000_000;

/// One shot: the number of physics steps run when it was fired, and the aim it was fired with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Steps run since the start of the game when the shot was fired.
    pub step: u64,
    /// Where the cannon pointed and how hard it shot.
    pub aim: Aim,
}

/// A recorded game.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    /// The level, from zero: an index into [`LEVELS`].
    pub level: u32,
    /// Physics steps the game ran.
    pub steps: u64,
    /// The shots, in the order they were fired.
    pub shots: Vec<Shot>,
    /// The state hash of the physics world at the end.
    pub hash: u64,
}

/// Why a text is not a replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The first line is not the header.
    Header,
    /// The version is not [`VERSION`].
    Version,
    /// The level does not exist.
    Level,
    /// A number is missing, malformed or has the wrong form.
    Number,
    /// The text or the step count is longer than allowed.
    TooLong,
    /// An aim is not a number or is outside the limits of the cannon.
    Aim,
    /// A shot is out of order or after the last step.
    Order,
    /// More shots than a level has.
    TooManyShots,
    /// A line is missing.
    Missing,
    /// A line that does not belong.
    Extra,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Header => "not a demolition replay (the first line is wrong)",
            Self::Version => "a replay of another version",
            Self::Level => "a level that does not exist",
            Self::Number => "a number is missing or malformed",
            Self::TooLong => "longer than a replay can be",
            Self::Aim => "an aim that is not a number or outside the limits of the cannon",
            Self::Order => "shots out of order or after the last step",
            Self::TooManyShots => "more shots than a level has",
            Self::Missing => "a line is missing",
            Self::Extra => "a line that does not belong",
        })
    }
}

impl std::error::Error for ParseError {}

/// The bits of an `f32`, as eight hexadecimal digits: exact, whatever the platform prints.
fn hex(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

fn parse_hex_f32(word: &str) -> Result<f32, ParseError> {
    if word.len() != 8 || !word.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseError::Aim);
    }
    u32::from_str_radix(word, 16)
        .map(f32::from_bits)
        .map_err(|_| ParseError::Aim)
}

fn parse_u64(word: Option<&str>) -> Result<u64, ParseError> {
    let word = word.ok_or(ParseError::Number)?;
    let canonical = !word.is_empty()
        && word.bytes().all(|b| b.is_ascii_digit())
        && (word == "0" || !word.starts_with('0'));
    if !canonical {
        return Err(ParseError::Number);
    }
    word.parse().map_err(|_| ParseError::Number)
}

/// The one word after `key` on a line; a line with more or fewer words is refused.
fn single(line: Option<&str>, key: &str) -> Result<String, ParseError> {
    let mut words = fields(line, key)?;
    let word = words.next().ok_or(ParseError::Number)?;
    if words.next().is_some() {
        return Err(ParseError::Extra);
    }
    Ok(word.to_owned())
}

/// The words of the line that starts with `key`, after the key; the line must have exactly that
/// key first.
fn fields<'a>(
    line: Option<&'a str>,
    key: &str,
) -> Result<std::str::SplitWhitespace<'a>, ParseError> {
    let mut words = line.ok_or(ParseError::Missing)?.split_whitespace();
    if words.next() == Some(key) {
        Ok(words)
    } else {
        Err(ParseError::Missing)
    }
}

/// An aim read from three hexadecimal words, every one inside the cannon's limits exactly.
fn parse_aim(words: &mut std::str::SplitWhitespace<'_>) -> Result<Aim, ParseError> {
    let mut next = || parse_hex_f32(words.next().ok_or(ParseError::Aim)?);
    let (yaw, pitch, power) = (next()?, next()?, next()?);
    let aim = Aim::new(yaw, pitch, power);
    let same = |a: f32, b: f32| a.to_bits() == b.to_bits();
    if same(aim.yaw(), yaw) && same(aim.pitch(), pitch) && same(aim.power(), power) {
        Ok(aim)
    } else {
        Err(ParseError::Aim)
    }
}

/// A hash: exactly sixteen hexadecimal digits.
fn parse_hash(word: &str) -> Result<u64, ParseError> {
    if word.len() != 16 || !word.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseError::Number);
    }
    u64::from_str_radix(word, 16).map_err(|_| ParseError::Number)
}

/// One `shot` line, whose step may be at most `steps`.
fn parse_shot(line: Option<&str>, steps: u64) -> Result<Shot, ParseError> {
    let mut words = fields(line, "shot")?;
    let step = parse_u64(words.next())?;
    let aim = parse_aim(&mut words)?;
    if words.next().is_some() {
        return Err(ParseError::Extra);
    }
    if step > steps {
        return Err(ParseError::Order);
    }
    Ok(Shot { step, aim })
}

/// Whether `next` may follow `shots` in a level with `most` shots: in order, and not more than
/// the level has.
fn check_next(shots: &[Shot], next: &Shot, most: u32) -> Result<(), ParseError> {
    if shots.last().is_some_and(|last| last.step > next.step) {
        return Err(ParseError::Order);
    }
    if shots.len() >= usize::try_from(most).unwrap_or(usize::MAX) {
        return Err(ParseError::TooManyShots);
    }
    Ok(())
}

impl fmt::Display for Replay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{HEADER} {VERSION}")?;
        writeln!(f, "level {}", self.level)?;
        writeln!(f, "steps {}", self.steps)?;
        for shot in &self.shots {
            writeln!(
                f,
                "shot {} {} {} {}",
                shot.step,
                hex(shot.aim.yaw()),
                hex(shot.aim.pitch()),
                hex(shot.aim.power())
            )?;
        }
        writeln!(f, "hash {:016x}", self.hash)
    }
}

impl Replay {
    /// The text of the replay.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.to_string()
    }

    /// Reads a replay from `text`.
    ///
    /// # Errors
    /// [`ParseError`] for anything that is not exactly a replay this code could have written.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        if text.len() > MAX_FILE_BYTES {
            return Err(ParseError::TooLong);
        }
        let mut lines = text.lines();
        let mut head = lines.next().unwrap_or("").split_whitespace();
        if head.next() != Some(HEADER) {
            return Err(ParseError::Header);
        }
        if parse_u64(head.next())? != u64::from(VERSION) || head.next().is_some() {
            return Err(ParseError::Version);
        }
        let level = parse_u64(Some(&single(lines.next(), "level")?))?;
        let (level, most) = usize::try_from(level)
            .ok()
            .and_then(|n| LEVELS.get(n).map(|l| (n, l.shots)))
            .ok_or(ParseError::Level)?;
        let steps = parse_u64(Some(&single(lines.next(), "steps")?))?;
        if steps > MAX_STEPS {
            return Err(ParseError::TooLong);
        }
        let mut rest = lines.peekable();
        let mut shots = Vec::new();
        while rest.peek().is_some_and(|line| line.starts_with("shot")) {
            let shot = parse_shot(rest.next(), steps)?;
            check_next(&shots, &shot, most)?;
            shots.push(shot);
        }
        let hash = parse_hash(&single(rest.next(), "hash")?)?;
        if rest.next().is_some() {
            return Err(ParseError::Extra);
        }
        Ok(Self {
            level: u32::try_from(level).unwrap_or(u32::MAX),
            steps,
            shots,
            hash,
        })
    }
}

/// What a replay found at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// Steps the replay was meant to run, and ran.
    pub steps: (u64, u64),
    /// The hash the replay carries, and the one the game reached.
    pub hash: (u64, u64),
}

impl Verdict {
    /// True when the replay ran as many steps as recorded and ended on the recorded hash.
    #[must_use]
    pub fn agrees(&self) -> bool {
        self.steps.0 == self.steps.1 && self.hash.0 == self.hash.1
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.agrees() {
            write!(
                f,
                "replay ok: {} steps, state hash {:016x}",
                self.steps.1, self.hash.1
            )
        } else {
            write!(
                f,
                "replay differs: recorded {} steps and hash {:016x}, got {} steps and hash {:016x}",
                self.steps.0, self.hash.0, self.steps.1, self.hash.1
            )
        }
    }
}

/// Feeds a replay to a game, a frame at a time.
#[derive(Clone, Debug)]
pub struct Player {
    replay: Replay,
    next: usize,
}

impl Player {
    /// A player at the start of `replay`.
    #[must_use]
    pub fn new(replay: Replay) -> Self {
        Self { replay, next: 0 }
    }

    /// Whether every shot was fired and every step run, given `steps` steps run so far.
    #[must_use]
    pub fn finished(&self, steps: u64) -> bool {
        self.next >= self.replay.shots.len() && steps >= self.replay.steps
    }

    /// The next frame, given `steps` physics steps run so far: a frame of no time that fires the
    /// next shot when it is due (so two shots at one step are two frames), otherwise a frame of
    /// exactly one physics step. `None` when the replay is over.
    pub fn next_frame(&mut self, steps: u64) -> Option<(Requests, u64)> {
        if let Some(shot) = self.replay.shots.get(self.next)
            && shot.step <= steps
        {
            self.next += 1;
            let requests = Requests {
                fire: true,
                aim_to: Some(shot.aim),
                ..Requests::default()
            };
            return Some((requests, 0));
        }
        if steps >= self.replay.steps {
            return None;
        }
        Some((Requests::default(), STEP_TICKS))
    }

    /// What the replay found, given the steps run and the hash the game ended on.
    #[must_use]
    pub fn verdict(&self, steps: u64, hash: u64) -> Verdict {
        Verdict {
            steps: (self.replay.steps, steps),
            hash: (self.replay.hash, hash),
        }
    }
}

#[cfg(test)]
mod tests;
