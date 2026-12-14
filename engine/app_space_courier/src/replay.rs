//! Record and replay (card 9-169). A replay is a whole flight since its last reset, in a few lines
//! of text: how many physics steps it ran, every change of the thruster keys and every switch of
//! the attitude hold with the step it happened at, and the hash of the physics state at the end.
//! It holds no body states, because the engine is deterministic: the same keys at the same steps
//! give the same hash, on one machine and with any number of workers.
//!
//! The text is read from disk, so [`Replay::parse`] trusts nothing: a size limit, a limit on the
//! number of steps and events, every number checked and every key one of -1, 0 and 1.

use crate::thrusters::Keys;
use core::fmt;

/// The first line of a replay file.
pub const HEADER: &str = "duck-courier-replay";
/// The version of the text this code writes and reads.
pub const VERSION: u32 = 1;
/// The longest text accepted, bytes.
pub const MAX_FILE_BYTES: usize = 65_536;
/// The most physics steps a replay may hold: 16 640 s at 60 Hz.
pub const MAX_REPLAY_STEPS: u32 = 1_000_000;
/// The most events (key changes and hold switches) a replay may hold.
pub const MAX_EVENTS: usize = 2048;

/// Something the pilot did, with the number of physics steps run when it happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// The thruster keys held changed to `keys` before step `step` ran.
    Keys {
        /// Steps run when the keys changed.
        step: u32,
        /// The keys held from then on.
        keys: Keys,
    },
    /// The attitude hold was switched before step `step` ran.
    Hold {
        /// Steps run when it was switched.
        step: u32,
    },
}

impl Event {
    /// The step the event happened at.
    #[must_use]
    pub fn step(&self) -> u32 {
        match self {
            Self::Keys { step, .. } | Self::Hold { step } => *step,
        }
    }
}

/// A recorded flight.
#[derive(Clone, Debug, PartialEq)]
pub struct Replay {
    /// Physics steps the flight ran.
    pub steps: u32,
    /// What the pilot did, in order.
    pub events: Vec<Event>,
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
    /// A number is missing, malformed or has the wrong form.
    Number,
    /// The text or the step count is longer than allowed.
    TooLong,
    /// A key that is not -1, 0 or 1, or a `keys` line without its six keys.
    Keys,
    /// An event out of order or after the last step.
    Order,
    /// More events than a replay may hold.
    TooManyEvents,
    /// A line is missing.
    Missing,
    /// A line, or a word, that does not belong.
    Extra,
    /// A mission or a thrust that does not exist.
    Choice,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Header => "not a space courier replay (the first line is wrong)",
            Self::Version => "a replay of another version",
            Self::Number => "a number is missing or malformed",
            Self::TooLong => "longer than a replay can be",
            Self::Keys => "a key that is not -1, 0 or 1, or six keys are not there",
            Self::Order => "events out of order or after the last step",
            Self::TooManyEvents => "more events than a replay can hold",
            Self::Missing => "a line is missing",
            Self::Extra => "a line or a word that does not belong",
            Self::Choice => "a mission or a thrust that does not exist",
        })
    }
}

impl std::error::Error for ParseError {}

pub(crate) fn parse_u32(word: Option<&str>) -> Result<u32, ParseError> {
    let word = word.ok_or(ParseError::Number)?;
    let canonical = !word.is_empty()
        && word.bytes().all(|b| b.is_ascii_digit())
        && (word == "0" || !word.starts_with('0'));
    if !canonical {
        return Err(ParseError::Number);
    }
    word.parse().map_err(|_| ParseError::Number)
}

fn parse_key(word: Option<&str>) -> Result<i8, ParseError> {
    match word {
        Some("-1") => Ok(-1),
        Some("0") => Ok(0),
        Some("1") => Ok(1),
        _ => Err(ParseError::Keys),
    }
}

/// A hash: exactly sixteen hexadecimal digits.
fn parse_hash(word: &str) -> Result<u64, ParseError> {
    if word.len() != 16 || !word.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ParseError::Number);
    }
    u64::from_str_radix(word, 16).map_err(|_| ParseError::Number)
}

/// The words of the line that starts with `key`, after the key.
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

/// The one word after `key` on a line; a line with more or fewer words is refused.
pub(crate) fn single(line: Option<&str>, key: &str) -> Result<String, ParseError> {
    let mut words = fields(line, key)?;
    let word = words.next().ok_or(ParseError::Number)?;
    if words.next().is_some() {
        return Err(ParseError::Extra);
    }
    Ok(word.to_owned())
}

/// Three keys from the words, in order.
fn parse_axes(words: &mut std::str::SplitWhitespace<'_>) -> Result<[i8; 3], ParseError> {
    Ok([
        parse_key(words.next())?,
        parse_key(words.next())?,
        parse_key(words.next())?,
    ])
}

/// One `keys` or `hold` line.
fn parse_event(line: &str) -> Result<Event, ParseError> {
    let mut words = line.split_whitespace();
    let kind = words.next();
    let step = parse_u32(words.next())?;
    let event = if kind == Some("keys") {
        let push = parse_axes(&mut words)?;
        let turn = parse_axes(&mut words)?;
        Event::Keys {
            step,
            keys: Keys { push, turn },
        }
    } else {
        Event::Hold { step }
    };
    if words.next().is_some() {
        return Err(ParseError::Extra);
    }
    Ok(event)
}

/// Whether `line` is an event line (the lines between the step count and the hash).
fn is_event(line: &str) -> bool {
    matches!(line.split_whitespace().next(), Some("keys" | "hold"))
}

/// Whether `next` may follow `events` in a replay of `steps` steps: in order, not after the last
/// step, and not more than a replay may hold.
fn check_next(events: &[Event], next: &Event, steps: u32) -> Result<(), ParseError> {
    if next.step() > steps || events.last().is_some_and(|last| last.step() > next.step()) {
        return Err(ParseError::Order);
    }
    if events.len() >= MAX_EVENTS {
        return Err(ParseError::TooManyEvents);
    }
    Ok(())
}

impl fmt::Display for Replay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{HEADER} {VERSION}")?;
        writeln!(f, "steps {}", self.steps)?;
        for event in &self.events {
            match event {
                Event::Keys { step, keys } => writeln!(
                    f,
                    "keys {step} {} {} {} {} {} {}",
                    keys.push[0],
                    keys.push[1],
                    keys.push[2],
                    keys.turn[0],
                    keys.turn[1],
                    keys.turn[2]
                )?,
                Event::Hold { step } => writeln!(f, "hold {step}")?,
            }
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
        if parse_u32(head.next())? != VERSION || head.next().is_some() {
            return Err(ParseError::Version);
        }
        let steps = parse_u32(Some(&single(lines.next(), "steps")?))?;
        if steps > MAX_REPLAY_STEPS {
            return Err(ParseError::TooLong);
        }
        let mut rest = lines.peekable();
        let mut events: Vec<Event> = Vec::new();
        while let Some(line) = rest.next_if(|line| is_event(line)) {
            let event = parse_event(line)?;
            check_next(&events, &event, steps)?;
            events.push(event);
        }
        let hash = parse_hash(&single(rest.next(), "hash")?)?;
        if rest.next().is_some() {
            return Err(ParseError::Extra);
        }
        Ok(Self {
            steps,
            events,
            hash,
        })
    }
}

/// Writes a flight down as it happens.
#[derive(Clone, Debug)]
pub struct Recorder {
    events: Vec<Event>,
    last: Keys,
    overflowed: bool,
}

impl Default for Recorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Recorder {
    /// A recorder of a flight at its start, with room for [`MAX_EVENTS`] events (so recording
    /// never allocates).
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: Vec::with_capacity(MAX_EVENTS),
            last: Keys::default(),
            overflowed: false,
        }
    }

    fn push(&mut self, event: Event) {
        if self.events.len() < MAX_EVENTS {
            self.events.push(event);
        } else {
            self.overflowed = true;
        }
    }

    /// Notes the keys of the physics step about to run as number `step`; only a change is kept.
    pub fn step(&mut self, step: u32, keys: Keys) {
        if keys != self.last {
            self.last = keys;
            self.push(Event::Keys { step, keys });
        }
    }

    /// Notes that the hold was switched when `step` steps had run.
    pub fn hold(&mut self, step: u32) {
        self.push(Event::Hold { step });
    }

    /// Starts over: the flight begins again with no keys held.
    pub fn reset(&mut self) {
        self.events.clear();
        self.last = Keys::default();
        self.overflowed = false;
    }

    /// The flight so far, ended after `steps` steps on state hash `hash`; `None` when it has more
    /// steps or events than a replay can hold.
    #[must_use]
    pub fn replay(&self, steps: u32, hash: u64) -> Option<Replay> {
        if self.overflowed || steps > MAX_REPLAY_STEPS {
            return None;
        }
        Some(Replay {
            steps,
            events: self.events.clone(),
            hash,
        })
    }
}

/// What a replay found at its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// Steps the replay was meant to run, and ran.
    pub steps: (u32, u32),
    /// The hash the replay carries, and the one the flight reached.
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

/// What the replay asks for at one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    /// How many times the hold is switched before the step.
    pub toggles: u32,
    /// The keys of the step, or `None` when every step was run.
    pub keys: Option<Keys>,
}

/// Feeds a replay to a flight, a step at a time.
#[derive(Clone, Debug)]
pub struct Player {
    replay: Replay,
    next: usize,
    keys: Keys,
}

impl Player {
    /// A player at the start of `replay`.
    #[must_use]
    pub fn new(replay: Replay) -> Self {
        Self {
            replay,
            next: 0,
            keys: Keys::default(),
        }
    }

    /// Whether every event was given and every step run, given `steps` steps run so far.
    #[must_use]
    pub fn finished(&self, steps: u32) -> bool {
        self.next >= self.replay.events.len() && steps >= self.replay.steps
    }

    /// The next event, when it is due with `steps` steps run.
    fn due(&self, steps: u32) -> Option<Event> {
        self.replay
            .events
            .get(self.next)
            .copied()
            .filter(|event| event.step() <= steps)
    }

    /// What happens before step number `steps` (that is, with `steps` steps run so far): every
    /// event due is taken in, then the keys to run the step with.
    pub fn advance(&mut self, steps: u32) -> Move {
        let mut toggles = 0;
        while let Some(event) = self.due(steps) {
            match event {
                Event::Keys { keys, .. } => self.keys = keys,
                Event::Hold { .. } => toggles += 1,
            }
            self.next += 1;
        }
        Move {
            toggles,
            keys: (steps < self.replay.steps).then_some(self.keys),
        }
    }

    /// What the replay found, given the steps run and the hash the flight ended on.
    #[must_use]
    pub fn verdict(&self, steps: u32, hash: u64) -> Verdict {
        Verdict {
            steps: (self.replay.steps, steps),
            hash: (self.replay.hash, hash),
        }
    }
}
