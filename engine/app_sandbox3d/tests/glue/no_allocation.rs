//! Once warm, a frame of the sandbox makes no allocator call: the zero-allocation rule for the
//! hot path, checked with the physics step on this thread. The frames hold the input, the stream,
//! the physics steps, the transform update and the extraction.

use crate::common::{Failure, Recorder, STEP_TICKS, sandbox};
use app_sandbox3d::controls::{Piece, Requests};
use base::alloc::{CountingAllocator, count_allocations};
use std::alloc::System;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

#[test]
fn a_warm_frame_makes_no_allocator_call() -> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    let mut draw = Recorder::default();
    // Past the stream, so the box holds moving and resting pieces.
    for _ in 0..1500 {
        sandbox.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    for _ in 0..60 {
        let (frame, counts) =
            count_allocations(|| sandbox.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        assert_eq!(counts.calls(), 0);
    }
    assert!(
        sandbox.pieces() >= 20,
        "the measured frames are not an empty box"
    );
    Ok(())
}

/// A draw target that does nothing, so the recorder's own copy of the scene is not measured.
struct NoDraw;

impl app_sandbox3d::sandbox::Draw for NoDraw {
    fn draw(&mut self, _: &render::mesh_scene::MeshScene) -> Result<(), app_sandbox3d::Error> {
        Ok(())
    }
}

/// One recorded frame that shows a model piece is in the box, so the measured frames above were not
/// all spheres, boxes and capsules (card 9-57).
fn assert_a_model_is_in_the_box(
    sandbox: &mut app_sandbox3d::sandbox::Sandbox,
) -> Result<(), Failure> {
    let mut draw = Recorder::default();
    sandbox.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    assert!(
        draw.instances
            .iter()
            .any(|i| i.mesh.0 == app_sandbox3d::mesh::MODEL),
        "no model piece is drawn"
    );
    Ok(())
}

#[test]
fn a_warm_frame_with_the_renderer_makes_no_allocator_call() -> Result<(), Failure> {
    let (mut device, mut session) = crate::common::null_session(24)?;
    for _ in 0..1500 {
        session.frame(&mut device, STEP_TICKS)?;
    }
    for _ in 0..60 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        frame?;
        assert_eq!(counts.calls(), 0);
    }
    Ok(())
}

/// Drops one piece a frame until the box is full. The frame of the first piece makes the tables
/// and reserves the room, so it is the warm-up of the world; every frame after it is measured.
fn drop_until_full(
    sandbox: &mut app_sandbox3d::sandbox::Sandbox,
    first: bool,
    kinds: &[app_sandbox3d::controls::Piece],
) -> Result<usize, Failure> {
    let mut measured = 0;
    for n in 0..app_sandbox3d::sandbox::MAX_PIECES {
        let kind = kinds[n % kinds.len()];
        let requests = Requests {
            drop: Some(kind),
            reset: first && n == 0,
            ..Requests::default()
        };
        let (frame, counts) =
            count_allocations(|| sandbox.frame(requests, STEP_TICKS, &mut NoDraw));
        frame?;
        if n > 0 {
            assert_eq!(counts.calls(), 0, "the frame of piece {n} allocated");
            measured += 1;
        }
    }
    Ok(measured)
}

#[test]
fn frames_that_drop_a_piece_make_no_allocator_call_up_to_a_full_box() -> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    let mut draw = Recorder::default();
    for _ in 0..200 {
        sandbox.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    // A reset first, so the box holds no piece and the drops fill it from the start.
    let kinds = [Piece::Sphere, Piece::Box, Piece::Capsule];
    let measured = drop_until_full(&mut sandbox, true, &kinds)?;
    assert!(measured >= 100, "too few measured frames: {measured}");
    assert_eq!(sandbox.pieces(), app_sandbox3d::sandbox::MAX_PIECES);
    Ok(())
}

#[test]
fn frames_that_drop_a_model_make_no_allocator_call_up_to_a_full_box() -> Result<(), Failure> {
    // Card 9-57: a model is a hull body with its own mesh; a third of the pieces are models.
    let mut sandbox = sandbox(24)?;
    sandbox.set_model(crate::model::model());
    let mut draw = Recorder::default();
    for _ in 0..200 {
        sandbox.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    let kinds = [
        Piece::Model,
        Piece::Box,
        Piece::Model,
        Piece::Sphere,
        Piece::Capsule,
    ];
    let measured = drop_until_full(&mut sandbox, true, &kinds)?;
    assert!(measured >= 100, "too few measured frames: {measured}");
    assert_eq!(sandbox.pieces(), app_sandbox3d::sandbox::MAX_PIECES);
    assert_a_model_is_in_the_box(&mut sandbox)?;
    Ok(())
}

#[test]
fn after_the_frame_of_the_first_piece_no_frame_of_the_stream_allocates_with_a_model()
-> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    sandbox.set_model(crate::model::model());
    let mut allocating = Vec::new();
    for frame_no in 0..1200 {
        let (frame, counts) =
            count_allocations(|| sandbox.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        if counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    assert!(
        allocating.iter().all(|frame_no| *frame_no == 0),
        "frames that allocated: {allocating:?}"
    );
    assert!(sandbox.pieces() >= 40, "the stream did not run");
    assert_a_model_is_in_the_box(&mut sandbox)?;
    Ok(())
}

#[test]
fn after_the_frame_of_the_first_piece_no_frame_of_the_stream_allocates_with_a_model_and_the_renderer()
-> Result<(), Failure> {
    let loaded = crate::model::model();
    let (mut device, mut session) = crate::common::null_session_with(24, Some(&loaded))?;
    let mut allocating = Vec::new();
    for frame_no in 0..1200 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        frame?;
        if counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    assert!(
        allocating.iter().all(|frame_no| *frame_no < WARM_UP_FRAMES),
        "frames that allocated: {allocating:?}"
    );
    assert!(session.sandbox().pieces() >= 40, "the stream did not run");
    Ok(())
}

#[test]
fn after_the_frame_of_the_first_piece_no_frame_of_the_stream_allocates() -> Result<(), Failure> {
    let mut sandbox = sandbox(24)?;
    let mut allocating = Vec::new();
    // From the first frame of a new box through the whole stream (a piece every 20 steps).
    for frame_no in 0..1200 {
        let (frame, counts) =
            count_allocations(|| sandbox.frame(Requests::default(), STEP_TICKS, &mut NoDraw));
        frame?;
        if counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    // The first frame makes the tables and the room: it is the warm-up of the box. No other does.
    assert!(
        allocating.iter().all(|frame_no| *frame_no == 0),
        "frames that allocated: {allocating:?}"
    );
    assert!(sandbox.pieces() >= 40, "the stream did not run");
    Ok(())
}

/// The frames of a box, from its first frame, through the renderer session on a Null device
/// (card 8-128): the stream of pieces draws every frame, so the drawing is measured too.
#[test]
fn after_the_frame_of_the_first_piece_no_frame_of_the_stream_allocates_with_the_renderer()
-> Result<(), Failure> {
    let (mut device, mut session) = crate::common::null_session(24)?;
    let mut allocating = Vec::new();
    for frame_no in 0..1200 {
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        frame?;
        if counts.calls() > 0 {
            allocating.push(frame_no);
        }
    }
    // Frame 0 builds the tables and the room of the box; a later frame that allocates is a finding.
    assert!(
        allocating.iter().all(|frame_no| *frame_no < WARM_UP_FRAMES),
        "frames that allocated: {allocating:?}"
    );
    assert!(session.sandbox().pieces() >= 40, "the stream did not run");
    Ok(())
}

/// The frames that may allocate in a box: frame 0 only.
const WARM_UP_FRAMES: u32 = 1;

/// Drops one piece a frame (the space key, a new kind every frame) through the renderer session
/// until the box is full, and counts the allocator calls of each frame after the first. The last
/// frames (the stream also adds pieces) are rejected drops, which prove nothing; the kind of each
/// piece is not checked here (the sandbox-level drop test and `frame.rs` do that).
#[test]
fn frames_that_drop_a_piece_make_no_allocator_call_with_the_renderer() -> Result<(), Failure> {
    use input::KeyCode;
    use platform::window::Action;
    let (mut device, mut session) = crate::common::null_session(24)?;
    let keys = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];
    for code in keys.into_iter().chain([KeyCode::Space, KeyCode::R]) {
        assert_ne!(
            crate::common::scancode(code),
            u32::MAX,
            "{code:?} has no scancode"
        );
    }
    let mut allocating = Vec::new();
    session.apply(&crate::common::key(crate::common::scancode(KeyCode::R)));
    for n in 0..app_sandbox3d::sandbox::MAX_PIECES {
        session.apply(&crate::common::key(crate::common::scancode(keys[n % 3])));
        session.apply(&crate::common::key(crate::common::scancode(KeyCode::Space)));
        let (frame, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        frame?;
        if n > 0 && counts.calls() > 0 {
            allocating.push((n, counts.calls()));
        }
        // Let the keys go, so the next press is a new press.
        for code in [keys[n % 3], KeyCode::Space] {
            let release = crate::common::key_action(crate::common::scancode(code), Action::Release);
            session.apply(&release);
        }
    }
    assert!(
        allocating.is_empty(),
        "frames that allocated: {allocating:?}"
    );
    assert_eq!(
        session.sandbox().pieces(),
        app_sandbox3d::sandbox::MAX_PIECES
    );
    Ok(())
}
