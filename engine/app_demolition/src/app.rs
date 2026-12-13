//! The loops that run the game: on the Null device with no window, or in a window on OpenGL or
//! Vulkan. As in the sandbox, everything that decides what happens is in [`crate::session`]; this
//! file only owns the window, the clock and the device.

use crate::cli::{Args, Report, RunError, SoundReport, SoundSetting, Standing};
use crate::replay::{MAX_FILE_BYTES, Replay};
use crate::session::{Session, Source};
use crate::sound::{GameAudio, SetupError, start_on};
use adapter_audio_miniaudio::MiniaudioDevice;
use adapter_render_gl::GlDevice;
use adapter_render_vk::VulkanDevice;
use app_sandbox3d::app::{SizePlan, plan_size, ticks_between};
use app_sandbox3d::renderer::{LIT_GLSL, LIT_SPIRV};
use app_sandbox3d::sandbox::STEP_TICKS;
use app_sprite_sample::app::{EVENT_CAPACITY, FRAME, HEIGHT, Opened, WIDTH, failed, first_size};
use app_sprite_sample::backend::Backend;
use app_sprite_sample::looping::{Step, count_frames};
use assets::dshd::Program;
use audio::device::IAudioDevice;
use platform::window::EventQueue;
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TITLE_GL: &str = "DuckEngine demolition (OpenGL)";
const TITLE_VULKAN: &str = "DuckEngine demolition (Vulkan)";

/// Resources of each kind a Null device holds: one uniform buffer per scene object and the meshes.
const NULL_POOL: u32 = 1024;

/// Milliseconds in a second.
const MS_PER_SECOND: f64 = 1000.0;

/// The shader asset for a graphics API.
fn asset_for(vulkan: bool) -> &'static [u8] {
    if vulkan { LIT_SPIRV } else { LIT_GLSL }
}

/// What a run does besides drawing: where its requests come from, a replay to play, a file to
/// write the game to.
#[derive(Clone, Debug, Default)]
pub struct Job {
    /// Fire the scripted shots.
    pub script: bool,
    /// Start on this level, counted from zero.
    pub level: Option<usize>,
    /// Play this replay instead of taking requests from anywhere else.
    pub replay: Option<Replay>,
    /// Write the game here when the run ends.
    pub record: Option<PathBuf>,
    /// Play no sound.
    pub no_sound: bool,
}

impl Job {
    /// A job of `script` or of the player, nothing else.
    #[must_use]
    pub fn of(script: bool) -> Self {
        Self {
            script,
            ..Self::default()
        }
    }

    fn source(&self) -> Source {
        if self.script {
            Source::Script
        } else {
            Source::Player
        }
    }

    /// A session of this job: a replay, when there is one, starts playing.
    fn session(&self, session: Result<Session, app_sandbox3d::Error>) -> Result<Session, RunError> {
        let mut session = session.map_err(failed)?;
        if let Some(level) = self.level {
            session.select_level(level).map_err(failed)?;
        }
        if let Some(replay) = &self.replay {
            session.start_replay(replay.clone()).map_err(failed)?;
        }
        Ok(session)
    }
}

/// The text of the file at `path`, at most [`MAX_FILE_BYTES`] bytes of it.
fn read_text(path: &Path) -> Result<String, RunError> {
    let named = |what: &str, error: &dyn std::fmt::Display| {
        RunError::Failed(format!("{what} {}: {error}", path.display()))
    };
    let file = std::fs::File::open(path).map_err(|e| named("cannot open", &e))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| named("cannot read", &e))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(RunError::Failed(format!(
            "{}: {}",
            path.display(),
            crate::replay::ParseError::TooLong
        )));
    }
    String::from_utf8(bytes).map_err(|e| named("not text:", &e))
}

/// The replay in the file at `path`.
fn read_replay(path: &Path) -> Result<Replay, RunError> {
    Replay::parse(&read_text(path)?)
        .map_err(|e| RunError::Failed(format!("{}: {e}", path.display())))
}

/// The job the command line asked for; a replay file is read here.
fn job_of(args: &Args) -> Result<Job, RunError> {
    Ok(Job {
        script: args.script,
        level: args
            .level
            .map(|n| usize::try_from(n).map_or(usize::MAX, |n| n.saturating_sub(1))),
        replay: args.replay.as_deref().map(read_replay).transpose()?,
        record: args.record.clone(),
        no_sound: args.sound == SoundSetting::Off,
    })
}

/// The wall time the frames' own work took.
#[derive(Default)]
struct Timing {
    total: Duration,
    frames: u32,
}

impl Timing {
    /// Counts one drawn frame that took `elapsed`.
    fn add(&mut self, elapsed: Duration) {
        self.total += elapsed;
        self.frames += 1;
    }

    /// The mean of the frames counted, in milliseconds; zero for none.
    fn mean_ms(&self) -> f64 {
        if self.frames == 0 {
            0.0
        } else {
            self.total.as_secs_f64() * MS_PER_SECOND / f64::from(self.frames)
        }
    }
}

/// A sound that could not be set up, as the error of the run.
fn sound_failed(error: SetupError) -> RunError {
    RunError::Failed(error.to_string())
}

/// The default sound device, started, and the game's side of its sound.
fn open_sound() -> Result<(GameAudio, MiniaudioDevice), SetupError> {
    let mut device = MiniaudioDevice::new();
    let audio = start_on(&mut device)?;
    Ok((audio, device))
}

/// Stops the sound device, if there is one, and says what it counted; `unheard` when there is
/// none.
fn finish_sound(
    device: Option<&mut MiniaudioDevice>,
    unheard: SoundReport,
    refused: u32,
) -> SoundReport {
    let Some(device) = device else {
        return unheard;
    };
    let status = device.status();
    let _stopped = device.stop();
    SoundReport::Device {
        callbacks: status.callbacks,
        underruns: status.underruns,
        refused,
    }
}

/// The report of a run that ended; the game is written to the file the job names.
fn report(
    frames: u32,
    session: &Session,
    timing: &Timing,
    (job, sound): (&Job, SoundReport),
) -> Result<Report, RunError> {
    if let Some(path) = &job.record {
        std::fs::write(path, session.game().replay().to_text())
            .map_err(|e| RunError::Failed(format!("cannot write {}: {e}", path.display())))?;
    }
    Ok(Report {
        frames,
        state_hash: session.game().state_hash(),
        mean_cpu_ms: timing.mean_ms(),
        verdict: session.verdict(),
        sound,
        standing: Standing {
            level: session.game().level_number(),
            name: session.game().level().name,
            result: session.game().outcome(),
            down: (session.game().down(), session.game().level().target),
        },
    })
}

/// Runs `frames` frames on the Null device, with no window and no wall clock (a replay runs to its
/// end when `frames` is `None`).
///
/// # Errors
/// [`RunError::Failed`] when the session cannot be built or a frame fails.
pub fn run_null(frames: Option<u32>, job: &Job) -> Result<Report, RunError> {
    let mut device = NullDevice::with_capacity(NULL_POOL);
    let surface = device
        .create_surface(SurfaceDesc {
            native_token: 1,
            width: WIDTH,
            height: HEIGHT,
        })
        .map_err(failed)?;
    let program = Program::parse(LIT_GLSL).map_err(failed)?;
    let mut session = job.session(Session::new(
        &mut device,
        &program,
        (surface, (WIDTH, HEIGHT)),
        job.source(),
    ))?;
    if !job.no_sound {
        session.set_audio(GameAudio::mixed().map_err(sound_failed)?);
    }
    let mut timing = Timing::default();
    let drawn = count_frames(frames, |_| {
        if session.replay_finished() {
            return Ok(Step::Closing);
        }
        let started = Instant::now();
        session.frame(&mut device, STEP_TICKS).map_err(failed)?;
        timing.add(started.elapsed());
        Ok(Step::Drawn)
    })?;
    let sound = session
        .audio()
        .map_or(SoundReport::Off, |audio| SoundReport::Mixed {
            peak: audio.peak(),
            refused: session.refused(),
        });
    report(drawn, &session, &timing, (job, sound))
}

/// One frame of the window: follows the framebuffer, takes the time since the last frame, runs
/// and draws.
fn draw_frame<D: Backend>(
    opened: &mut Opened<D>,
    session: &mut Session,
    last: &mut Instant,
) -> Result<Step, RunError> {
    let size = opened.framebuffer()?;
    match plan_size(size, session.size()) {
        SizePlan::Skip => {
            session.discard_input();
            return Ok(Step::Skipped);
        }
        SizePlan::Resize => session.resize(&mut opened.device, size).map_err(failed)?,
        SizePlan::Keep => {}
    }
    let now = Instant::now();
    let ticks = ticks_between(*last, now);
    *last = now;
    session.frame(&mut opened.device, ticks).map_err(failed)?;
    opened.device.check()?;
    Ok(Step::Drawn)
}

fn run_window<D: Backend>(
    frames: Option<u32>,
    title: &'static str,
    asset: &[u8],
    job: &Job,
) -> Result<Report, RunError> {
    let mut opened = Opened::<D>::open_with(title)?;
    let size = first_size(&mut opened)?;
    let surface = opened
        .device
        .create_surface(SurfaceDesc {
            native_token: opened.token.0,
            width: size.0,
            height: size.1,
        })
        .map_err(failed)?;
    let program = Program::parse(asset).map_err(failed)?;
    let mut session = job.session(Session::new(
        &mut opened.device,
        &program,
        (surface, size),
        job.source(),
    ))?;
    let (mut device, mut unheard) = (None, SoundReport::Off);
    if !job.no_sound {
        match open_sound() {
            Ok((audio, opened)) => {
                session.set_audio(audio);
                device = Some(opened);
            }
            Err(error) if error.is_device_error() => unheard = SoundReport::Unavailable,
            Err(error) => return Err(sound_failed(error)),
        }
    }
    let mut queue = EventQueue::with_capacity(EVENT_CAPACITY);
    let mut last = Instant::now();
    let mut timing = Timing::default();
    let drawn = count_frames(frames, |_| {
        let closing = opened.pump(&mut queue, |event| session.apply(event));
        if closing || session.quit() || session.replay_finished() {
            return Ok(Step::Closing);
        }
        let started = Instant::now();
        let step = draw_frame(&mut opened, &mut session, &mut last)?;
        if matches!(step, Step::Drawn) {
            timing.add(started.elapsed());
        }
        std::thread::sleep(FRAME);
        Ok(step)
    });
    // The device is stopped whether the run ended well or not.
    let sound = finish_sound(device.as_mut(), unheard, session.refused());
    report(drawn?, &session, &timing, (job, sound))
}

/// Runs what the command line asked for.
///
/// # Errors
/// [`RunError::NoDevice`] when the window or the graphics device cannot be set up,
/// [`RunError::Failed`] for anything else.
pub fn run(args: &Args) -> Result<Report, RunError> {
    let job = job_of(args)?;
    if args.vulkan {
        return run_window::<VulkanDevice>(args.frames, TITLE_VULKAN, asset_for(true), &job);
    }
    if !args.null {
        return run_window::<GlDevice>(args.frames, TITLE_GL, asset_for(false), &job);
    }
    if args.frames.is_none() && job.replay.is_none() {
        return Err(RunError::Failed(
            "`--null` needs `--frames N` or `--replay FILE`".to_owned(),
        ));
    }
    run_null(args.frames, &job)
}

#[cfg(test)]
mod tests;
