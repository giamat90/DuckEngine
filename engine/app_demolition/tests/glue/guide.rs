//! The aim guide against the real ball: the path it draws is the path the physics gives.

use crate::common::{Failure, Recorder, STEP_TICKS, fire, game, guide_len, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::guide::STEPS_PER_DOT;
use app_demolition::level::Outcome;

/// The index of the ball among the instances of the scene: after the floor and the tower.
const BALL: usize = 301;

#[test]
fn the_dots_of_the_guide_are_where_the_ball_is_after_those_steps() -> Result<(), Failure> {
    let aim = Aim::new(0.1, 0.6, 40.0);
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(
        &mut game,
        Requests {
            aim_to: Some(aim),
            ..Requests::default()
        },
        &mut draw,
    )?;
    let dots = game.guide().dots().to_vec();
    assert!(dots.len() >= 3, "{}", dots.len());
    // The frame that fires also runs the first physics step of the ball.
    step(&mut game, fire(aim), &mut draw)?;
    let mut ball = vec![draw.position(BALL)];
    for _ in 1..dots.len() * STEPS_PER_DOT {
        step(&mut game, Requests::default(), &mut draw)?;
        ball.push(draw.position(BALL));
    }
    for (n, dot) in dots.iter().enumerate() {
        let at = ball[(n + 1) * STEPS_PER_DOT - 1];
        let gap =
            ((at[0] - dot.x).powi(2) + (at[1] - dot.y).powi(2) + (at[2] - dot.z).powi(2)).sqrt();
        assert!(gap < 0.01, "dot {n} is {gap} m from the ball");
    }
    Ok(())
}

#[test]
fn the_marker_is_where_the_ball_first_touches_the_tower() -> Result<(), Failure> {
    let aim = Aim::new(0.0, 0.05, 36.0);
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(
        &mut game,
        Requests {
            aim_to: Some(aim),
            ..Requests::default()
        },
        &mut draw,
    )?;
    let marker = game.guide().hit().ok_or("no hit predicted")?;
    step(&mut game, fire(aim), &mut draw)?;
    let mut touched = None;
    for _ in 0..120 {
        step(&mut game, Requests::default(), &mut draw)?;
        if !game.impacts().is_empty() {
            touched = Some(draw.position(BALL));
            break;
        }
    }
    let at = touched.ok_or("the ball touched nothing")?;
    // The step it was heard on is the one after the touch, and a ball moves 0.6 m in one.
    assert!(
        (at[0] - marker.x).abs() < 0.8,
        "x {} against {}",
        at[0],
        marker.x
    );
    assert!(
        (at[1] - marker.y).abs() < 0.5,
        "y {} against {}",
        at[1],
        marker.y
    );
    assert!(
        (at[2] - marker.z).abs() < 0.3,
        "z {} against {}",
        at[2],
        marker.z
    );
    Ok(())
}

#[test]
fn the_guide_follows_the_aim_and_goes_when_no_shot_can_be_fired() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(
        &mut game,
        Requests {
            aim_to: Some(Aim::new(0.0, 0.05, 36.0)),
            ..Requests::default()
        },
        &mut draw,
    )?;
    let straight = game.guide().hit().ok_or("no hit")?;
    step(
        &mut game,
        Requests {
            aim_to: Some(Aim::new(0.3, 0.05, 36.0)),
            ..Requests::default()
        },
        &mut draw,
    )?;
    let turned = game.guide().hit().ok_or("no hit")?;
    assert!(
        turned.z < straight.z - 1.0,
        "turned to the left: {} against {}",
        turned.z,
        straight.z
    );
    assert_eq!(draw.instances.len() - guide_len(&game), 301);
    for _ in 0..game.level().shots {
        step(&mut game, fire(Aim::default()), &mut draw)?;
    }
    step(&mut game, Requests::default(), &mut draw)?;
    assert!(
        game.guide().dots().is_empty() && game.guide().hit().is_none(),
        "no shot left"
    );
    assert_eq!(
        guide_len(&game),
        app_demolition::cannon::PIECES,
        "only the cannon is left"
    );
    Ok(())
}

#[test]
fn a_decided_game_shows_no_guide() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for _ in 0..game.level().shots {
        step(&mut game, fire(Aim::new(0.5, 0.0, 10.0)), &mut draw)?;
    }
    for _ in 0..320 {
        game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
    }
    assert_eq!(game.outcome(), Outcome::Lost);
    assert!(game.guide().hit().is_none());
    Ok(())
}

#[test]
fn the_guide_changes_nothing_in_the_physics() -> Result<(), Failure> {
    // The scripted game moves the aim, so the guide moves with it; the hash is that of before the
    // guide existed.
    let mut game = game()?;
    let mut draw = Recorder::default();
    for frame in 0..900 {
        game.frame(
            app_demolition::script::requests(frame),
            STEP_TICKS,
            &mut draw,
        )?;
    }
    assert_eq!(game.state_hash(), 0xa2fa_5e12_f3fc_b51d);
    Ok(())
}

/// The index of the wrecking ball among the instances of level 4: after the floor and 240 boxes.
const WRECKING_BALL: usize = 241;

#[test]
fn the_dots_of_the_swing_lie_on_the_path_of_the_real_ball_and_the_rod_holds_its_length()
-> Result<(), Failure> {
    let aim = Aim::new(0.0, 0.45, 40.0);
    let mut game = game()?;
    game.select_level(3)?;
    let mut draw = Recorder::default();
    step(
        &mut game,
        Requests {
            aim_to: Some(aim),
            ..Requests::default()
        },
        &mut draw,
    )?;
    let dots = game.guide().dots().to_vec();
    assert!(dots.len() >= 10, "{}", dots.len());
    step(&mut game, fire(aim), &mut draw)?;
    let mut path = vec![draw.position(WRECKING_BALL)];
    for _ in 0..240 {
        step(&mut game, Requests::default(), &mut draw)?;
        path.push(draw.position(WRECKING_BALL));
    }
    let distance = |a: [f32; 3], b: [f32; 3]| {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    for (n, dot) in dots.iter().enumerate() {
        let near = path
            .iter()
            .map(|at| distance(*at, dot.to_array()))
            .fold(f32::MAX, f32::min);
        assert!(near < 0.15, "dot {n} is {near} m from the path of the ball");
    }
    let anchor = app_demolition::pendulum::ANCHOR.to_array();
    for (n, at) in path.iter().enumerate() {
        let stretch = (distance(*at, anchor) - app_demolition::pendulum::rod_length(&aim)).abs();
        assert!(
            stretch < 0.005,
            "step {n}: the rod is {stretch} m off its length"
        );
    }
    Ok(())
}
