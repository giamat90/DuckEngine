//! The loops that run the game: on the Null device with no window, or in a window on OpenGL or
//! Vulkan. As in the sandbox, everything that decides what happens is in [`crate::session`]; this
//! file only owns the window, the clock and the device.

use crate::cli::{Args, Report, RunError};
use crate::session::{Session, Source};
use adapter_render_gl::GlDevice;
use adapter_render_vk::VulkanDevice;
use app_sandbox3d::app::{SizePlan, plan_size, ticks_between};
use app_sandbox3d::renderer::{LIT_GLSL, LIT_SPIRV};
use app_sandbox3d::sandbox::STEP_TICKS;
use app_sprite_sample::app::{EVENT_CAPACITY, FRAME, HEIGHT, Opened, WIDTH, failed, first_size};
use app_sprite_sample::backend::Backend;
use app_sprite_sample::looping::{Step, count_frames};
use assets::dshd::Program;
use platform::window::EventQueue;
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;
use std::time::{Duration, Instant};

const TITLE_GL: &str = "DuckEngine 9-144: demolition (OpenGL)";
const TITLE_VULKAN: &str = "DuckEngine 9-144: demolition (Vulkan)";

/// Resources of each kind a Null device holds: one uniform buffer per scene object and the meshes.
const NULL_POOL: u32 = 512;

/// Milliseconds in a second.
const MS_PER_SECOND: f64 = 1000.0;

/// The shader asset for a graphics API.
fn asset_for(vulkan: bool) -> &'static [u8] {
    if vulkan { LIT_SPIRV } else { LIT_GLSL }
}

/// Where a session takes its requests from.
fn source_for(script: bool) -> Source {
    if script {
        Source::Script
    } else {
        Source::Player
    }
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

fn report(frames: u32, session: &Session, timing: &Timing) -> Report {
    Report {
        frames,
        state_hash: session.game().state_hash(),
        mean_cpu_ms: timing.mean_ms(),
    }
}

/// Runs `frames` frames on the Null device, with no window and no wall clock.
///
/// # Errors
/// [`RunError::Failed`] when the session cannot be built or a frame fails.
pub fn run_null(frames: u32, script: bool) -> Result<Report, RunError> {
    let mut device = NullDevice::with_capacity(NULL_POOL);
    let surface = device
        .create_surface(SurfaceDesc {
            native_token: 1,
            width: WIDTH,
            height: HEIGHT,
        })
        .map_err(failed)?;
    let program = Program::parse(LIT_GLSL).map_err(failed)?;
    let mut session = Session::new(
        &mut device,
        &program,
        (surface, (WIDTH, HEIGHT)),
        source_for(script),
    )
    .map_err(failed)?;
    let mut timing = Timing::default();
    let drawn = count_frames(Some(frames), |_| {
        let started = Instant::now();
        session.frame(&mut device, STEP_TICKS).map_err(failed)?;
        timing.add(started.elapsed());
        Ok(Step::Drawn)
    })?;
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

fn run_window<D: Backend>(
    frames: Option<u32>,
    title: &'static str,
    asset: &[u8],
    script: bool,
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
    let mut session = Session::new(
        &mut opened.device,
        &program,
        (surface, size),
        source_for(script),
    )
    .map_err(failed)?;
    let mut queue = EventQueue::with_capacity(EVENT_CAPACITY);
    let mut last = Instant::now();
    let mut timing = Timing::default();
    let drawn = count_frames(frames, |_| {
        let closing = opened.pump(&mut queue, |event| session.apply(event));
        if closing || session.quit() {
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
    Ok(report(drawn, &session, &timing))
}

/// Runs what the command line asked for.
///
/// # Errors
/// [`RunError::NoDevice`] when the window or the graphics device cannot be set up,
/// [`RunError::Failed`] for anything else.
pub fn run(args: &Args) -> Result<Report, RunError> {
    if args.vulkan {
        return run_window::<VulkanDevice>(args.frames, TITLE_VULKAN, asset_for(true), args.script);
    }
    if !args.null {
        return run_window::<GlDevice>(args.frames, TITLE_GL, asset_for(false), args.script);
    }
    let frames = args
        .frames
        .ok_or_else(|| RunError::Failed("`--null` needs `--frames N`".to_owned()))?;
    run_null(frames, args.script)
}

#[cfg(test)]
mod tests;
