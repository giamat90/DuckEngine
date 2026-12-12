use crate::common::{FIXED, Failure, Recorder, fire, game, guide_len, run, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::game::{Game, MAX_SHOTS};
use base::math::Vec2;

fn shot() -> Aim {
    Aim::new(0.0, 0.1, 30.0)
}

#[test]
fn a_new_game_draws_the_floor_and_the_three_hundred_boxes() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    let report = step(&mut game, Requests::default(), &mut draw)?;
    assert_eq!(report.extracted as usize, FIXED);
    assert_eq!(draw.instances.len() - guide_len(&game), FIXED);
    assert_eq!(game.shots_left(), MAX_SHOTS);
    Ok(())
}

#[test]
fn the_tower_stands_still_when_nothing_hits_it() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, Requests::default(), &mut draw)?;
    let before = draw.top();
    run(&mut game, 240, &mut draw)?;
    // Ten soft contacts settle a few millimetres each under the weight above them.
    assert!(
        (draw.top() - before).abs() < 0.06,
        "{} against {before}",
        draw.top()
    );
    Ok(())
}

#[test]
fn firing_adds_a_ball_and_uses_a_shot() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, Requests::default(), &mut draw)?;
    let report = step(&mut game, fire(shot()), &mut draw)?;
    assert_eq!(report.fired, 1);
    assert_eq!(game.shots_left(), MAX_SHOTS - 1);
    assert_eq!(draw.instances.len() - guide_len(&game), FIXED + 1);
    Ok(())
}

#[test]
fn a_shot_that_is_not_asked_for_does_not_fire() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    run(&mut game, 5, &mut draw)?;
    assert_eq!(game.shots_left(), MAX_SHOTS);
    assert_eq!(draw.instances.len() - guide_len(&game), FIXED);
    Ok(())
}

#[test]
fn the_cannon_has_a_few_shots_and_then_no_more() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for _ in 0..MAX_SHOTS + 3 {
        step(&mut game, fire(shot()), &mut draw)?;
    }
    assert_eq!(game.shots_left(), 0);
    assert_eq!(
        draw.instances.len() - guide_len(&game),
        FIXED + MAX_SHOTS as usize
    );
    Ok(())
}

#[test]
fn a_ball_flies_toward_the_tower_and_knocks_it_down() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, Requests::default(), &mut draw)?;
    let before = draw.top();
    step(&mut game, fire(Aim::new(0.0, 0.05, 40.0)), &mut draw)?;
    run(&mut game, 300, &mut draw)?;
    assert!(
        draw.top() < before - 0.4,
        "the top of the tower is at {} from {before}",
        draw.top()
    );
    Ok(())
}

#[test]
fn the_aim_is_changed_by_the_turn_lift_and_power_requests() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    let start = game.aim();
    step(
        &mut game,
        Requests {
            turn: 1.0,
            lift: 1.0,
            power: 1.0,
            ..Requests::default()
        },
        &mut draw,
    )?;
    let now = game.aim();
    assert!(now.yaw() > start.yaw() && now.pitch() > start.pitch() && now.power() > start.power());
    Ok(())
}

#[test]
fn the_aim_set_outright_wins_over_the_keys_of_the_frame() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(
        &mut game,
        Requests {
            turn: 1.0,
            aim_to: Some(shot()),
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert_eq!(game.aim(), shot());
    Ok(())
}

#[test]
fn a_reset_gives_the_tower_and_the_shots_back() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.05, 40.0)), &mut draw)?;
    run(&mut game, 120, &mut draw)?;
    step(
        &mut game,
        Requests {
            reset: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert_eq!(game.shots_left(), MAX_SHOTS);
    assert_eq!(draw.instances.len() - guide_len(&game), FIXED);
    assert_eq!(
        game.aim(),
        Aim::new(0.0, 0.05, 40.0),
        "the aim stays as it was"
    );
    let mut fresh = self::game()?;
    let mut fresh_draw = Recorder::default();
    step(&mut fresh, Requests::default(), &mut fresh_draw)?;
    assert_eq!(game.state_hash(), fresh.state_hash());
    Ok(())
}

fn script(game: &mut Game, draw: &mut Recorder) -> Result<u64, Failure> {
    for frame in 0..400u32 {
        let requests = match frame {
            10 => fire(Aim::new(0.0, 0.1, 35.0)),
            150 => fire(Aim::new(0.2, 0.2, 30.0)),
            _ => Requests::default(),
        };
        step(game, requests, draw)?;
    }
    Ok(game.state_hash())
}

#[test]
fn the_same_script_gives_the_same_state_hash_twice() -> Result<(), Failure> {
    let first = script(&mut game()?, &mut Recorder::default())?;
    let second = script(&mut game()?, &mut Recorder::default())?;
    assert_eq!(first, second);
    let untouched = {
        let mut game = game()?;
        run(&mut game, 400, &mut Recorder::default())?;
        game.state_hash()
    };
    assert_ne!(first, untouched, "the shots changed the world");
    Ok(())
}

#[test]
fn the_hash_is_the_same_on_one_and_on_four_workers() -> Result<(), Failure> {
    use jobs::pool::WorkStealingPool;
    use physics::d3::SolverExecution;
    use platform::threads::StdThreads;
    use std::sync::Arc;
    let serial = script(&mut game()?, &mut Recorder::default())?;
    for workers in [1, 4] {
        let mut game = game()?;
        let pool = WorkStealingPool::new(workers, &StdThreads::new())?;
        game.set_execution(SolverExecution {
            scheduler: Some(Arc::new(pool)),
            simd: false,
            chunk: physics::d3::DEFAULT_CHUNK,
        });
        assert_eq!(
            script(&mut game, &mut Recorder::default())?,
            serial,
            "{workers} workers"
        );
    }
    Ok(())
}

#[test]
fn the_camera_follows_a_drag_and_the_wheel() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    let yaw = game.orbit().yaw();
    let distance = game.orbit().distance();
    step(
        &mut game,
        Requests {
            orbit: Vec2::new(30.0, 0.0),
            zoom: 2.0,
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert!(game.orbit().yaw() < yaw);
    assert!(game.orbit().distance() < distance);
    Ok(())
}

#[test]
fn a_view_with_a_zero_side_is_refused() {
    assert!(Game::new(crate::common::texture(), (0, 450)).is_err());
}
