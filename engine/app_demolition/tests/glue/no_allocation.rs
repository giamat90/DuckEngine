use crate::common::{Failure, Recorder, STEP_TICKS, fire, game};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::game::MAX_SHOTS;
use base::alloc::{CountingAllocator, count_allocations};
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

struct NoDraw;

impl app_sandbox3d::sandbox::Draw for NoDraw {
    fn draw(&mut self, _: &render::mesh_scene::MeshScene) -> Result<(), app_sandbox3d::Error> {
        Ok(())
    }
}

#[test]
fn a_warm_frame_makes_no_allocator_call() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for _ in 0..400 {
        game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    for _ in 0..60 {
        let (frame, counts) =
            count_allocations(|| game.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        assert_eq!(counts.calls(), 0);
    }
    Ok(())
}

#[test]
fn a_frame_that_fires_makes_no_allocator_call_once_the_box_is_reserved() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    for n in 0..MAX_SHOTS {
        let aim = Aim::new(0.0, 0.1, 20.0 + f32::from(u8::try_from(n).unwrap_or(0)));
        let (frame, counts) = count_allocations(|| game.frame(fire(aim), STEP_TICKS, &mut NoDraw));
        frame?;
        assert_eq!(counts.calls(), 0, "shot {n}");
    }
    Ok(())
}

#[test]
fn a_warm_frame_in_the_middle_of_a_collapse_makes_no_allocator_call() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    game.frame(fire(Aim::new(0.0, 0.05, 40.0)), STEP_TICKS, &mut draw)?;
    for _ in 0..30 {
        game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    for _ in 0..60 {
        let (frame, counts) =
            count_allocations(|| game.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        assert_eq!(counts.calls(), 0);
    }
    Ok(())
}

#[test]
fn every_frame_of_the_script_with_the_renderer_makes_no_allocator_call() -> Result<(), Failure> {
    use app_demolition::session::{Session, Source};
    use assets::dshd::Program;
    use render::desc::SurfaceDesc;
    use render::device::IRenderDevice;
    use render::null::NullDevice;
    let mut device = NullDevice::with_capacity(1024);
    let surface = device.create_surface(SurfaceDesc {
        native_token: 1,
        width: crate::common::VIEW.0,
        height: crate::common::VIEW.1,
    })?;
    let program = Program::parse(app_sandbox3d::renderer::LIT_GLSL)?;
    let mut session = Session::new(
        &mut device,
        &program,
        (surface, crate::common::VIEW),
        Source::Script,
    )?;
    // The first frame builds the level; from the second on every frame of the script, the three
    // shots (frames 30, 330 and 630) and their collapses included, makes no allocator call.
    session.frame(&mut device, STEP_TICKS)?;
    let mut written = 0;
    for frame in 1..700 {
        let (result, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        result?;
        assert_eq!(counts.calls(), 0, "frame {frame}");
        written += session.renderer().uploads();
    }
    assert!(
        written > 1000,
        "the measured frames moved boxes: {written} writes"
    );
    assert_eq!(session.game().shots_left(), MAX_SHOTS - 3);
    Ok(())
}

#[test]
fn every_frame_of_the_script_with_the_renderer_and_the_sound_makes_no_allocator_call()
-> Result<(), Failure> {
    use app_demolition::session::{Session, Source};
    use app_demolition::sound::GameAudio;
    use assets::dshd::Program;
    use render::desc::SurfaceDesc;
    use render::device::IRenderDevice;
    use render::null::NullDevice;
    let mut device = NullDevice::with_capacity(1024);
    let surface = device.create_surface(SurfaceDesc {
        native_token: 1,
        width: crate::common::VIEW.0,
        height: crate::common::VIEW.1,
    })?;
    let program = Program::parse(app_sandbox3d::renderer::LIT_GLSL)?;
    let mut session = Session::new(
        &mut device,
        &program,
        (surface, crate::common::VIEW),
        Source::Script,
    )?;
    session.set_audio(GameAudio::mixed()?);
    session.frame(&mut device, STEP_TICKS)?;
    let mut loud = 0;
    for frame in 1..700 {
        let (result, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        result?;
        assert_eq!(counts.calls(), 0, "frame {frame}");
        loud += u32::from(session.audio().is_some_and(|a| a.block_peak() > 0.01));
    }
    assert!(loud > 20, "frames with a sound in them: {loud}");
    Ok(())
}

#[test]
fn the_wrecking_ball_is_let_go_and_swings_without_an_allocator_call() -> Result<(), Failure> {
    let mut game = game()?;
    game.select_level(3)?;
    let mut draw = Recorder::default();
    game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    let aim = Aim::new(0.0, 0.0, 40.0);
    let (frame, counts) = count_allocations(|| game.frame(fire(aim), STEP_TICKS, &mut NoDraw));
    frame?;
    assert_eq!(counts.calls(), 0, "the frame that lets it go");
    for n in 0..120 {
        let (frame, counts) =
            count_allocations(|| game.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        assert_eq!(counts.calls(), 0, "frame {n} of the swing");
    }
    Ok(())
}
