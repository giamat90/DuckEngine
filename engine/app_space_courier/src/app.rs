//! The loops that run the game: on the Null device with no window, or in a window on OpenGL or
//! Vulkan. Everything that decides what happens is in [`crate::session`]; this file only owns the
//! window, the clock and the device.

use crate::cli::{Args, Play, Report, RunError};
use crate::eva::Outcome;
use crate::game::Game;
use crate::imagery;
use crate::recording::Recording;
use crate::replay::{MAX_FILE_BYTES, ParseError};
use crate::session::{Session, Source};
use adapter_render_gl::GlDevice;
use adapter_render_vk::VulkanDevice;
use app_sandbox3d::app::{SizePlan, plan_size, ticks_between};
use app_sandbox3d::renderer::{LIT_SRGB_GLSL, LIT_SRGB_SPIRV};
use app_sandbox3d::sandbox::STEP_TICKS;
use app_sprite_sample::app::{EVENT_CAPACITY, FRAME, HEIGHT, Opened, WIDTH, failed, first_size};
use app_sprite_sample::backend::Backend;
use app_sprite_sample::looping::{Step, count_frames};
use assets::dshd::Program;
use platform::window::EventQueue;
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TITLE_GL: &str = "DuckEngine space courier (OpenGL)";
const TITLE_VULKAN: &str = "DuckEngine space courier (Vulkan)";

/// Resources of each kind a Null device holds.
const NULL_POOL: u32 = 1024;

/// Milliseconds in a second.
const MS_PER_SECOND: f64 = 1000.0;

/// The shader asset for a graphics API.
fn asset_for(vulkan: bool) -> &'static [u8] {
    if vulkan {
        LIT_SRGB_SPIRV
    } else {
        LIT_SRGB_GLSL
    }
}

/// The wall time the frames' own work took.
#[derive(Default)]
struct Timing {
    total: Duration,
    frames: u32,
}

impl Timing {
    fn add(&mut self, elapsed: Duration) {
        self.total += elapsed;
        self.frames += 1;
    }

    fn mean_ms(&self) -> f64 {
        if self.frames == 0 {
            0.0
        } else {
            self.total.as_secs_f64() * MS_PER_SECOND / f64::from(self.frames)
        }
    }
}

/// What a run does besides drawing: where its keys come from, a replay to play, a file to write
/// the flight to.
#[derive(Clone, Debug, Default)]
pub struct Job {
    /// Fly the scripted demo, not the keyboard.
    pub demo: bool,
    /// What the window plays.
    pub play: Play,
    /// Play this recording instead of taking keys from anywhere else.
    pub replay: Option<Recording>,
    /// Write the flight here when the run ends.
    pub record: Option<PathBuf>,
    /// Where the window looks for the map files; the default folder when `None`.
    pub maps: Option<PathBuf>,
}

impl Job {
    fn source(&self) -> Source {
        if self.demo {
            Source::Demo
        } else if self.play == Play::Practice || matches!(self.replay, Some(Recording::Flight(_))) {
            Source::Player
        } else {
            Source::Delivery
        }
    }

    /// Starts the replay of this job, when there is one, on `session`.
    fn start(&self, mut session: Session) -> Result<Session, RunError> {
        match &self.replay {
            Some(Recording::Flight(replay)) => {
                session.start_replay(replay.clone()).map_err(failed)?;
            }
            Some(Recording::Delivery(delivery)) => {
                session.start_delivery_replay(delivery).map_err(failed)?;
            }
            None => {}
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
            ParseError::TooLong
        )));
    }
    String::from_utf8(bytes).map_err(|e| named("not text:", &e))
}

/// The recording in the file at `path`.
fn read_replay(path: &Path) -> Result<Recording, RunError> {
    Recording::parse(&read_text(path)?)
        .map_err(|e| RunError::Failed(format!("{}: {e}", path.display())))
}

/// The job the command line asked for; a replay file is read here.
fn job_of(args: &Args) -> Result<Job, RunError> {
    Ok(Job {
        demo: args.demo,
        play: args.play,
        replay: args.replay.as_deref().map(read_replay).transpose()?,
        record: args.record.clone(),
        maps: args.maps.clone(),
    })
}

/// Writes the flight to the file the job names, if it names one. An existing file is overwritten.
fn write_record(job: &Job, session: &Session) -> Result<(), RunError> {
    let Some(path) = &job.record else {
        return Ok(());
    };
    let recording = session.recording().ok_or_else(|| {
        RunError::Failed("nothing to record yet, or the flight is too long to record".to_owned())
    })?;
    std::fs::write(path, recording.to_text())
        .map_err(|e| RunError::Failed(format!("cannot write {}: {e}", path.display())))
}

/// The report of a run that ended.
fn report(frames: u32, session: &Session, timing: &Timing) -> Report {
    // The flight is the practice's, or the docking of the game (before it starts: no flight yet).
    let docking = session.game().and_then(|game| game.delivery()?.eva());
    let eva = docking.unwrap_or_else(|| session.eva());
    // A game with no docking flight yet (or a late trip) has no flight to report.
    let no_flight = session.game().is_some() && docking.is_none();
    Report {
        frames,
        state_hash: session
            .game()
            .map_or_else(|| eva.state_hash(), Game::state_hash),
        mean_cpu_ms: timing.mean_ms(),
        flight: if no_flight {
            Outcome::Flying
        } else {
            eva.outcome()
        },
        gas: if no_flight { 0.0 } else { eva.gas() },
        verdict: session.verdict(),
        delivery: session.game().and_then(Game::verdict),
    }
}

/// Runs `frames` frames of the scripted demo on the Null device, one physics step per frame, with
/// no window and no wall clock.
///
/// # Errors
/// [`RunError::Failed`] when the session cannot be built or a frame fails.
pub fn run_null(frames: u32) -> Result<Report, RunError> {
    let job = Job {
        demo: true,
        ..Job::default()
    };
    run_null_job(Some(frames), &job)
}

/// Runs `job` on the Null device, one physics step per frame, with no window and no wall clock (a
/// replay runs to its end when `frames` is `None`).
///
/// # Errors
/// [`RunError::Failed`] when the session cannot be built or a frame fails.
pub fn run_null_job(frames: Option<u32>, job: &Job) -> Result<Report, RunError> {
    let mut device = NullDevice::with_capacity(NULL_POOL);
    let surface = device
        .create_surface(SurfaceDesc {
            native_token: 1,
            width: WIDTH,
            height: HEIGHT,
        })
        .map_err(failed)?;
    let program = Program::parse(LIT_SRGB_GLSL).map_err(failed)?;
    let session = Session::new(
        &mut device,
        &program,
        (surface, (WIDTH, HEIGHT)),
        job.source(),
    )
    .map_err(failed)?;
    let mut session = job.start(session)?;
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
    write_record(job, &session)?;
    Ok(report(drawn, &session, &timing))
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

/// Reads the map files into the window's session and says on standard error what could not be
/// used; a body without a good file keeps its test picture.
fn load_maps(session: &mut Session, device: &mut dyn IRenderDevice, job: &Job) {
    let dir = job
        .maps
        .clone()
        .unwrap_or_else(|| PathBuf::from(imagery::DEFAULT_MAPS));
    if job.maps.is_some() && !dir.is_dir() {
        eprintln!(
            "maps: {} is not a folder; the test pictures stay",
            dir.display()
        );
    }
    for (body, reason) in session.load_maps(device, &dir).problems {
        eprintln!("map of {}: {reason}; the test picture stays", body.name());
    }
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
    let session = Session::new(&mut opened.device, &program, (surface, size), job.source())
        .map_err(failed)?;
    let mut session = job.start(session)?;
    load_maps(&mut session, &mut opened.device, job);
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
    })?;
    write_record(job, &session)?;
    Ok(report(drawn, &session, &timing))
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
    // With no window nobody holds a key: the run flies the demo, unless a replay decides.
    let job = Job {
        demo: job.replay.is_none(),
        ..job
    };
    run_null_job(args.frames, &job)
}
