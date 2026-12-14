//! Card 9-177: the delivery game without a window. The choice of a mission and a thrust, the
//! transit on the map, the docking, the verdict, going back to the choice, and the delivery file.

use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::clock::{DAY, LEVELS};
use app_space_courier::controls::{MapRequests, Requests};
use app_space_courier::delivery::{Delivery, Loss, MISSIONS, Phase, Verdict};
use app_space_courier::demo;
use app_space_courier::game::{Game, STANDARD_THRUST, Stage, THRUSTS, TRANSIT_LEVEL};
use app_space_courier::game_text::lines;
use app_space_courier::planner::DEFAULT_ACCELERATION;
use app_space_courier::recording::{DELIVERY_HEADER, DeliveryReplay, Recording};
use app_space_courier::replay::{Event, MAX_FILE_BYTES, ParseError, Replay};
use app_space_courier::thrusters::Keys;
use std::fmt::Debug;

/// One second of real time, in ticks (nanoseconds).
const SECOND: u64 = 1_000_000_000;

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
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

fn enter() -> Requests {
    Requests {
        confirm: true,
        ..Requests::default()
    }
}

fn reset() -> Requests {
    Requests {
        reset: true,
        ..Requests::default()
    }
}

fn keys(keys: Keys) -> Requests {
    Requests {
        keys,
        ..Requests::default()
    }
}

fn hold() -> Requests {
    Requests {
        toggle_hold: true,
        ..Requests::default()
    }
}

/// A game with `mission` and thrust number `thrust` chosen, not started.
fn chosen(mission: usize, thrust: usize) -> Result<Game, String> {
    let mut game = ok(Game::new())?;
    ok(game.frame(key(mission), STEP_TICKS))?;
    for _ in 0..THRUSTS.len() {
        ok(game.frame(key(3), STEP_TICKS))?;
    }
    for _ in 0..thrust {
        ok(game.frame(key(4), STEP_TICKS))?;
    }
    assert_eq!((game.mission(), game.thrust()), (mission, thrust));
    Ok(game)
}

/// A game in its transit.
fn started(mission: usize, thrust: usize) -> Result<Game, String> {
    let mut game = chosen(mission, thrust)?;
    ok(game.frame(enter(), STEP_TICKS))?;
    assert_eq!(game.stage(), Stage::Transit);
    Ok(game)
}

/// Lets the transit run at a week a second until it ends.
fn arrive(game: &mut Game) -> Result<(), String> {
    ok(game.frame(key(4), SECOND))?;
    for _ in 0..100 {
        if game.stage() != Stage::Transit {
            return Ok(());
        }
        ok(game.frame(Requests::default(), SECOND))?;
    }
    Err("the transit never ended".to_owned())
}

/// A game at the start of its docking.
fn docking(mission: usize, thrust: usize) -> Result<Game, String> {
    let mut game = started(mission, thrust)?;
    arrive(&mut game)?;
    assert_eq!(game.stage(), Stage::Docking);
    Ok(game)
}

/// Flies the demo keys until the delivery is over; returns the steps flown.
fn fly_demo(game: &mut Game) -> Result<u32, String> {
    for step in 0..4000 {
        ok(game.frame(keys(demo::keys(step)), STEP_TICKS))?;
        if game.stage() == Stage::Over {
            return Ok(step + 1);
        }
    }
    Err("the demo did not end the delivery".to_owned())
}

fn won_points(verdict: Option<Verdict>) -> Result<f64, String> {
    match verdict {
        Some(Verdict::Won { points }) => Ok(points),
        other => Err(format!("not won: {other:?}")),
    }
}

// ---- the choice ----

#[test]
fn a_new_game_waits_at_the_choice_with_the_first_mission_and_the_standard_thrust()
-> Result<(), String> {
    let game = ok(Game::new())?;
    assert_eq!(game.stage(), Stage::Choose);
    assert_eq!(game.mission(), 0);
    assert_eq!(game.thrust(), STANDARD_THRUST);
    assert!((game.acceleration() - DEFAULT_ACCELERATION).abs() < 1.0e-12);
    let delivery = game.delivery().ok_or("no trip")?;
    assert_eq!(delivery.mission().name, MISSIONS[0].name);
    assert_eq!(delivery.phase(), Phase::Transit);
    assert_eq!(game.verdict(), None);
    assert!(
        game.recording().is_none(),
        "nothing to record at the choice"
    );
    Ok(())
}

#[test]
fn keys_one_to_three_choose_the_mission_and_four_and_five_the_thrust() -> Result<(), String> {
    let mut game = ok(Game::new())?;
    for mission in [2, 1, 0, 2] {
        ok(game.frame(key(mission), STEP_TICKS))?;
        assert_eq!(game.mission(), mission);
        let name = game.delivery().map(|d| d.mission().name);
        assert_eq!(name, Some(MISSIONS[mission].name), "the preview follows");
    }
    ok(game.frame(key(0), STEP_TICKS))?;
    ok(game.frame(key(3), STEP_TICKS))?;
    assert_eq!(game.thrust(), STANDARD_THRUST - 1);
    ok(game.frame(key(3), STEP_TICKS))?;
    assert_eq!(game.thrust(), 0, "not below the first thrust");
    for _ in 0..THRUSTS.len() + 2 {
        ok(game.frame(key(4), STEP_TICKS))?;
    }
    assert_eq!(game.thrust(), THRUSTS.len() - 1, "not above the last");
    assert!((game.acceleration() - THRUSTS[THRUSTS.len() - 1]).abs() < 1.0e-12);
    // Nothing else changes the choice.
    ok(game.frame(Requests::default(), STEP_TICKS))?;
    assert_eq!((game.mission(), game.thrust()), (0, THRUSTS.len() - 1));
    Ok(())
}

#[test]
fn a_thrust_the_planner_refuses_shows_no_trip_and_enter_does_nothing() -> Result<(), String> {
    // Jupiter with the biggest thrust needs more gas than the mission has.
    let mut game = chosen(2, THRUSTS.len() - 1)?;
    assert!(game.delivery().is_none());
    ok(game.frame(enter(), STEP_TICKS))?;
    assert_eq!(game.stage(), Stage::Choose);
    // 0.1 is still too much for Jupiter, 0.05 is not.
    ok(game.frame(key(3), STEP_TICKS))?;
    assert!(game.delivery().is_none());
    ok(game.frame(key(3), STEP_TICKS))?;
    assert!(game.delivery().is_some(), "a gentler thrust has a trip");
    Ok(())
}

// ---- the transit ----

#[test]
fn enter_starts_the_transit_with_the_clock_at_the_departure_and_a_day_a_second()
-> Result<(), String> {
    let mut game = chosen(0, STANDARD_THRUST)?;
    let depart = game.delivery().ok_or("no trip")?.plan().depart;
    ok(game.frame(enter(), STEP_TICKS))?;
    assert_eq!(game.stage(), Stage::Transit);
    assert!((game.map().clock().seconds() - depart).abs() < 1.0e-6);
    assert!((game.map().clock().rate() - LEVELS[TRANSIT_LEVEL]).abs() < 1.0e-9);
    ok(game.frame(Requests::default(), SECOND))?;
    let passed = game.map().clock().seconds() - depart;
    assert!((passed - DAY).abs() < 1.0, "a day passed: {passed}");
    Ok(())
}

#[test]
fn the_map_shows_the_ship_on_its_planned_path() -> Result<(), String> {
    let mut game = started(0, STANDARD_THRUST)?;
    let plan = *game.delivery().ok_or("no trip")?.plan();
    // The scene axes are x, ecliptic north, minus ecliptic y.
    let scene = |t: f64| {
        let p = plan.position_at(t);
        (p.x, p.z, -p.y)
    };
    let start = game.map().ship();
    let first = scene(plan.depart);
    assert!((start.x - first.0).abs() < 1.0 && (start.z - first.2).abs() < 1.0);
    ok(game.frame(Requests::default(), SECOND))?;
    let now = game.map().ship();
    let expected = scene(game.map().clock().seconds());
    assert!((now.x - expected.0).abs() < 1.0, "x");
    assert!((now.y - expected.1).abs() < 1.0, "y");
    assert!((now.z - expected.2).abs() < 1.0, "z");
    assert!(
        now.minus(start).length() > 1.0e7,
        "the ship left its start in a day"
    );
    Ok(())
}

#[test]
fn the_keys_of_the_transit_set_the_rate_and_look_at_the_next_body_and_r_goes_back()
-> Result<(), String> {
    let mut game = started(1, STANDARD_THRUST)?;
    assert_eq!(
        game.map().focus(),
        MISSIONS[1].to,
        "the focus is the destination"
    );
    ok(game.frame(key(1), STEP_TICKS))?;
    assert!((game.map().clock().rate() - LEVELS[1]).abs() < 1.0e-9);
    let tab = Requests {
        map: MapRequests {
            next_focus: true,
            ..MapRequests::default()
        },
        ..Requests::default()
    };
    ok(game.frame(tab, STEP_TICKS))?;
    assert_ne!(game.map().focus(), MISSIONS[1].to);
    ok(game.frame(reset(), STEP_TICKS))?;
    assert_eq!(game.stage(), Stage::Choose);
    assert_eq!((game.mission(), game.thrust()), (1, STANDARD_THRUST));
    Ok(())
}

#[test]
fn the_destination_that_the_map_does_not_show_is_added_for_the_jupiter_run() -> Result<(), String> {
    let game = started(2, 0)?;
    let shown: Vec<_> = game.map().bodies().collect();
    assert!(shown.contains(&MISSIONS[2].to));
    assert_eq!(game.map().focus(), MISSIONS[2].to);
    let moon = started(0, STANDARD_THRUST)?;
    assert_eq!(moon.map().bodies().count(), 4, "the Moon run adds no body");
    Ok(())
}

#[test]
fn every_mission_arrives_and_starts_the_docking_at_the_arrival_time() -> Result<(), String> {
    for mission in 0..MISSIONS.len() {
        let mut game = started(mission, STANDARD_THRUST)?;
        let arrive_at = game.delivery().ok_or("no trip")?.plan().arrive;
        arrive(&mut game)?;
        assert_eq!(game.stage(), Stage::Docking, "mission {mission}");
        assert!(game.map().clock().seconds() >= arrive_at);
        let delivery = game.delivery().ok_or("no delivery")?;
        assert_eq!(delivery.phase(), Phase::Docking);
        assert!(delivery.eva().is_some());
        assert_eq!(game.docking_steps(), 0);
        assert_eq!(game.verdict(), None);
    }
    Ok(())
}

#[test]
fn a_trip_past_the_deadline_is_over_on_arrival_without_a_docking() -> Result<(), String> {
    // The Jupiter run with the gentlest thrust takes longer than its 150 days.
    let mut game = started(2, 0)?;
    arrive(&mut game)?;
    assert_eq!(game.stage(), Stage::Over);
    assert_eq!(game.verdict(), Some(Verdict::Lost(Loss::Late)));
    let delivery = game.delivery().ok_or("no delivery")?;
    assert!(delivery.eva().is_none());
    Ok(())
}

// ---- the docking ----

#[test]
fn the_docking_is_the_flight_of_the_delivery_with_the_keys_held() -> Result<(), String> {
    let mut game = docking(0, STANDARD_THRUST)?;
    let steps = fly_demo(&mut game)?;
    let points = won_points(game.verdict())?;
    assert!((400.0..=1000.0).contains(&points), "points {points}");
    // The same keys on the delivery alone end the same way.
    let mut bare = ok(Delivery::new(0, THRUSTS[STANDARD_THRUST]))?;
    ok(bare.travel())?;
    for step in 0..steps {
        ok(bare.dock_step(demo::keys(step)))?;
    }
    assert_eq!(game.verdict(), bare.verdict());
    assert_eq!(game.state_hash(), bare.state_hash());
    assert_eq!(game.docking_steps(), steps);
    Ok(())
}

#[test]
fn a_frame_runs_the_steps_its_time_amounts_to_and_none_after_the_end() -> Result<(), String> {
    let mut game = docking(0, STANDARD_THRUST)?;
    assert_eq!(ok(game.frame(Requests::default(), 3 * STEP_TICKS))?, 3);
    assert_eq!(game.docking_steps(), 3);
    fly_demo(&mut game)?;
    let steps = game.docking_steps();
    assert_eq!(ok(game.frame(keys(demo::keys(1)), 5 * STEP_TICKS))?, 0);
    assert_eq!(game.docking_steps(), steps, "the verdict stops the flight");
    Ok(())
}

#[test]
fn pushing_until_the_gas_is_gone_loses_and_idling_times_out() -> Result<(), String> {
    let mut game = docking(0, STANDARD_THRUST)?;
    let push = keys(Keys {
        push: [1, 0, 0],
        turn: [0, 0, 0],
    });
    while game.stage() == Stage::Docking {
        ok(game.frame(push, STEP_TICKS))?;
    }
    assert_eq!(game.verdict(), Some(Verdict::Lost(Loss::Lost)));
    let mut idle = docking(1, STANDARD_THRUST)?;
    for _ in 0..18_001 {
        ok(idle.frame(Requests::default(), STEP_TICKS))?;
    }
    assert_eq!(idle.verdict(), Some(Verdict::Lost(Loss::TimedOut)));
    assert_eq!(idle.stage(), Stage::Over);
    Ok(())
}

#[test]
fn r_after_a_verdict_goes_back_to_the_choice_with_the_same_mission_and_thrust() -> Result<(), String>
{
    let mut game = docking(1, 2)?;
    fly_demo(&mut game)?;
    assert_eq!(game.stage(), Stage::Over);
    ok(game.frame(reset(), STEP_TICKS))?;
    assert_eq!(game.stage(), Stage::Choose);
    assert_eq!((game.mission(), game.thrust()), (1, 2));
    assert_eq!(game.verdict(), None);
    assert_eq!(game.docking_steps(), 0);
    // The run that was left is still there to be written to a file; a new run replaces it.
    let kept = game.recording().ok_or("the last run was lost")?;
    assert_eq!((kept.mission, kept.thrust), (1, 2));
    assert!(kept.replay.steps > 100);
    // And it can be played again.
    ok(game.frame(enter(), STEP_TICKS))?;
    arrive(&mut game)?;
    assert_eq!(game.stage(), Stage::Docking);
    Ok(())
}

// ---- recording and playing back ----

#[test]
fn there_is_nothing_to_record_before_the_docking() -> Result<(), String> {
    assert!(chosen(0, 1)?.recording().is_none());
    assert!(started(0, 1)?.recording().is_none());
    let docking = docking(0, 1)?;
    let recording = docking.recording().ok_or("no recording")?;
    assert_eq!((recording.mission, recording.thrust), (0, 1));
    assert_eq!(recording.replay.steps, 0);
    Ok(())
}

/// Plays `recording` back with no help and returns the game at the end.
fn play_back(recording: &DeliveryReplay) -> Result<Game, String> {
    let mut game = ok(Game::replaying(recording))?;
    for _ in 0..30_000 {
        if game.replay_finished() {
            return Ok(game);
        }
        ok(game.frame(Requests::default(), STEP_TICKS))?;
    }
    Err("the playback never finished".to_owned())
}

#[test]
fn a_recorded_win_plays_back_to_the_same_points_and_hash_through_the_file() -> Result<(), String> {
    for (mission, thrust) in [(0, 1), (1, 2), (2, 1)] {
        let mut game = docking(mission, thrust)?;
        fly_demo(&mut game)?;
        let recording = game.recording().ok_or("no recording")?;
        let text = Recording::Delivery(recording).to_text();
        let Recording::Delivery(read) = ok(Recording::parse(&text))? else {
            return Err("a flight came back".to_owned());
        };
        let played = play_back(&read)?;
        let agreement = played.replay_verdict().ok_or("no verdict")?;
        assert!(agreement.agrees(), "{mission}: {agreement}");
        assert_eq!(played.verdict(), game.verdict());
        let (a, b) = (won_points(played.verdict())?, won_points(game.verdict())?);
        assert!((a - b).abs() < 0.5, "{a} {b}");
    }
    Ok(())
}

/// A docking of `steps` steps with a short yaw at the start, and the hold switched at `hold_at`.
fn yawed(hold_at: Option<u32>, steps: u32) -> Result<Game, String> {
    let mut game = docking(0, 1)?;
    for step in 0..steps {
        let yaw = i8::from(step < 10);
        let mut requests = keys(Keys {
            push: [0, 0, 0],
            turn: [0, yaw, 0],
        });
        requests.toggle_hold = hold_at == Some(step);
        ok(game.frame(requests, STEP_TICKS))?;
    }
    Ok(game)
}

#[test]
fn a_hold_switched_in_the_docking_is_recorded_and_played_back() -> Result<(), String> {
    let game = yawed(Some(50), 300)?;
    let recording = game.recording().ok_or("no recording")?;
    assert!(
        recording
            .replay
            .events
            .iter()
            .any(|event| matches!(event, Event::Hold { step: 50 })),
        "{:?}",
        recording.replay.events
    );
    let played = play_back(&recording)?;
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    assert_eq!(played.state_hash(), game.state_hash());
    // The hold really changes the flight: with it on, the spin stops; switched off, it stays.
    assert_ne!(yawed(None, 300)?.state_hash(), game.state_hash());
    // A hold pressed when the delivery is not docking does nothing.
    let mut waiting = started(0, 1)?;
    ok(waiting.frame(hold(), STEP_TICKS))?;
    assert_eq!(waiting.stage(), Stage::Transit);
    Ok(())
}

#[test]
fn a_late_trip_and_a_loss_and_a_timeout_play_back_too() -> Result<(), String> {
    let mut late = started(2, 0)?;
    arrive(&mut late)?;
    let recording = late.recording().ok_or("no recording")?;
    assert_eq!((recording.replay.steps, recording.replay.hash), (0, 0));
    let played = play_back(&recording)?;
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    assert_eq!(played.verdict(), Some(Verdict::Lost(Loss::Late)));

    let mut lost = docking(0, 1)?;
    let push = keys(Keys {
        push: [1, 0, 0],
        turn: [0, 0, 0],
    });
    while lost.stage() != Stage::Over {
        ok(lost.frame(push, STEP_TICKS))?;
    }
    let played = play_back(&lost.recording().ok_or("no recording")?)?;
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    assert_eq!(played.verdict(), Some(Verdict::Lost(Loss::Lost)));

    let mut idle = docking(1, 1)?;
    for _ in 0..18_001 {
        ok(idle.frame(Requests::default(), STEP_TICKS))?;
    }
    let played = play_back(&idle.recording().ok_or("no recording")?)?;
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    assert_eq!(played.verdict(), Some(Verdict::Lost(Loss::TimedOut)));
    Ok(())
}

#[test]
fn a_flight_cut_short_plays_back_to_the_same_hash() -> Result<(), String> {
    let mut game = docking(0, 1)?;
    for step in 0..500 {
        ok(game.frame(keys(demo::keys(step)), STEP_TICKS))?;
    }
    assert_eq!(game.stage(), Stage::Docking);
    let recording = game.recording().ok_or("no recording")?;
    assert_eq!(recording.replay.steps, 500);
    let played = play_back(&recording)?;
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    assert_eq!(played.stage(), Stage::Docking);
    Ok(())
}

#[test]
fn the_pilot_cannot_change_a_playback() -> Result<(), String> {
    let mut game = docking(0, 1)?;
    fly_demo(&mut game)?;
    let recording = game.recording().ok_or("no recording")?;
    let mut played = ok(Game::replaying(&recording))?;
    ok(played.frame(reset(), STEP_TICKS))?;
    assert_eq!(
        played.stage(),
        Stage::Docking,
        "R does nothing in a playback"
    );
    assert_eq!(
        played.docking_steps(),
        1,
        "the frame ran the recording's step"
    );
    ok(played.frame(
        keys(Keys {
            push: [1, 0, 0],
            turn: [0, 0, 0],
        }),
        STEP_TICKS,
    ))?;
    assert_eq!(played.docking_steps(), 2);
    while !played.replay_finished() {
        ok(played.frame(
            keys(Keys {
                push: [-1, 1, 1],
                turn: [1, 1, 1],
            }),
            STEP_TICKS,
        ))?;
    }
    assert!(played.replay_verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn a_playback_of_a_mission_or_thrust_that_does_not_exist_is_refused() {
    let replay = Replay {
        steps: 0,
        events: vec![],
        hash: 0,
    };
    for (mission, thrust) in [(MISSIONS.len(), 0), (0, THRUSTS.len())] {
        let recording = DeliveryReplay {
            mission,
            thrust,
            replay: replay.clone(),
        };
        assert!(Game::replaying(&recording).is_err(), "{mission} {thrust}");
    }
}

// ---- the file ----

fn sample() -> DeliveryReplay {
    DeliveryReplay {
        mission: 1,
        thrust: 2,
        replay: Replay {
            steps: 7,
            events: vec![Event::Hold { step: 3 }],
            hash: 0xABCD,
        },
    }
}

#[test]
fn a_delivery_file_is_two_lines_and_a_replay_and_reads_back() -> Result<(), String> {
    let text = Recording::Delivery(sample()).to_text();
    assert!(
        text.starts_with(&format!(
            "{DELIVERY_HEADER} 1\nmission 1\nthrust 2\nduck-courier-replay 1\n"
        )),
        "{text}"
    );
    assert_eq!(ok(Recording::parse(&text))?, Recording::Delivery(sample()));
    let crlf = text.replace('\n', "\r\n");
    assert_eq!(ok(Recording::parse(&crlf))?, Recording::Delivery(sample()));
    Ok(())
}

#[test]
fn a_flight_file_still_reads_as_a_flight() -> Result<(), String> {
    let flight = sample().replay;
    let text = flight.to_text();
    assert_eq!(
        ok(Recording::parse(&text))?,
        Recording::Flight(flight.clone())
    );
    assert_eq!(Recording::Flight(flight).to_text(), text);
    Ok(())
}

#[test]
fn a_delivery_file_that_is_not_exactly_what_was_written_is_refused() {
    let good = Recording::Delivery(sample()).to_text();
    let inner = sample().replay.to_text();
    let cases: Vec<(String, ParseError)> = vec![
        (
            good.replace("courier-delivery 1", "courier-delivery 2"),
            ParseError::Version,
        ),
        (
            good.replace("courier-delivery 1", "courier-delivery 1 x"),
            ParseError::Version,
        ),
        (
            good.replace("courier-delivery 1", "courier-deliveryX 1"),
            ParseError::Header,
        ),
        (
            good.replace("courier-delivery 1", "courier-delivery9 1"),
            ParseError::Header,
        ),
        (good.replace("mission 1", "mission 3"), ParseError::Choice),
        (good.replace("thrust 2", "thrust 4"), ParseError::Choice),
        (good.replace("mission 1", "mission 01"), ParseError::Number),
        (good.replace("mission 1", "mission -1"), ParseError::Number),
        (good.replace("mission 1", "mission 1 2"), ParseError::Extra),
        (good.replace("mission 1\n", ""), ParseError::Missing),
        (good.replace("thrust 2\n", ""), ParseError::Missing),
        (good.replace(&inner, ""), ParseError::Header),
        (
            format!("{DELIVERY_HEADER} 1\nmission 1\nthrust 2\n"),
            ParseError::Header,
        ),
        (
            good.replace("duck-courier-replay 1", "duck-courier-replay 9"),
            ParseError::Version,
        ),
        (format!("{good}more\n"), ParseError::Extra),
        (
            format!("{good}{}", " ".repeat(MAX_FILE_BYTES)),
            ParseError::TooLong,
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(Recording::parse(&text), Err(expected), "{text}");
    }
}

#[test]
fn a_recording_longer_than_the_delivery_ends_when_the_delivery_does_and_disagrees()
-> Result<(), String> {
    let mut game = docking(0, 1)?;
    fly_demo(&mut game)?;
    let mut recording = game.recording().ok_or("no recording")?;
    recording.replay.steps += 500;
    let played = play_back(&recording)?;
    assert_eq!(played.stage(), Stage::Over);
    assert!(!played.replay_verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn a_playback_of_a_trip_the_planner_refuses_is_an_error_with_words() {
    // Jupiter with thrust 0.2 needs more gas than the mission has.
    let recording = DeliveryReplay {
        mission: 2,
        thrust: THRUSTS.len() - 1,
        replay: Replay {
            steps: 0,
            events: vec![],
            hash: 0,
        },
    };
    let Err(error) = Game::replaying(&recording) else {
        panic!("the trip was planned");
    };
    assert!(error.to_string().contains("cannot be planned"), "{error}");
}

#[test]
fn the_words_of_the_choice_and_the_transit_carry_the_numbers_of_the_trip() -> Result<(), String> {
    let words = |game: &Game| -> Vec<String> {
        lines(game).iter().map(|l| l.as_str().to_owned()).collect()
    };
    let moon = chosen(0, STANDARD_THRUST)?;
    let w = words(&moon);
    assert_eq!(
        &w[..5],
        [
            "MOON RUN",
            "TRIP 2.1 DAYS",
            "GAS 1.4 OF 5",
            "LIMIT 3 DAYS",
            "THRUST 0.05 M/S2"
        ]
    );
    // A trip past its deadline says so.
    let late = chosen(2, 0)?;
    assert_eq!(words(&late)[3], "LIMIT 150 DAYS LATE");
    // A refused trip says so and shows no numbers.
    let refused = chosen(2, THRUSTS.len() - 1)?;
    assert_eq!(
        &words(&refused)[1..3],
        ["NO TRIP WITH THIS", "TOO MUCH GAS"]
    );
    // The transit counts the days left: a day after the departure of a 2.1-day trip.
    let mut transit = started(0, STANDARD_THRUST)?;
    ok(transit.frame(Requests::default(), SECOND))?;
    let plan = *transit.delivery().ok_or("no trip")?.plan();
    let left = (plan.arrive - transit.map().clock().seconds()) / DAY;
    let w = words(&transit);
    assert_eq!(w[4], format!("ETA {left:.1} DAYS"));
    assert!((1.0..1.2).contains(&left), "{left}");
    assert_eq!(w[2], "RATE X86400");
    // The verdict screen of a late trip gives the trip and the limit.
    let mut over = started(2, 0)?;
    arrive(&mut over)?;
    let w = words(&over);
    assert_eq!(&w[1..4], ["TOO LATE", "TRIP 185.4 DAYS", "LIMIT 150 DAYS"]);
    Ok(())
}
