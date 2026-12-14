//! Card 9-169: record and replay of a flight. The text of a replay, the recorder that writes it,
//! the player that feeds it back, and whole flights recorded and replayed on the Null device.

use app_sandbox3d::renderer::LIT_GLSL;
use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::replay::{
    Event, HEADER, MAX_EVENTS, MAX_FILE_BYTES, MAX_REPLAY_STEPS, Move, ParseError, Player,
    Recorder, Replay, Verdict,
};
use app_space_courier::session::{Session, Source};
use app_space_courier::thrusters::Keys;
use assets::dshd::Program;
use base::alloc::{CountingAllocator, count_allocations};
use input::{KeyCode, KeyMap};
use platform::window::{Action, Event as WindowEvent, WindowId};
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

fn push(x: i8, y: i8, z: i8) -> Keys {
    Keys {
        push: [x, y, z],
        turn: [0, 0, 0],
    }
}

fn sample() -> Replay {
    Replay {
        steps: 500,
        events: vec![
            Event::Keys {
                step: 0,
                keys: push(1, 0, 0),
            },
            Event::Hold { step: 10 },
            Event::Keys {
                step: 120,
                keys: Keys {
                    push: [0, 0, 0],
                    turn: [0, -1, 1],
                },
            },
            Event::Hold { step: 500 },
        ],
        hash: 0x0123_4567_89ab_cdef,
    }
}

// ---- the text ----

#[test]
fn a_replay_writes_and_reads_back_the_same() -> Result<(), String> {
    let text = sample().to_text();
    assert!(text.starts_with(HEADER));
    assert_eq!(ok(Replay::parse(&text))?, sample());
    Ok(())
}

#[test]
fn an_empty_flight_is_a_replay_too() -> Result<(), String> {
    let none = Replay {
        steps: 0,
        events: Vec::new(),
        hash: 7,
    };
    assert_eq!(ok(Replay::parse(&none.to_text()))?, none);
    Ok(())
}

fn refused(text: &str) -> ParseError {
    Replay::parse(text).err().unwrap_or(ParseError::Extra)
}

fn with(old: &str, new: &str) -> String {
    sample().to_text().replacen(old, new, 1)
}

#[test]
fn a_text_that_is_not_exactly_a_replay_is_refused() {
    assert_eq!(refused(""), ParseError::Header);
    assert_eq!(refused(&with(HEADER, "duck-other")), ParseError::Header);
    assert_eq!(refused(&with(" 1\n", " 2\n")), ParseError::Version);
    assert_eq!(refused(&with("steps 500", "steps 05")), ParseError::Number);
    assert_eq!(refused(&with("steps 500", "steps -5")), ParseError::Number);
    assert_eq!(refused(&with("steps 500", "steps")), ParseError::Number);
    assert_eq!(
        refused(&with("steps 500", "steps 500 1")),
        ParseError::Extra
    );
    assert_eq!(
        refused(&with(
            "steps 500",
            &format!("steps {}", MAX_REPLAY_STEPS + 1)
        )),
        ParseError::TooLong
    );
    assert_eq!(refused(&with("steps 500\n", "")), ParseError::Missing);
    assert_eq!(
        refused(&with("hash 0123456789abcdef\n", "")),
        ParseError::Missing
    );
    assert_eq!(
        refused(&with("hash 0123456789abcdef", "hash 123")),
        ParseError::Number
    );
    assert_eq!(
        refused(&with("hash 0123456789abcdef", "hash 0123456789abcdeg")),
        ParseError::Number
    );
    assert_eq!(
        refused(&format!("{}extra\n", sample().to_text())),
        ParseError::Extra
    );
}

#[test]
fn a_bad_event_is_refused() {
    // Keys must be -1, 0 or 1, in canonical form, six of them.
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys 0 2 0 0 0 0 0")),
        ParseError::Keys
    );
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys 0 01 0 0 0 0 0")),
        ParseError::Keys
    );
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys 0 +1 0 0 0 0 0")),
        ParseError::Keys
    );
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys 0 1 0 0 0 0")),
        ParseError::Keys
    );
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys 0 1 0 0 0 0 0 0")),
        ParseError::Extra
    );
    assert_eq!(
        refused(&with("keys 0 1 0 0 0 0 0", "keys x 1 0 0 0 0 0")),
        ParseError::Number
    );
    assert_eq!(refused(&with("hold 10", "hold 10 1")), ParseError::Extra);
    assert_eq!(refused(&with("hold 10", "hold")), ParseError::Number);
    // Out of order, or after the last step.
    assert_eq!(refused(&with("hold 10", "hold 130")), ParseError::Order);
    assert_eq!(refused(&with("hold 500", "hold 501")), ParseError::Order);
    assert_eq!(refused(&with("keys 120", "keys 600")), ParseError::Order);
}

#[test]
fn too_long_a_text_or_too_many_events_are_refused() {
    let long = format!("{}\n{}", sample().to_text(), "x".repeat(MAX_FILE_BYTES));
    assert_eq!(refused(&long), ParseError::TooLong);
    let many = Replay {
        steps: 10,
        events: vec![Event::Hold { step: 1 }; MAX_EVENTS + 1],
        hash: 0,
    };
    assert_eq!(refused(&many.to_text()), ParseError::TooManyEvents);
    let most = Replay {
        events: vec![Event::Hold { step: 1 }; MAX_EVENTS],
        ..many
    };
    assert!(most.to_text().len() <= MAX_FILE_BYTES);
    assert!(Replay::parse(&most.to_text()).is_ok());
}

// ---- the recorder ----

#[test]
fn the_recorder_keeps_only_changes_and_holds() -> Result<(), String> {
    let mut recorder = Recorder::new();
    for step in 0..5 {
        recorder.step(step, Keys::default());
    }
    for step in 5..9 {
        recorder.step(step, push(1, 0, 0));
    }
    recorder.hold(9);
    recorder.step(9, Keys::default());
    let replay = recorder.replay(10, 99).ok_or("no replay")?;
    assert_eq!(
        replay.events,
        vec![
            Event::Keys {
                step: 5,
                keys: push(1, 0, 0)
            },
            Event::Hold { step: 9 },
            Event::Keys {
                step: 9,
                keys: Keys::default()
            },
        ]
    );
    assert_eq!((replay.steps, replay.hash), (10, 99));
    Ok(())
}

#[test]
fn a_reset_forgets_the_flight_and_the_keys_held_across_it() -> Result<(), String> {
    let mut recorder = Recorder::new();
    recorder.step(0, push(1, 0, 0));
    recorder.hold(1);
    recorder.reset();
    recorder.step(0, push(1, 0, 0));
    let replay = recorder.replay(1, 1).ok_or("no replay")?;
    assert_eq!(
        replay.events,
        vec![Event::Keys {
            step: 0,
            keys: push(1, 0, 0)
        }]
    );
    Ok(())
}

#[test]
fn a_flight_that_does_not_fit_makes_no_replay_and_never_allocates_past_its_room() {
    let mut recorder = Recorder::new();
    let ((), counts) = count_allocations(|| {
        for n in 0..=u32::try_from(MAX_EVENTS).unwrap_or(0) {
            recorder.hold(n);
        }
    });
    assert_eq!(
        counts.calls(),
        0,
        "the room is taken when the recorder is made"
    );
    assert!(recorder.replay(5000, 0).is_none(), "too many events");
    let mut long = Recorder::new();
    long.step(0, Keys::default());
    assert!(
        long.replay(MAX_REPLAY_STEPS + 1, 0).is_none(),
        "too many steps"
    );
    assert!(long.replay(MAX_REPLAY_STEPS, 0).is_some());
}

// ---- the player ----

#[test]
fn the_player_gives_the_keys_and_the_holds_due_at_each_step() {
    let mut player = Player::new(sample());
    let first = player.advance(0);
    assert_eq!(
        first,
        Move {
            toggles: 0,
            keys: Some(push(1, 0, 0))
        }
    );
    assert_eq!(player.advance(1).toggles, 0);
    assert_eq!(player.advance(10).toggles, 1);
    assert_eq!(player.advance(11).toggles, 0);
    assert_eq!(player.advance(119).keys, Some(push(1, 0, 0)));
    let turning = player.advance(120).keys;
    assert_eq!(turning.map(|k| k.turn), Some([0, -1, 1]));
    assert!(!player.finished(499));
    assert_eq!(player.advance(499).keys.map(|k| k.turn), Some([0, -1, 1]));
    // At the last step there is nothing left to run, but the last hold is still due.
    assert!(!player.finished(500));
    assert_eq!(
        player.advance(500),
        Move {
            toggles: 1,
            keys: None
        }
    );
    assert!(player.finished(500));
}

#[test]
fn text_with_windows_line_ends_is_read_too() -> Result<(), String> {
    let text = sample().to_text().replace('\n', "\r\n");
    assert_eq!(ok(Replay::parse(&text))?, sample());
    Ok(())
}

#[test]
fn a_hold_and_a_reset_in_one_frame_leave_a_fresh_flight_with_nothing_recorded() -> Result<(), String>
{
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Player)?;
    frame(&mut device, &mut flown, &[key(KeyCode::W, Action::Press)])?;
    frame(
        &mut device,
        &mut flown,
        &[
            key(KeyCode::H, Action::Press),
            key(KeyCode::R, Action::Press),
        ],
    )?;
    let replay = flown.recorded().ok_or("not recorded")?;
    assert_eq!(replay.steps, 1);
    assert!(
        replay
            .events
            .iter()
            .all(|e| !matches!(e, Event::Hold { .. })),
        "{:?}",
        replay.events
    );
    assert!(replayed(&replay)?.verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn a_hold_after_the_last_step_is_still_given_before_the_replay_is_finished() {
    let replay = Replay {
        steps: 2,
        events: vec![Event::Hold { step: 2 }],
        hash: 0,
    };
    let mut player = Player::new(replay);
    assert_eq!(player.advance(0).toggles, 0);
    assert!(!player.finished(2));
    assert_eq!(
        player.advance(2),
        Move {
            toggles: 1,
            keys: None
        }
    );
    assert!(player.finished(2));
}

#[test]
fn two_holds_at_one_step_are_two_toggles() {
    let replay = Replay {
        steps: 5,
        events: vec![Event::Hold { step: 2 }, Event::Hold { step: 2 }],
        hash: 0,
    };
    let mut player = Player::new(replay);
    assert_eq!(player.advance(2).toggles, 2);
}

#[test]
fn the_verdict_agrees_only_on_steps_and_hash() {
    let verdict = |steps, hash| Verdict {
        steps: (500, steps),
        hash: (1, hash),
    };
    assert!(verdict(500, 1).agrees());
    assert!(!verdict(499, 1).agrees());
    assert!(!verdict(500, 2).agrees());
    assert!(verdict(500, 1).to_string().contains("replay ok"));
    assert!(verdict(500, 2).to_string().contains("replay differs"));
}

// ---- whole flights ----

fn key(code: KeyCode, action: Action) -> WindowEvent {
    let scancode = (0..=0x1FF)
        .find(|n| KeyMap::host().key(*n) == Some(code))
        .unwrap_or(u32::MAX);
    WindowEvent::Key {
        window: WindowId::from_raw(0, 0),
        scancode,
        action,
        mods: 0,
    }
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

fn frame(
    device: &mut NullDevice,
    session: &mut Session,
    events: &[WindowEvent],
) -> Result<(), String> {
    for event in events {
        session.apply(event);
    }
    ok(session.frame(device, STEP_TICKS))?;
    Ok(())
}

/// A flight by hand: push, turn, hold off and on, a reset, and more flying.
fn fly_by_hand(device: &mut NullDevice, session: &mut Session) -> Result<(), String> {
    let down = |code| key(code, Action::Press);
    let up = |code| key(code, Action::Release);
    frame(device, session, &[down(KeyCode::W), down(KeyCode::Left)])?;
    for _ in 0..40 {
        frame(device, session, &[])?;
    }
    frame(device, session, &[up(KeyCode::Left), down(KeyCode::H)])?;
    for _ in 0..40 {
        frame(device, session, &[])?;
    }
    frame(
        device,
        session,
        &[up(KeyCode::H), up(KeyCode::W), down(KeyCode::R)],
    )?;
    frame(
        device,
        session,
        &[up(KeyCode::R), down(KeyCode::D), down(KeyCode::E)],
    )?;
    for _ in 0..30 {
        frame(device, session, &[])?;
    }
    frame(device, session, &[up(KeyCode::D), down(KeyCode::H)])?;
    for _ in 0..50 {
        frame(device, session, &[])?;
    }
    frame(
        device,
        session,
        &[up(KeyCode::E), up(KeyCode::H), down(KeyCode::S)],
    )?;
    for _ in 0..40 {
        frame(device, session, &[])?;
    }
    Ok(())
}

fn replayed(replay: &Replay) -> Result<Session, String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut again = session(&mut device, Source::Player)?;
    ok(again.start_replay(replay.clone()))?;
    for _ in 0..=replay.steps + 2 {
        if again.replay_finished() {
            break;
        }
        frame(&mut device, &mut again, &[])?;
    }
    Ok(again)
}

#[test]
fn a_flight_by_hand_replays_to_the_same_hash() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Player)?;
    fly_by_hand(&mut device, &mut flown)?;
    let replay = flown.recorded().ok_or("not recorded")?;
    // Only the flight since the reset is in it (141 steps), and what was held across the reset.
    assert_eq!(u64::from(replay.steps), u64::from(flown.steps()));
    // The frame of the reset, then 1 + 30 + 1 + 50 + 1 + 40 frames.
    assert_eq!(replay.steps, 124);
    assert!(
        replay
            .events
            .iter()
            .any(|e| matches!(e, Event::Hold { .. }))
    );
    let again = replayed(&replay)?;
    assert!(again.replay_finished());
    let verdict = again.verdict().ok_or("no verdict")?;
    assert!(verdict.agrees(), "{verdict}");
    assert_eq!(again.eva().state_hash(), flown.eva().state_hash());
    // The text goes through a file unchanged.
    let parsed = ok(Replay::parse(&replay.to_text()))?;
    assert_eq!(parsed, replay);
    Ok(())
}

#[test]
fn the_demo_flight_replays_to_the_same_hash_and_delivers() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Demo)?;
    for _ in 0..2400 {
        frame(&mut device, &mut flown, &[])?;
    }
    let replay = flown.recorded().ok_or("not recorded")?;
    assert_eq!(replay.steps, 2400);
    assert_eq!(replay.events.len(), 4, "push, coast, brake, stop");
    let again = replayed(&replay)?;
    assert!(again.verdict().ok_or("no verdict")?.agrees());
    assert_eq!(again.eva().outcome(), flown.eva().outcome());
    Ok(())
}

#[test]
fn a_changed_replay_ends_on_another_hash() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Player)?;
    fly_by_hand(&mut device, &mut flown)?;
    let replay = flown.recorded().ok_or("not recorded")?;
    // One key changed at one step.
    let mut changed = replay.clone();
    for event in &mut changed.events {
        if let Event::Keys { keys, .. } = event {
            keys.push[1] = i8::from(keys.push[1] == 0);
            break;
        }
    }
    let verdict = replayed(&changed)?.verdict().ok_or("no verdict")?;
    assert!(!verdict.agrees(), "{verdict}");
    // A wrong recorded hash is a difference too.
    let wrong = Replay {
        hash: replay.hash ^ 1,
        ..replay
    };
    assert!(!replayed(&wrong)?.verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn a_replay_ignores_the_keyboard_and_a_flight_without_one_has_no_verdict() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Player)?;
    assert!(flown.verdict().is_none());
    fly_by_hand(&mut device, &mut flown)?;
    let replay = flown.recorded().ok_or("not recorded")?;
    let mut again = session(&mut device, Source::Player)?;
    ok(again.start_replay(replay.clone()))?;
    // W pressed all the time makes no difference to a replay.
    frame(&mut device, &mut again, &[key(KeyCode::W, Action::Press)])?;
    for _ in 0..replay.steps {
        if again.replay_finished() {
            break;
        }
        frame(&mut device, &mut again, &[])?;
    }
    assert!(again.verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn a_replayed_step_makes_no_allocator_call() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut flown = session(&mut device, Source::Demo)?;
    for _ in 0..200 {
        frame(&mut device, &mut flown, &[])?;
    }
    let replay = flown.recorded().ok_or("not recorded")?;
    let mut again = session(&mut device, Source::Player)?;
    ok(again.start_replay(replay))?;
    frame(&mut device, &mut again, &[])?;
    for n in 0..150 {
        let (result, counts) = count_allocations(|| again.frame(&mut device, STEP_TICKS));
        ok(result)?;
        assert_eq!(counts.calls(), 0, "frame {n}");
    }
    Ok(())
}
