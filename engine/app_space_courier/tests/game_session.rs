//! Card 9-177: the delivery game in a session on the Null device: the pictures and the words of
//! every stage, no heap allocation in a frame, and a run played by the keyboard written to a file
//! and played back from it through the command line.

use app_sandbox3d::renderer::LIT_GLSL;
use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::app::run;
use app_space_courier::cli::{Args, EXIT_FAILED, EXIT_OK, Play, Report, execute};
use app_space_courier::controls::{Controls, MapRequests, Requests};
use app_space_courier::delivery::{Loss, Verdict};
use app_space_courier::eva::Outcome;
use app_space_courier::font::CHARACTERS;
use app_space_courier::game::{Game, Stage};
use app_space_courier::game_text::lines;
use app_space_courier::hud::LINE_CHARS;
use app_space_courier::recording::Recording;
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
use std::path::PathBuf;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

const VIEW: (u32, u32) = (800, 450);

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

fn session(device: &mut NullDevice) -> Result<Session, String> {
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    }))?;
    let program = ok(Program::parse(LIT_GLSL))?;
    ok(Session::new(
        device,
        &program,
        (surface, VIEW),
        Source::Delivery,
    ))
}

fn key_event(code: KeyCode, action: Action) -> Event {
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
    key_event(code, Action::Press)
}

fn up(code: KeyCode) -> Event {
    key_event(code, Action::Release)
}

/// One frame with `events` applied first.
fn frame(device: &mut NullDevice, s: &mut Session, events: &[Event]) -> Result<(), String> {
    for event in events {
        s.apply(event);
    }
    ok(s.frame(device, STEP_TICKS))?;
    Ok(())
}

/// A key pressed and let go over two frames.
fn tap(device: &mut NullDevice, s: &mut Session, code: KeyCode) -> Result<(), String> {
    frame(device, s, &[down(code)])?;
    frame(device, s, &[up(code)])
}

/// Frames until the transit ends (a week a second is a week in 60 frames: the Moon run takes 18).
fn arrive(device: &mut NullDevice, s: &mut Session) -> Result<(), String> {
    for _ in 0..60 {
        if game(s)?.stage() != Stage::Transit {
            break;
        }
        frame(device, s, &[])?;
    }
    assert_eq!(game(s)?.stage(), Stage::Docking);
    Ok(())
}

fn game(s: &Session) -> Result<&Game, String> {
    s.game().ok_or_else(|| "no game".to_owned())
}

/// The characters the overlay draws for the lines of the game: those of the font, not spaces.
fn drawn_characters(game: &Game) -> usize {
    lines(game)
        .iter()
        .flat_map(|line| line.as_str().chars())
        .filter(|c| *c != ' ')
        .inspect(|c| assert!(CHARACTERS.contains(*c), "`{c}` is not in the font"))
        .count()
}

fn assert_no_line_is_cut(game: &Game) {
    for line in lines(game) {
        assert!(
            line.as_str().len() < LINE_CHARS,
            "`{}` is as long as a line, so it may have been cut",
            line.as_str()
        );
    }
}

/// Checks the words and the picture of the stage the session is in.
fn check_stage(s: &Session) -> Result<(), String> {
    let game = game(s)?;
    assert_no_line_is_cut(game);
    let overlay = s.view().overlay().ok_or("no overlay")?;
    // A character and its shadow, for every character that is not a space.
    assert_eq!(
        overlay.instances().len(),
        2 * drawn_characters(game),
        "{:?}",
        game.stage()
    );
    assert!(
        !s.view().scene().instances().is_empty(),
        "{:?}: nothing in the scene",
        game.stage()
    );
    Ok(())
}

#[test]
fn every_stage_writes_its_words_in_the_font_and_draws_a_scene() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device)?;
    frame(&mut device, &mut s, &[])?;
    assert_eq!(game(&s)?.stage(), Stage::Choose);
    check_stage(&s)?;
    // A trip the planner refuses writes its words too: Jupiter with the biggest thrust.
    tap(&mut device, &mut s, KeyCode::Digit3)?;
    for _ in 0..3 {
        tap(&mut device, &mut s, KeyCode::Digit5)?;
    }
    assert!(game(&s)?.delivery().is_none());
    check_stage(&s)?;
    // The Moon run in a week a second.
    tap(&mut device, &mut s, KeyCode::Digit1)?;
    tap(&mut device, &mut s, KeyCode::Digit4)?;
    tap(&mut device, &mut s, KeyCode::Digit4)?;
    tap(&mut device, &mut s, KeyCode::Enter)?;
    assert_eq!(game(&s)?.stage(), Stage::Transit);
    check_stage(&s)?;
    tap(&mut device, &mut s, KeyCode::Digit5)?;
    arrive(&mut device, &mut s)?;
    check_stage(&s)?;
    Ok(())
}

fn key(level: usize) -> Requests {
    Requests {
        map: MapRequests {
            compression: Some(level),
            ..MapRequests::default()
        },
        ..Requests::default()
    }
}

/// A game that chose `mission` and thrust number `thrust`, set out, and let the transit run (a
/// week a second, one second a frame) until the docking or the late verdict.
fn go(mission: usize, thrust: usize) -> Result<Game, String> {
    let mut game = ok(Game::new())?;
    ok(game.frame(key(mission), STEP_TICKS))?;
    for _ in 0..4 {
        ok(game.frame(key(3), STEP_TICKS))?;
    }
    for _ in 0..thrust {
        ok(game.frame(key(4), STEP_TICKS))?;
    }
    let enter = Requests {
        confirm: true,
        ..Requests::default()
    };
    ok(game.frame(enter, STEP_TICKS))?;
    ok(game.frame(key(4), 1_000_000_000))?;
    while game.stage() == Stage::Transit {
        ok(game.frame(Requests::default(), 1_000_000_000))?;
    }
    Ok(game)
}

#[test]
fn the_words_of_every_verdict_fit_the_font_and_the_line() -> Result<(), String> {
    let late = go(2, 0)?;
    assert_eq!(late.verdict(), Some(Verdict::Lost(Loss::Late)));
    let mut lost = go(0, 1)?;
    let push = Requests {
        keys: Keys {
            push: [1, 0, 0],
            turn: [0, 0, 0],
        },
        ..Requests::default()
    };
    while lost.stage() == Stage::Docking {
        ok(lost.frame(push, STEP_TICKS))?;
    }
    assert_eq!(lost.verdict(), Some(Verdict::Lost(Loss::Lost)));
    let mut timed = go(0, 1)?;
    for _ in 0..18_001 {
        ok(timed.frame(Requests::default(), STEP_TICKS))?;
    }
    assert_eq!(timed.verdict(), Some(Verdict::Lost(Loss::TimedOut)));
    let mut won = go(0, 1)?;
    for step in 0..4000 {
        ok(won.frame(
            Requests {
                keys: app_space_courier::demo::keys(step),
                ..Requests::default()
            },
            STEP_TICKS,
        ))?;
    }
    assert!(matches!(won.verdict(), Some(Verdict::Won { .. })));
    for game in [&late, &lost, &timed, &won] {
        assert_eq!(game.stage(), Stage::Over);
        assert_no_line_is_cut(game);
        assert!(drawn_characters(game) > 10);
    }
    let words = |game: &Game| -> String {
        lines(game)
            .iter()
            .map(|line| line.as_str().to_owned())
            .collect::<Vec<_>>()
            .join("|")
    };
    assert!(words(&late).contains("TOO LATE"), "{}", words(&late));
    assert!(words(&lost).contains("LOST IN SPACE"), "{}", words(&lost));
    assert!(words(&timed).contains("TIMED OUT"), "{}", words(&timed));
    assert!(words(&won).contains("DELIVERED"), "{}", words(&won));
    assert!(words(&won).contains("POINTS"), "{}", words(&won));
    Ok(())
}

#[test]
fn a_frame_of_each_stage_allocates_nothing() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device)?;
    frame(&mut device, &mut s, &[])?;
    frame(&mut device, &mut s, &[])?;
    let (result, idle) = count_allocations(|| frame(&mut device, &mut s, &[]));
    result?;
    assert_eq!(idle.calls(), 0, "a frame of the choice");
    tap(&mut device, &mut s, KeyCode::Enter)?;
    let (result, transit) = count_allocations(|| frame(&mut device, &mut s, &[]));
    result?;
    assert_eq!(transit.calls(), 0, "a frame of the transit");
    tap(&mut device, &mut s, KeyCode::Digit5)?;
    arrive(&mut device, &mut s)?;
    // The first frames of the docking warm the physics up, as they do in the flight.
    frame(&mut device, &mut s, &[down(KeyCode::W)])?;
    for n in 1..60 {
        let (result, docking) = count_allocations(|| frame(&mut device, &mut s, &[]));
        result?;
        assert_eq!(docking.calls(), 0, "frame {n} of the docking");
    }
    Ok(())
}

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "duck-courier-game-{}-{name}.txt",
        std::process::id()
    ))
}

fn replay_args(path: &std::path::Path) -> Args {
    Args {
        null: true,
        replay: Some(path.to_path_buf()),
        ..Args::default()
    }
}

#[test]
fn a_delivery_played_on_the_keyboard_is_written_and_played_back_from_the_file() -> Result<(), String>
{
    // The Moon run: Enter, a week a second until the arrival, W held for a second, then coasting.
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device)?;
    tap(&mut device, &mut s, KeyCode::Enter)?;
    tap(&mut device, &mut s, KeyCode::Digit5)?;
    arrive(&mut device, &mut s)?;
    frame(&mut device, &mut s, &[down(KeyCode::W)])?;
    for _ in 0..60 {
        frame(&mut device, &mut s, &[])?;
    }
    frame(&mut device, &mut s, &[up(KeyCode::W)])?;
    for _ in 0..40 {
        frame(&mut device, &mut s, &[])?;
    }
    assert_eq!(game(&s)?.stage(), Stage::Docking);
    let recording = s.recording().ok_or("nothing to record")?;
    let Recording::Delivery(delivery) = &recording else {
        return Err("a flight was recorded".to_owned());
    };
    assert_eq!((delivery.mission, delivery.thrust), (0, 1));
    assert!(delivery.replay.steps > 100, "{}", delivery.replay.steps);
    let path = temp("keyboard");
    ok(std::fs::write(&path, recording.to_text()))?;
    let report: Report = ok(run(&replay_args(&path)))?;
    ok(std::fs::remove_file(&path))?;
    assert_eq!(report.delivery, None, "the delivery has no verdict yet");
    assert!(report.verdict.ok_or("no verdict")?.agrees());
    assert_eq!(report.state_hash, game(&s)?.state_hash());
    Ok(())
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn the_command_line_says_how_a_replayed_delivery_ended_and_a_wrong_hash_still_fails()
-> Result<(), String> {
    // The Jupiter run at the gentlest thrust: too late.
    let late = go(2, 0)?;
    let delivery = late.recording().ok_or("nothing to record")?;
    let path = temp("late");
    ok(std::fs::write(
        &path,
        Recording::Delivery(delivery.clone()).to_text(),
    ))?;
    let line = ["--null", "--replay", path.to_str().unwrap_or("")];
    let outcome = execute(words(&line), run);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.message);
    assert!(outcome.message.contains("too late"), "{}", outcome.message);
    assert!(outcome.message.contains("replay ok"), "{}", outcome.message);
    // The same file with another hash is a different flight: the replay differs, exit 1.
    let mut other = delivery;
    other.replay.hash = 1;
    ok(std::fs::write(&path, Recording::Delivery(other).to_text()))?;
    let outcome = execute(words(&line), run);
    ok(std::fs::remove_file(&path))?;
    assert_eq!(outcome.code, EXIT_FAILED, "{}", outcome.message);
    assert!(
        outcome.message.contains("replay differs"),
        "{}",
        outcome.message
    );
    Ok(())
}

#[test]
fn every_way_a_delivery_can_end_has_its_words_on_the_command_line() {
    let report = |delivery| Report {
        frames: 1,
        state_hash: 0,
        mean_cpu_ms: 0.0,
        flight: Outcome::Flying,
        gas: 0.0,
        verdict: None,
        delivery,
    };
    let cases = [
        (Verdict::Won { points: 913.0 }, "delivered, 913 points"),
        (Verdict::Lost(Loss::Late), "too late"),
        (Verdict::Lost(Loss::Lost), "lost in space"),
        (Verdict::Lost(Loss::TimedOut), "took too long"),
    ];
    for (verdict, text) in cases {
        let outcome = execute(words(&[]), |_| Ok(report(Some(verdict))));
        assert_eq!(outcome.code, EXIT_OK);
        assert!(outcome.message.contains(text), "{}", outcome.message);
    }
    let none = execute(words(&[]), |_| Ok(report(None)));
    assert!(!none.message.contains("deliver"), "{}", none.message);
}

#[test]
fn practice_is_a_flag_and_the_controls_have_enter() -> Result<(), String> {
    let args = ok(Args::parse(["--practice".to_owned()]))?;
    assert_eq!(args.play, Play::Practice);
    assert_eq!(
        ok(Args::parse(Vec::<String>::new()))?.play,
        Play::Deliveries
    );
    let mut controls = ok(Controls::new())?;
    controls.apply(&down(KeyCode::Enter));
    assert!(controls.requests().confirm);
    controls.begin_frame();
    assert!(!controls.requests().confirm, "pressed once, not held");
    Ok(())
}
