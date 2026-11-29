//! Once warm, a frame of the sandbox makes no allocator call: the zero-allocation rule for the
//! hot path, checked on the Null device with the physics step on this thread. The frames hold the
//! input, the stream, the physics steps, the transform update, the extraction, the batching, the
//! recording, the submit, the cues and the audio mix.

use crate::common::{Failure, null_session, sandbox};
use app_physics_sample::simulation::STEP_TICKS;
use app_sandbox::{Draw, Error, Requests, Sandbox};
use base::alloc::{CountingAllocator, count_allocations};
use render::scene::RenderScene;
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

#[test]
fn a_warm_frame_makes_no_allocator_call() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(24)?;
    // Past the stream (80 bodies, one every 12 steps), so the arena holds moving and resting
    // bodies and the impacts have played.
    for _ in 0..1100 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    for _ in 0..60 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        frame?;
        assert_eq!(counts.calls(), 0);
    }
    // The measured frames are part of the steady state, not an empty arena.
    assert!(session.sandbox().bodies() >= 80);
    Ok(())
}

#[test]
fn a_frame_with_impacts_and_cues_makes_no_allocator_call() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(24)?;
    for _ in 0..40 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    // Early in the stream the bodies land one after the other: some frame has a cue.
    let mut played = 0;
    for _ in 0..400 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        let report = frame?;
        played += report.played;
        // Impacts and cues included, no frame allocates: the frames that make a body too, since
        // the world and the updater have room (card 8-127; the first body is the warm-up).
        assert_eq!(counts.calls(), 0);
    }
    assert!(played > 0);
    Ok(())
}

#[test]
fn after_the_frame_of_the_first_body_no_frame_of_the_stream_allocates() -> Result<(), Failure> {
    let (mut device, mut session) = null_session(24)?;
    let mut warmed = false;
    let mut allocating = Vec::new();
    // From the first frame of a new arena through the whole stream (a body every 12 steps).
    for frame_no in 0..1100 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        let report = frame?;
        if report.spawned > 0 && !warmed {
            // The frame of the first body makes the tables and the room: the warm-up of the arena.
            warmed = true;
        } else if warmed && counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    assert!(warmed, "no body was made");
    assert!(
        allocating.is_empty(),
        "frames that allocated: {allocating:?}"
    );
    assert!(session.sandbox().bodies() >= 80, "the stream did not run");
    Ok(())
}

/// A draw target that does nothing, so the recorder's own copy of the scene is not measured.
struct NoDraw;

impl Draw for NoDraw {
    fn draw(&mut self, _: &RenderScene) -> Result<(), Error> {
        Ok(())
    }
}

/// Runs `frames` frames of one step, the first with `first`; returns the frames (numbered from
/// 0) that made an allocator call after the frame of the first body.
fn allocating_frames(
    sandbox: &mut Sandbox,
    frames: u32,
    first: Requests,
) -> Result<Vec<u32>, Failure> {
    let mut warmed = false;
    let mut allocating = Vec::new();
    for frame_no in 0..frames {
        let requests = if frame_no == 0 {
            first
        } else {
            Requests::default()
        };
        let (frame, counts) =
            count_allocations(|| sandbox.frame(requests, STEP_TICKS, &mut NoDraw));
        let report = frame?;
        if report.spawned > 0 && !warmed {
            warmed = true;
        } else if warmed && counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    assert!(warmed, "no body was made");
    Ok(allocating)
}

#[test]
fn frames_without_a_body_do_not_use_up_the_reserve() -> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    // Frames of no time: the scene is updated with no body in it, before the stream starts.
    for _ in 0..3 {
        sandbox.frame(Requests::default(), 0, &mut NoDraw)?;
    }
    assert_eq!(sandbox.bodies(), 0);
    let allocating = allocating_frames(&mut sandbox, 1100, Requests::default())?;
    assert!(
        allocating.is_empty(),
        "frames that allocated: {allocating:?}"
    );
    Ok(())
}

#[test]
fn after_a_reset_no_frame_of_the_stream_allocates_either() -> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    let first = allocating_frames(&mut sandbox, 300, Requests::default())?;
    assert!(first.is_empty(), "frames that allocated: {first:?}");
    // A reset makes a new world: its first body is a warm-up again, then the room is made again.
    let reset = Requests {
        reset: true,
        ..Requests::default()
    };
    let again = allocating_frames(&mut sandbox, 1100, reset)?;
    assert!(again.is_empty(), "frames that allocated: {again:?}");
    // The reset really happened: the steps count from it (300 before, 1,100 after).
    assert_eq!(sandbox.steps(), 1100);
    assert!(sandbox.bodies() >= 80, "the stream did not run");
    Ok(())
}
