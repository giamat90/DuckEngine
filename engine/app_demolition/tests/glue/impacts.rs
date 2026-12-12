//! The impacts of a game: where the physics says something was hit, for the sound to play.

use crate::common::{Failure, Recorder, fire, game, run, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::impact::{IMPACT_JOLT, PER_FRAME};

#[test]
fn a_tower_standing_still_makes_no_sound() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for frame in 0..180 {
        step(&mut game, Requests::default(), &mut draw)?;
        assert!(game.impacts().is_empty(), "frame {frame}");
    }
    Ok(())
}

#[test]
fn a_ball_that_is_fired_makes_no_sound_until_it_hits_something() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    assert!(game.impacts().is_empty(), "the muzzle is not a hit");
    // The flight over 9 m at 35 m/s takes about 16 steps.
    for frame in 0..10 {
        step(&mut game, Requests::default(), &mut draw)?;
        assert!(game.impacts().is_empty(), "flight, frame {frame}");
    }
    Ok(())
}

#[test]
fn a_ball_that_hits_the_tower_makes_impacts_of_a_frame_at_most_the_limit() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    let (mut heard, mut loudest) = (0, 0.0_f32);
    for _ in 0..150 {
        step(&mut game, Requests::default(), &mut draw)?;
        let impacts = game.impacts();
        assert!(impacts.len() <= PER_FRAME);
        for impact in impacts {
            assert!(impact.jolt >= IMPACT_JOLT);
            assert!(impact.at.x.is_finite() && impact.at.y.is_finite() && impact.at.z.is_finite());
            loudest = loudest.max(impact.jolt);
        }
        heard += u32::from(!impacts.is_empty());
    }
    assert!(
        heard >= 3,
        "the hit and the collapse are heard: {heard} frames"
    );
    assert!(loudest > 5.0, "the ball hits hard: {loudest}");
    Ok(())
}

#[test]
fn the_list_is_the_list_of_the_last_frame() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    run(&mut game, 60, &mut draw)?;
    // A frame of no time runs no physics step, so nothing new can be heard.
    game.frame(Requests::default(), 0, &mut draw)?;
    assert!(game.impacts().is_empty());
    Ok(())
}

#[test]
fn a_reset_forgets_what_was_moving() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    run(&mut game, 20, &mut draw)?;
    step(
        &mut game,
        Requests {
            reset: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert!(game.impacts().is_empty(), "a new level starts quiet");
    run(&mut game, 60, &mut draw)?;
    assert!(game.impacts().is_empty());
    Ok(())
}

#[test]
fn listening_for_impacts_does_not_change_the_physics() -> Result<(), Failure> {
    // The hash the scripted game ended on in card 9-144, before there was any sound.
    let mut game = game()?;
    let mut draw = Recorder::default();
    for frame in 0..900 {
        game.frame(
            app_demolition::script::requests(frame),
            crate::common::STEP_TICKS,
            &mut draw,
        )?;
    }
    assert_eq!(game.state_hash(), 0xa2fa_5e12_f3fc_b51d);
    Ok(())
}
