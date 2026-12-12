//! The command line: `app_demolition [--frames N] [--null] [--vulkan] [--script]`.

use core::fmt;

pub use app_sandbox3d::cli::{
    EXIT_FAILED, EXIT_NO_DEVICE, EXIT_OK, EXIT_USAGE, MAX_FRAMES, Outcome, RunError,
};

/// The usage line.
pub const USAGE: &str = "usage: app_demolition [--frames N] [--null] [--vulkan] [--script]  (--null: no window, needs --frames; --vulkan: draw with Vulkan 1.3 instead of OpenGL 4.5; --script: fire the scripted shots, one physics step per frame, and ignore the keyboard)";

/// What the command line asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Args {
    /// Stop after this many frames.
    pub frames: Option<u32>,
    /// Draw on the Null device, with no window.
    pub null: bool,
    /// Draw with Vulkan instead of OpenGL.
    pub vulkan: bool,
    /// Play the scripted shots.
    pub script: bool,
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
    /// `--null` without `--frames`.
    NullNeedsFrames,
    /// `--vulkan` with `--null`.
    VulkanWithNull,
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
            Self::NullNeedsFrames => f.write_str("`--null` needs `--frames N`"),
            Self::VulkanWithNull => f.write_str("`--vulkan` cannot be combined with `--null`"),
        }
    }
}

impl std::error::Error for ArgsError {}

fn frames_value(value: Option<String>) -> Result<u32, ArgsError> {
    let value = value.ok_or(ArgsError::MissingValue)?;
    match value.parse::<u32>() {
        Ok(n) if (1..=MAX_FRAMES).contains(&n) => Ok(n),
        _ => Err(ArgsError::BadValue(value)),
    }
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
                "--null" => parsed.null = true,
                "--vulkan" => parsed.vulkan = true,
                "--script" => parsed.script = true,
                _ => return Err(ArgsError::Unknown(flag)),
            }
        }
        if parsed.null && parsed.frames.is_none() {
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
        Ok(report) => Outcome {
            code: EXIT_OK,
            message: format!(
                "drew {} frames, state hash {:016x}, mean CPU frame {:.2} ms",
                report.frames, report.state_hash, report.mean_cpu_ms
            ),
        },
        Err(error) => Outcome {
            code: match error {
                RunError::NoDevice(_) => EXIT_NO_DEVICE,
                RunError::Failed(_) => EXIT_FAILED,
            },
            message: error.to_string(),
        },
    }
}

#[cfg(test)]
mod tests;
