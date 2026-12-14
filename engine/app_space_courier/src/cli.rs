//! The command line: `app_space_courier [--frames N] [--null] [--vulkan] [--demo] [--practice] [--record FILE] [--replay FILE]`.

use crate::delivery::{Loss, Verdict as Delivery};
use crate::eva::Outcome as Flight;
use crate::replay::Verdict;
use core::fmt;
use std::path::PathBuf;

pub use app_sandbox3d::cli::{
    EXIT_FAILED, EXIT_NO_DEVICE, EXIT_OK, EXIT_USAGE, MAX_FRAMES, RunError,
};

/// The usage line.
pub const USAGE: &str = "usage: app_space_courier [--frames N] [--null] [--vulkan] [--demo] [--practice] [--record FILE] [--replay FILE] [--maps DIR]  (the window plays the deliveries: choose a mission and a thrust, watch the transit, dock; --practice: fly the astronaut alone with the map, no deliveries (the window only: ignored with --null and --demo); --null: no window, needs --frames or --replay, and flies the scripted demo; --record: write the flight since the last reset, or the delivery since its arrival with its mission and thrust (the key changes and the final state hash), to FILE when the run ends; --replay: play a recorded flight one physics step per frame, check it ends on the recorded hash and exit with code 1 if not; not with --demo, --record or --frames; --vulkan: draw with Vulkan 1.3 instead of OpenGL 4.5; --demo: the astronaut flies the scripted demo, not the keyboard; --maps: where the real maps of the Earth, the Moon and Mars are looked for as earth.dtex, moon.dtex and mars.dtex, default assets-cache/maps, made by tools/imagery; a body without a good file keeps its test picture)";

/// What the window plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Play {
    /// The deliveries: choose a mission, transit, docking, verdict.
    #[default]
    Deliveries,
    /// The astronaut alone with the map, no deliveries.
    Practice,
}

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Args {
    /// Stop after this many frames.
    pub frames: Option<u32>,
    /// Draw on the Null device, with no window.
    pub null: bool,
    /// Draw with Vulkan instead of OpenGL.
    pub vulkan: bool,
    /// Fly the scripted demo, not the keyboard.
    pub demo: bool,
    /// What the window plays.
    pub play: Play,
    /// Write the flight to this file when the run ends.
    pub record: Option<PathBuf>,
    /// Play the flight recorded in this file and check its final hash.
    pub replay: Option<PathBuf>,
    /// Look for the map files of the bodies in this folder (default `assets-cache/maps`).
    pub maps: Option<PathBuf>,
}

/// Why the command line was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArgsError {
    /// A flag that is not known.
    Unknown(String),
    /// `--frames` without a value.
    MissingValue,
    /// A `--frames` value that is not a whole number from 1 to [`MAX_FRAMES`].
    BadValue(String),
    /// `--null` without `--frames`.
    NullNeedsFrames,
    /// `--vulkan` together with `--null`.
    VulkanWithNull,
    /// `--record`, `--replay` or `--maps` without a file or folder name.
    MissingPath(&'static str),
    /// `--replay` with `--demo`, `--record` or `--frames`.
    ReplayAlone,
}

impl fmt::Display for ArgsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(flag) => write!(f, "unknown argument `{flag}`"),
            Self::MissingValue => f.write_str("`--frames` needs a value"),
            Self::BadValue(value) => write!(
                f,
                "`--frames {value}`: a whole number from 1 to {MAX_FRAMES}"
            ),
            Self::NullNeedsFrames => f.write_str("`--null` needs `--frames N` or `--replay FILE`"),
            Self::VulkanWithNull => f.write_str("`--vulkan` cannot be combined with `--null`"),
            Self::MissingPath(flag) => write!(f, "`{flag}` needs a file name"),
            Self::ReplayAlone => {
                f.write_str("`--replay` cannot be combined with `--demo`, `--record` or `--frames`")
            }
        }
    }
}

impl std::error::Error for ArgsError {}

fn path_value(value: Option<String>, flag: &'static str) -> Result<PathBuf, ArgsError> {
    value.map(PathBuf::from).ok_or(ArgsError::MissingPath(flag))
}

fn frames_value(value: Option<String>) -> Result<u32, ArgsError> {
    let value = value.ok_or(ArgsError::MissingValue)?;
    match value.parse::<u32>() {
        Ok(n) if (1..=MAX_FRAMES).contains(&n) => Ok(n),
        _ => Err(ArgsError::BadValue(value)),
    }
}

impl Args {
    /// Parses the arguments after the program name.
    ///
    /// # Errors
    /// [`ArgsError`] for an unknown argument, a missing or bad `--frames` value, `--null`
    /// without `--frames`, or `--null` together with `--vulkan`.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, ArgsError> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--frames" => parsed.frames = Some(frames_value(args.next())?),
                "--null" => parsed.null = true,
                "--vulkan" => parsed.vulkan = true,
                "--demo" => parsed.demo = true,
                "--practice" => parsed.play = Play::Practice,
                "--record" => parsed.record = Some(path_value(args.next(), "--record")?),
                "--replay" => parsed.replay = Some(path_value(args.next(), "--replay")?),
                "--maps" => parsed.maps = Some(path_value(args.next(), "--maps")?),
                _ => return Err(ArgsError::Unknown(flag)),
            }
        }
        if parsed.replay.is_some()
            && (parsed.demo || parsed.record.is_some() || parsed.frames.is_some())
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
    /// Mean wall time of a frame's own work, in milliseconds; zero when no frame was drawn.
    pub mean_cpu_ms: f64,
    /// How the flight stood at the end.
    pub flight: Flight,
    /// Gas left (kg).
    pub gas: f32,
    /// What a replay found at its end; `None` when the run was not a replay.
    pub verdict: Option<Verdict>,
    /// How the delivery ended, when the run played one and it has a verdict.
    pub delivery: Option<Delivery>,
}

/// What the program says and the exit code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The exit code.
    pub code: u8,
    /// The line to print.
    pub message: String,
}

/// Parses `args`, calls `run` with them, and maps the result to an [`Outcome`]. `run` is not
/// called when the arguments are refused.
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
        "drew {} frames, state hash {:016x}, mean CPU frame {:.2} ms, {:?}, gas left {:.2} kg",
        report.frames, report.state_hash, report.mean_cpu_ms, report.flight, report.gas
    );
    if let Some(delivery) = report.delivery {
        message = format!("{}\n{message}", delivery_words(delivery));
    }
    let mut code = EXIT_OK;
    if let Some(verdict) = report.verdict {
        message = format!("{verdict}\n{message}");
        if !verdict.agrees() {
            code = EXIT_FAILED;
        }
    }
    Outcome { code, message }
}

/// How a delivery ended, in a line.
fn delivery_words(delivery: Delivery) -> String {
    match delivery {
        Delivery::Won { points } => format!("delivered, {points:.0} points"),
        Delivery::Lost(Loss::Late) => "not delivered: the trip was too late".to_owned(),
        Delivery::Lost(Loss::Lost) => "not delivered: lost in space".to_owned(),
        Delivery::Lost(Loss::TimedOut) => "not delivered: the docking took too long".to_owned(),
    }
}
