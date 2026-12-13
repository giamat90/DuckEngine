//! Record and replay through the public API: a game played with frames of uneven length records
//! its shots, and a replay of them, one physics step to a frame, ends on the same state hash.

use crate::common::{Failure, Recorder, STEP_TICKS, fire, game, run, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::game::{Game, MAX_SHOTS};
use app_demolition::replay::{Player, Replay, Shot};

/// A game played with frames of 0, 1, 2 or 3 steps' time, shots on some of them, `frames` frames.
fn play(game: &mut Game, frames: u32) -> Result<(), Failure> {
    let mut draw = Recorder::default();
    for frame in 0..frames {
        let ticks = STEP_TICKS * u64::from(frame % 4);
        let requests = match frame {
            7 => fire(Aim::new(0.0, 0.1, 35.0)),
            90 => fire(Aim::new(0.2, 0.2, 30.0)),
            91 => fire(Aim::new(-0.2, 0.05, 40.0)),
            _ => Requests::default(),
        };
        game.frame(requests, ticks, &mut draw)?;
    }
    Ok(())
}

/// Plays `replay` on a fresh game, frame by frame as the player asks.
fn replay(replay: Replay) -> Result<Game, Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    let mut player = Player::new(replay);
    while let Some((requests, ticks)) = player.next_frame(game.steps()) {
        game.frame(requests, ticks, &mut draw)?;
    }
    Ok(game)
}

#[test]
fn a_new_game_has_recorded_nothing() -> Result<(), Failure> {
    let game = game()?;
    let recorded = game.replay();
    assert_eq!(recorded.steps, 0);
    assert!(recorded.shots.is_empty());
    Ok(())
}

#[test]
fn a_game_records_each_shot_with_its_step_and_aim() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, Requests::default(), &mut draw)?;
    step(&mut game, Requests::default(), &mut draw)?;
    step(&mut game, fire(Aim::new(0.1, 0.2, 33.0)), &mut draw)?;
    let recorded = game.replay();
    assert_eq!(
        recorded.shots,
        vec![Shot {
            step: 2,
            aim: Aim::new(0.1, 0.2, 33.0)
        }]
    );
    assert_eq!(recorded.steps, 3);
    assert_eq!(recorded.hash, game.state_hash());
    Ok(())
}

#[test]
fn a_shot_the_cannon_cannot_fire_is_not_recorded() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for _ in 0..MAX_SHOTS + 4 {
        step(&mut game, fire(Aim::default()), &mut draw)?;
    }
    assert_eq!(game.replay().shots.len(), usize::try_from(MAX_SHOTS)?);
    Ok(())
}

#[test]
fn a_reset_starts_a_new_recording() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::default()), &mut draw)?;
    step(
        &mut game,
        Requests {
            reset: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    let recorded = game.replay();
    assert!(recorded.shots.is_empty());
    assert_eq!(recorded.steps, 1, "one step has run since the reset");
    Ok(())
}

#[test]
fn a_replay_ends_on_the_same_state_hash_as_the_game() -> Result<(), Failure> {
    let mut played = game()?;
    play(&mut played, 400)?;
    let recorded = played.replay();
    assert_eq!(recorded.shots.len(), 3);
    let again = replay(recorded.clone())?;
    assert_eq!(again.steps(), recorded.steps);
    assert_eq!(again.state_hash(), recorded.hash);
    assert_eq!(again.state_hash(), played.state_hash());
    Ok(())
}

#[test]
fn a_replay_read_back_from_its_text_still_ends_on_the_same_hash() -> Result<(), Failure> {
    let mut played = game()?;
    play(&mut played, 400)?;
    let text = played.replay().to_text();
    let again = replay(Replay::parse(&text)?)?;
    assert_eq!(again.state_hash(), played.state_hash());
    Ok(())
}

#[test]
fn the_shots_change_the_hash_so_the_check_means_something() -> Result<(), Failure> {
    let mut played = game()?;
    play(&mut played, 400)?;
    let mut recorded = played.replay();
    recorded.shots.pop();
    let without_the_last = replay(recorded)?;
    assert_ne!(without_the_last.state_hash(), played.state_hash());
    Ok(())
}

#[test]
fn a_replay_gives_the_same_hash_on_one_and_on_four_workers() -> Result<(), Failure> {
    use jobs::pool::WorkStealingPool;
    use physics::d3::SolverExecution;
    use platform::threads::StdThreads;
    use std::sync::Arc;
    let mut original = game()?;
    play(&mut original, 400)?;
    let recorded = original.replay();
    for workers in [1, 4] {
        let mut game = game()?;
        let pool = WorkStealingPool::new(workers, &StdThreads::new())?;
        game.set_execution(SolverExecution {
            scheduler: Some(Arc::new(pool)),
            simd: false,
            chunk: physics::d3::DEFAULT_CHUNK,
        });
        let mut draw = Recorder::default();
        let mut player = Player::new(recorded.clone());
        while let Some((requests, ticks)) = player.next_frame(game.steps()) {
            game.frame(requests, ticks, &mut draw)?;
        }
        assert_eq!(game.state_hash(), recorded.hash, "{workers} workers");
    }
    Ok(())
}

#[test]
fn a_game_reset_in_the_middle_replays_from_the_reset() -> Result<(), Failure> {
    let mut original = game()?;
    let mut draw = Recorder::default();
    step(&mut original, fire(Aim::new(0.3, 0.3, 20.0)), &mut draw)?;
    run(&mut original, 40, &mut draw)?;
    step(
        &mut original,
        Requests {
            reset: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    step(&mut original, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    run(&mut original, 90, &mut draw)?;
    let recorded = original.replay();
    assert_eq!(recorded.shots.len(), 1, "the shot before the reset is gone");
    assert_eq!(replay(recorded)?.state_hash(), original.state_hash());
    Ok(())
}
