//! The command line: `app_demolition [--frames N] [--level N] [--null] [--vulkan] [--script] [--record FILE] [--replay FILE] [--no-sound]`.

use crate::level::Outcome as GameResult;
use crate::replay::Verdict;
use core::fmt;
use std::path::PathBuf;

pub use app_sandbox3d::cli::{
    EXIT_FAILED, EXIT_NO_DEVICE, EXIT_OK, EXIT_USAGE, MAX_FRAMES, Outcome, RunError,
};

/// The usage line.
pub const USAGE: &str = "usage: app_demolition [--frames N] [--level N] [--null] [--vulkan] [--script] [--record FILE] [--replay FILE] [--no-sound]  (--level: start on level N, counted from 1, not with --replay (a replay brings its own); --null: no window, needs --frames or --replay; --vulkan: draw with Vulkan 1.3 instead of OpenGL 4.5; --script: fire the scripted shots, one physics step per frame, and ignore the keyboard; --record: write the game, its shots and its final state hash, to FILE when the run ends; --replay: play a recorded game one physics step per frame, check it ends on the recorded hash and exit with code 1 if not; not with --script, --record or --frames; --no-sound: no sound, which is otherwise played on the default device, or mixed in the program with --null)";

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Args {
    /// Stop after this many frames.
    pub frames: Option<u32>,
    /// Draw on the Null device, with no window.
    pub null: bool,
    /// Draw with Vulkan instead of OpenGL.
    pub vulkan: bool,
    /// Start on this level, counted from one.
    pub level: Option<u32>,
    /// Play the scripted shots.
    pub script: bool,
    /// Write the game to this file when the run ends.
    pub record: Option<PathBuf>,
    /// Play the game recorded in this file and check its final hash.
    pub replay: Option<PathBuf>,
    /// Whether to play sound.
    pub sound: SoundSetting,
}

/// Whether the run plays sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SoundSetting {
    /// Play it (the default).
    #[default]
    On,
    /// `--no-sound`.
    Off,
}

/// Why the command line was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgsError {
    /// A flag that is not known.
    Unknown(String),
    /// `--frames` without a value.
    MissingValue,
    /// `--frames` with something that is not a count.
    BadValue(String),
    /// `--level` with something that is not a level there is.
    BadLevel(String),
    /// `--null` without `--frames`.
    NullNeedsFrames,
    /// `--vulkan` with `--null`.
    VulkanWithNull,
    /// `--record` or `--replay` without a file name.
    MissingPath(&'static str),
    /// `--replay` with `--script`, `--record` or `--frames`.
    ReplayAlone,
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(flag) => write!(f, "unknown argument `{flag}`"),
            Self::MissingValue => f.write_str("`--frames` needs a value"),
            Self::BadValue(value) => {
                write!(
                    f,
                    "`--frames {value}`: a whole number from 1 to {MAX_FRAMES}"
                )
            }
            Self::BadLevel(value) => write!(
                f,
                "`--level {value}`: a whole number from 1 to {}",
                crate::level::LEVELS.len()
            ),
            Self::NullNeedsFrames => f.write_str("`--null` needs `--frames N`"),
            Self::VulkanWithNull => f.write_str("`--vulkan` cannot be combined with `--null`"),
            Self::MissingPath(flag) => write!(f, "`{flag}` needs a file name"),
            Self::ReplayAlone => f.write_str(
                "`--replay` cannot be combined with `--script`, `--record`, `--frames` or `--level`",
            ),
        }
    }
}

impl std::error::Error for ArgsError {}

/// The level after `--level`, from 1 to the number of levels.
fn level_value(value: Option<String>) -> Result<u32, ArgsError> {
    let value = value.ok_or(ArgsError::MissingValue)?;
    match value.parse::<u32>() {
        Ok(n)
            if usize::try_from(n).is_ok_and(|n| (1..=crate::level::LEVELS.len()).contains(&n)) =>
        {
            Ok(n)
        }
        _ => Err(ArgsError::BadLevel(value)),
    }
}

fn frames_value(value: Option<String>) -> Result<u32, ArgsError> {
    let value = value.ok_or(ArgsError::MissingValue)?;
    match value.parse::<u32>() {
        Ok(n) if (1..=MAX_FRAMES).contains(&n) => Ok(n),
        _ => Err(ArgsError::BadValue(value)),
    }
}

/// The file name after `flag`.
fn path_value(value: Option<String>, flag: &'static str) -> Result<PathBuf, ArgsError> {
    value
        .filter(|name| !name.is_empty())
        .map(PathBuf::from)
        .ok_or(ArgsError::MissingPath(flag))
}

impl Args {
    /// Reads the arguments (without the program name).
    ///
    /// # Errors
    /// [`ArgsError`] for a flag or a value that is not accepted.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, ArgsError> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--frames" => parsed.frames = Some(frames_value(args.next())?),
                "--level" => parsed.level = Some(level_value(args.next())?),
                "--null" => parsed.null = true,
                "--vulkan" => parsed.vulkan = true,
                "--script" => parsed.script = true,
                "--no-sound" => parsed.sound = SoundSetting::Off,
                "--record" => parsed.record = Some(path_value(args.next(), "--record")?),
                "--replay" => parsed.replay = Some(path_value(args.next(), "--replay")?),
                _ => return Err(ArgsError::Unknown(flag)),
            }
        }
        if parsed.replay.is_some()
            && (parsed.script
                || parsed.record.is_some()
                || parsed.frames.is_some()
                || parsed.level.is_some())
        {
            return Err(ArgsError::ReplayAlone);
        }
        if parsed.null && parsed.frames.is_none() && parsed.replay.is_none() {
            return Err(ArgsError::NullNeedsFrames);
        }
        if parsed.null && parsed.vulkan {
            return Err(ArgsError::VulkanWithNull);
        }
        Ok(parsed)
    }
}

/// What a run did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// Frames drawn.
    pub frames: u32,
    /// The hash of the physics state at the end.
    pub state_hash: u64,
    /// Mean wall time of a frame's own work (game, physics, drawing: not the wait between frames),
    /// in milliseconds; zero when no frame was drawn. Report only.
    pub mean_cpu_ms: f64,
    /// What a replay found at its end; `None` when the run was not a replay.
    pub verdict: Option<Verdict>,
    /// What became of the sound.
    pub sound: SoundReport,
    /// How the game stood at the end.
    pub standing: Standing,
}

/// How a game stood at the end of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    /// The level, from zero.
    pub level: usize,
    /// Its name.
    pub name: &'static str,
    /// Won, lost or still being played.
    pub result: GameResult,
    /// Boxes down, and the boxes that win.
    pub down: (u32, u32),
}

impl fmt::Display for Standing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "level {} {}: {}, {}/{} boxes down",
            self.level + 1,
            self.name,
            self.result,
            self.down.0,
            self.down.1
        )
    }
}

/// What became of the sound of a run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundReport {
    /// No sound was asked for (`--no-sound`).
    Off,
    /// A sound was asked for and the device could not be used (there is none, or it would not
    /// open or start); the game ran without.
    Unavailable,
    /// Mixed in the program, no device: the loudest sample of the run.
    Mixed {
        /// Loudest sample, 0 to 1.
        peak: f32,
        /// Impacts the engine refused (no free voice, a full queue): lost, not retried.
        refused: u32,
    },
    /// Played on the device: what it counted.
    Device {
        /// Times the device called the mixer.
        callbacks: u64,
        /// Underruns the adapter saw.
        underruns: u64,
        /// Impacts the engine refused (no free voice, a full queue): lost, not retried.
        refused: u32,
    },
}

impl fmt::Display for SoundReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("sound off"),
            Self::Unavailable => f.write_str("sound off: no usable sound device"),
            Self::Mixed { peak, refused } => {
                write!(
                    f,
                    "sound mixed, loudest sample {peak:.3}, {refused} refused"
                )
            }
            Self::Device {
                callbacks,
                underruns,
                refused,
            } => write!(
                f,
                "sound on the device, {callbacks} callbacks, {underruns} underruns, {refused} refused"
            ),
        }
    }
}

/// Reads the arguments, runs `run` and turns the result into an exit code and a message.
pub fn execute<I, F>(args: I, run: F) -> Outcome
where
    I: IntoIterator<Item = String>,
    F: FnOnce(&Args) -> Result<Report, RunError>,
{
    let args = match Args::parse(args) {
        Ok(args) => args,
        Err(error) => {
            return Outcome {
                code: EXIT_USAGE,
                message: format!("error: {error}\n{USAGE}"),
            };
        }
    };
    match run(&args) {
        Ok(report) => finished(&report),
        Err(error) => Outcome {
            code: match error {
                RunError::NoDevice(_) => EXIT_NO_DEVICE,
                RunError::Failed(_) => EXIT_FAILED,
            },
            message: error.to_string(),
        },
    }
}

/// The outcome of a run that ended: a replay that ended on another hash is a failure.
fn finished(report: &Report) -> Outcome {
    let mut message = format!(
        "drew {} frames, state hash {:016x}, mean CPU frame {:.2} ms, {}\n{}",
        report.frames, report.state_hash, report.mean_cpu_ms, report.sound, report.standing
    );
    let mut code = EXIT_OK;
    if let Some(verdict) = report.verdict {
        message = format!("{verdict}\n{message}");
        if !verdict.agrees() {
            code = EXIT_FAILED;
        }
    }
    Outcome { code, message }
}

#[cfg(test)]
mod tests;
