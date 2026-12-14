//! Card 9-168: the keyboard flies the astronaut. Key events in, thruster keys out; the session on
//! the Null device with a player instead of the demo.

use app_sandbox3d::renderer::LIT_GLSL;
use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::controls::Controls;
use app_space_courier::eva::Outcome;
use app_space_courier::session::{Session, Source};
use app_space_courier::thrusters::Keys;
use assets::dshd::Program;
use base::alloc::{CountingAllocator, count_allocations};
use input::{KeyCode, KeyMap};
use platform::window::{Action, Event, WindowId};
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;
use std::alloc::System;
use std::fmt::Debug;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

const VIEW: (u32, u32) = (800, 450);

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

fn key(code: KeyCode, action: Action) -> Event {
    let scancode = (0..=0x1FF)
        .find(|n| KeyMap::host().key(*n) == Some(code))
        .unwrap_or(u32::MAX);
    Event::Key {
        window: WindowId::from_raw(0, 0),
        scancode,
        action,
        mods: 0,
    }
}

fn down(code: KeyCode) -> Event {
    key(code, Action::Press)
}

fn up(code: KeyCode) -> Event {
    key(code, Action::Release)
}

/// The thruster keys of a frame in which `events` happened.
fn keys_after(controls: &mut Controls, events: &[Event]) -> Keys {
    controls.begin_frame();
    for event in events {
        controls.apply(event);
    }
    controls.requests().keys
}

fn push(x: i8, y: i8, z: i8) -> Keys {
    Keys {
        push: [x, y, z],
        turn: [0, 0, 0],
    }
}

fn turn(x: i8, y: i8, z: i8) -> Keys {
    Keys {
        push: [0, 0, 0],
        turn: [x, y, z],
    }
}

#[test]
fn the_push_keys_give_forward_up_and_right() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    assert_eq!(
        keys_after(&mut controls, &[down(KeyCode::W)]),
        push(1, 0, 0)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::W), down(KeyCode::S)]),
        push(-1, 0, 0)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::S), down(KeyCode::D)]),
        push(0, 0, 1)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::D), down(KeyCode::A)]),
        push(0, 0, -1)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::A), down(KeyCode::Space)]),
        push(0, 1, 0)
    );
    assert_eq!(
        keys_after(
            &mut controls,
            &[up(KeyCode::Space), down(KeyCode::LeftShift)]
        ),
        push(0, -1, 0)
    );
    Ok(())
}

#[test]
fn the_turn_keys_give_yaw_pitch_and_roll() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    assert_eq!(
        keys_after(&mut controls, &[down(KeyCode::Left)]),
        turn(0, 1, 0)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::Left), down(KeyCode::Right)]),
        turn(0, -1, 0)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::Right), down(KeyCode::Up)]),
        turn(0, 0, 1)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::Up), down(KeyCode::Down)]),
        turn(0, 0, -1)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::Down), down(KeyCode::E)]),
        turn(1, 0, 0)
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::E), down(KeyCode::Q)]),
        turn(-1, 0, 0)
    );
    Ok(())
}

#[test]
fn opposite_keys_cancel_and_released_keys_give_nothing() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    assert_eq!(
        keys_after(&mut controls, &[down(KeyCode::W), down(KeyCode::S)]),
        Keys::default()
    );
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::W), up(KeyCode::S)]),
        Keys::default()
    );
    Ok(())
}

#[test]
fn a_held_key_keeps_firing_frame_after_frame() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    assert_eq!(
        keys_after(&mut controls, &[down(KeyCode::W)]),
        push(1, 0, 0)
    );
    assert_eq!(keys_after(&mut controls, &[]), push(1, 0, 0));
    assert_eq!(
        keys_after(&mut controls, &[up(KeyCode::W)]),
        Keys::default()
    );
    Ok(())
}

#[test]
fn h_toggles_the_hold_and_r_asks_to_start_again_once() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    controls.begin_frame();
    controls.apply(&down(KeyCode::H));
    controls.apply(&down(KeyCode::R));
    let first = controls.requests();
    assert!(first.toggle_hold && first.reset);
    controls.begin_frame();
    let second = controls.requests();
    assert!(
        !second.toggle_hold && !second.reset,
        "a key held is not pressed again"
    );
    Ok(())
}

fn session(device: &mut NullDevice, source: Source) -> Result<Session, String> {
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    }))?;
    let program = ok(Program::parse(LIT_GLSL))?;
    ok(Session::new(device, &program, (surface, VIEW), source))
}

fn frame(device: &mut NullDevice, session: &mut Session, events: &[Event]) -> Result<(), String> {
    for event in events {
        session.apply(event);
    }
    ok(session.frame(device, STEP_TICKS))?;
    Ok(())
}

#[test]
fn a_player_holding_w_flies_forward_and_burns_gas() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device, Source::Player)?;
    frame(&mut device, &mut session, &[down(KeyCode::W)])?;
    for _ in 0..59 {
        frame(&mut device, &mut session, &[])?;
    }
    let v = session.eva().velocity();
    assert!(v.x > 0.05 && v.y.abs() < 1.0e-3, "speed {v:?}");
    assert!(session.eva().gas() < 12.0);
    Ok(())
}

#[test]
fn a_player_who_touches_nothing_stays_put_while_the_demo_flies_on() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut idle = session(&mut device, Source::Player)?;
    let mut demo = session(&mut device, Source::Demo)?;
    for _ in 0..120 {
        frame(&mut device, &mut idle, &[])?;
        frame(&mut device, &mut demo, &[])?;
    }
    assert!(idle.eva().position().length() < 1.0e-3);
    assert!(demo.eva().position().length() > 0.1);
    Ok(())
}

/// The glyph of each character of the overlay, in order.
fn glyphs_of(session: &Session) -> Result<Vec<u32>, String> {
    let overlay = session.view().overlay().ok_or("no overlay")?;
    Ok(overlay.instances().iter().map(|i| i.mesh.0).collect())
}

#[test]
fn h_switches_the_hold_off_and_on_and_the_text_says_hold_or_free() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device, Source::Player)?;
    frame(&mut device, &mut session, &[])?;
    assert!(session.eva().hold());
    let hold = glyphs_of(&session)?;
    frame(&mut device, &mut session, &[down(KeyCode::H)])?;
    assert!(!session.eva().hold());
    frame(&mut device, &mut session, &[up(KeyCode::H)])?;
    let free = glyphs_of(&session)?;
    // Same number of characters, but HOLD and FREE are other glyphs.
    assert_eq!(hold.len(), free.len());
    assert_ne!(hold, free);
    frame(&mut device, &mut session, &[down(KeyCode::H)])?;
    assert!(session.eva().hold());
    assert_eq!(glyphs_of(&session)?, hold);
    Ok(())
}

#[test]
fn the_window_shows_the_keys_and_how_to_start_again() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device, Source::Player)?;
    frame(&mut device, &mut session, &[])?;
    // "GAS 12.0 HOLD", "SPEED 0.00", "GOAL 19.0", then the three lines of keys.
    let shown = session
        .view()
        .overlay()
        .ok_or("no overlay")?
        .instances()
        .len();
    let keys = "WASDSPACESHIFT".len() + "ARROWSEQTURN".len() + "HHOLDRAGAINMMAP".len();
    assert_eq!(shown, 2 * (11 + 9 + 8 + keys));
    Ok(())
}

#[test]
fn a_tap_between_two_frames_still_fires_once() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    let tap = keys_after(&mut controls, &[down(KeyCode::W), up(KeyCode::W)]);
    assert_eq!(tap, push(1, 0, 0));
    assert_eq!(keys_after(&mut controls, &[]), Keys::default());
    Ok(())
}

#[test]
fn r_and_h_together_leave_a_fresh_flight_with_the_hold_on() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device, Source::Player)?;
    frame(
        &mut device,
        &mut session,
        &[down(KeyCode::H), down(KeyCode::R)],
    )?;
    assert!(session.eva().hold());
    Ok(())
}

#[test]
fn the_demo_ignores_the_keys_and_a_skipped_frame_keeps_the_request_to_leave() -> Result<(), String>
{
    let mut device = NullDevice::with_capacity(1024);
    let mut demo = session(&mut device, Source::Demo)?;
    frame(&mut device, &mut demo, &[down(KeyCode::S)])?;
    for _ in 0..119 {
        frame(&mut device, &mut demo, &[])?;
    }
    // The demo pushes forward for ten seconds whatever the keyboard says.
    assert!(demo.eva().velocity().x > 0.1, "{:?}", demo.eva().velocity());
    let mut player = session(&mut device, Source::Player)?;
    player.apply(&down(KeyCode::Escape));
    player.discard_input();
    player.discard_input();
    assert!(player.quit());
    Ok(())
}

#[test]
fn r_starts_the_flight_again_with_a_full_tank() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut fresh = session(&mut device, Source::Player)?;
    frame(&mut device, &mut fresh, &[])?;
    let mut session = session(&mut device, Source::Player)?;
    frame(&mut device, &mut session, &[down(KeyCode::W)])?;
    for _ in 0..120 {
        frame(&mut device, &mut session, &[])?;
    }
    assert_ne!(session.eva().state_hash(), fresh.eva().state_hash());
    // The frame of the reset starts over and then runs its own step, as the fresh one did.
    frame(
        &mut device,
        &mut session,
        &[up(KeyCode::W), down(KeyCode::R)],
    )?;
    assert_eq!(session.eva().state_hash(), fresh.eva().state_hash());
    assert_eq!(session.eva().outcome(), Outcome::Flying);
    assert!((session.eva().gas() - 12.0).abs() < f32::EPSILON);
    assert_eq!(session.steps(), 1);
    Ok(())
}

#[test]
fn the_same_keys_on_the_same_frames_give_the_same_hash() -> Result<(), String> {
    let mut hashes = Vec::new();
    for _ in 0..2 {
        let mut device = NullDevice::with_capacity(1024);
        let mut session = session(&mut device, Source::Player)?;
        frame(
            &mut device,
            &mut session,
            &[down(KeyCode::W), down(KeyCode::Left)],
        )?;
        for _ in 0..100 {
            frame(&mut device, &mut session, &[])?;
        }
        frame(&mut device, &mut session, &[up(KeyCode::W)])?;
        for _ in 0..199 {
            frame(&mut device, &mut session, &[])?;
        }
        hashes.push(session.eva().state_hash());
    }
    assert_eq!(hashes[0], hashes[1]);
    Ok(())
}

#[test]
fn a_frame_with_keys_held_makes_no_allocator_call() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device, Source::Player)?;
    frame(
        &mut device,
        &mut session,
        &[down(KeyCode::W), down(KeyCode::Up)],
    )?;
    for n in 0..120 {
        let (result, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        ok(result)?;
        assert_eq!(counts.calls(), 0, "frame {n}");
    }
    Ok(())
}
