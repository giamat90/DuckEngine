//! The three levels: each has a recorded winning and a recorded losing game that is played back
//! here, and the game moves from a won level to the next one.

use crate::common::{Failure, Recorder, STEP_TICKS, fire, game, run, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::game::Game;
use app_demolition::level::{LEVELS, Outcome, SETTLE_STEPS, Weapon};
use app_demolition::replay::{Player, Replay};

/// The recorded games, level by level: the winning text and the losing text. They were made with
/// the game as it is: a change in the physics that moves one box can change a recorded game, and
/// then the games are recorded again (the aims are in the files; the shots are listed there).
const RECORDED: [(&str, &str); 4] = [
    (
        include_str!("../../replays/level1-win.txt"),
        include_str!("../../replays/level1-lose.txt"),
    ),
    (
        include_str!("../../replays/level2-win.txt"),
        include_str!("../../replays/level2-lose.txt"),
    ),
    (
        include_str!("../../replays/level3-win.txt"),
        include_str!("../../replays/level3-lose.txt"),
    ),
    (
        include_str!("../../replays/level4-win.txt"),
        include_str!("../../replays/level4-lose.txt"),
    ),
];

/// Plays `text` on a game at the level it names, frame by frame as its player asks.
fn play(text: &str) -> Result<(Game, Replay), Failure> {
    let replay = Replay::parse(text)?;
    let mut game = game()?;
    game.select_level(usize::try_from(replay.level)?)?;
    let mut draw = Recorder::default();
    let mut player = Player::new(replay.clone());
    while let Some((requests, ticks)) = player.next_frame(game.steps()) {
        game.frame(requests, ticks, &mut draw)?;
    }
    Ok((game, replay))
}

#[test]
fn each_level_has_a_recorded_win_that_plays_back_to_a_win() -> Result<(), Failure> {
    for (number, (win, _)) in RECORDED.iter().enumerate() {
        let (game, replay) = play(win)?;
        let level = LEVELS[number];
        assert_eq!(usize::try_from(replay.level)?, number);
        assert_eq!(game.outcome(), Outcome::Won, "{}", level.name);
        assert!(
            game.down() >= level.target,
            "{}: {}",
            level.name,
            game.down()
        );
        assert!(
            replay.shots.len() >= 2 || level.weapon == Weapon::Pendulum,
            "{}: a win with the cannon takes more than one shot",
            level.name
        );
        assert!(
            replay.shots.len() <= usize::try_from(level.shots)?,
            "{}",
            level.name
        );
    }
    Ok(())
}

#[test]
fn each_level_has_a_recorded_loss_that_plays_back_to_a_loss() -> Result<(), Failure> {
    for (number, (_, lose)) in RECORDED.iter().enumerate() {
        let (game, replay) = play(lose)?;
        let level = LEVELS[number];
        assert_eq!(game.outcome(), Outcome::Lost, "{}", level.name);
        assert!(game.down() < level.target, "{}", level.name);
        assert_eq!(
            game.shots_left(),
            0,
            "{}: a loss uses every shot",
            level.name
        );
        let last = replay.shots.last().map_or(0, |shot| shot.step);
        assert!(
            replay.steps >= last + SETTLE_STEPS,
            "{}: the last ball had its time",
            level.name
        );
    }
    Ok(())
}

/// Whether this machine is the one the recorded hashes were made on; another machine can differ
/// in the last bit unless the physics is built for cross-platform determinism.
const SAME_MACHINE_KIND: bool = cfg!(all(target_os = "windows", target_arch = "x86_64"));

#[test]
fn a_recorded_game_plays_back_to_the_same_hash_every_time() -> Result<(), Failure> {
    for text in RECORDED.iter().flat_map(|(win, lose)| [*win, *lose]) {
        let (first, replay) = play(text)?;
        let (second, _) = play(text)?;
        assert_eq!(first.state_hash(), second.state_hash());
        assert_eq!(first.steps(), replay.steps);
        assert!(!SAME_MACHINE_KIND || first.state_hash() == replay.hash);
    }
    Ok(())
}

#[test]
fn a_win_is_not_a_loss_and_the_other_way_round() -> Result<(), Failure> {
    for (win, lose) in RECORDED {
        let (won, _) = play(win)?;
        let (lost, _) = play(lose)?;
        assert_ne!(won.outcome(), lost.outcome());
        assert!(won.down() > lost.down());
    }
    Ok(())
}

#[test]
fn a_new_game_is_the_first_level_and_is_being_played() -> Result<(), Failure> {
    let game = game()?;
    assert_eq!(game.level_number(), 0);
    assert_eq!(game.level().name, LEVELS[0].name);
    assert_eq!(game.outcome(), Outcome::Playing);
    assert_eq!(game.shots_left(), LEVELS[0].shots);
    Ok(())
}

#[test]
fn a_level_that_does_not_exist_is_refused() -> Result<(), Failure> {
    let mut game = game()?;
    assert!(game.select_level(LEVELS.len()).is_err());
    assert_eq!(game.level_number(), 0, "nothing changed");
    Ok(())
}

#[test]
fn each_level_has_its_own_tower_shots_and_camera() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for (number, level) in LEVELS.iter().enumerate() {
        game.select_level(number)?;
        let report = step(&mut game, Requests::default(), &mut draw)?;
        assert_eq!(
            report.extracted as usize,
            1 + level.boxes(),
            "{}",
            level.name
        );
        if level.weapon == Weapon::Cannon {
            let drawn = 1 + level.boxes() + crate::common::guide_len(&game);
            assert_eq!(
                draw.instances.len(),
                drawn,
                "{}: cannon and guide",
                level.name
            );
        }
        assert_eq!(game.shots_left(), level.shots);
        assert_eq!(game.down(), 0);
        assert_eq!(game.steps(), 1);
        let target = game.camera().target;
        assert!((target - level.look_at).length() < 1.0e-4, "{}", level.name);
        assert_eq!(game.replay().level, u32::try_from(number)?);
    }
    Ok(())
}

/// A game on level 1 that has won.
fn won() -> Result<(Game, Recorder), Failure> {
    let (game, _) = play(RECORDED[0].0)?;
    Ok((game, Recorder::default()))
}

#[test]
fn next_goes_on_to_the_next_level_after_a_win_and_only_then() -> Result<(), Failure> {
    let next = Requests {
        next: true,
        ..Requests::default()
    };
    let mut game = game()?;
    let mut draw = Recorder::default();
    step(&mut game, next, &mut draw)?;
    assert_eq!(game.level_number(), 0, "a level being played has no next");
    let (mut game, mut draw) = won()?;
    step(&mut game, next, &mut draw)?;
    assert_eq!(game.level_number(), 1);
    assert_eq!(game.outcome(), Outcome::Playing);
    assert_eq!(game.shots_left(), LEVELS[1].shots);
    Ok(())
}

#[test]
fn the_last_level_has_no_next() -> Result<(), Failure> {
    let (mut game, mut draw) = play(RECORDED[3].0).map(|(g, _)| (g, Recorder::default()))?;
    assert_eq!(game.outcome(), Outcome::Won);
    step(
        &mut game,
        Requests {
            next: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert_eq!(game.level_number(), 3);
    assert_eq!(game.outcome(), Outcome::Won, "it stays won");
    Ok(())
}

#[test]
fn reset_after_a_win_or_a_loss_plays_the_same_level_again() -> Result<(), Failure> {
    let reset = Requests {
        reset: true,
        ..Requests::default()
    };
    for text in [RECORDED[1].0, RECORDED[1].1] {
        let (mut game, _) = play(text)?;
        let mut draw = Recorder::default();
        step(&mut game, reset, &mut draw)?;
        assert_eq!(game.level_number(), 1);
        assert_eq!(game.outcome(), Outcome::Playing);
        assert_eq!(game.shots_left(), LEVELS[1].shots);
        assert_eq!(game.down(), 0);
    }
    Ok(())
}

#[test]
fn no_ball_is_fired_after_the_game_is_decided() -> Result<(), Failure> {
    for text in [RECORDED[0].0, RECORDED[0].1] {
        let (mut game, _) = play(text)?;
        let mut draw = Recorder::default();
        let left = game.shots_left();
        let report = step(&mut game, fire(Aim::default()), &mut draw)?;
        assert_eq!(report.fired, 0);
        assert_eq!(game.shots_left(), left);
    }
    Ok(())
}

#[test]
fn the_count_stops_when_the_game_is_decided() -> Result<(), Failure> {
    let (mut game, mut draw) = won()?;
    let down = game.down();
    run(&mut game, 120, &mut draw)?;
    assert_eq!(game.down(), down);
    assert_eq!(game.outcome(), Outcome::Won);
    Ok(())
}

#[test]
fn the_game_is_lost_only_after_the_last_ball_had_its_time() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    for _ in 0..LEVELS[0].shots {
        step(&mut game, fire(Aim::new(0.5, 0.0, 10.0)), &mut draw)?;
    }
    for _ in 0..SETTLE_STEPS - 2 {
        game.frame(Requests::default(), STEP_TICKS, &mut draw)?;
        assert_eq!(game.outcome(), Outcome::Playing);
    }
    run(&mut game, 5, &mut draw)?;
    assert_eq!(game.outcome(), Outcome::Lost);
    Ok(())
}

/// What the text over the picture says, shadows left out, spaces left out.
fn said(draw: &Recorder) -> String {
    let chars: Vec<char> = app_demolition::font::CHARACTERS.chars().collect();
    draw.overlay
        .iter()
        .skip(1)
        .step_by(2)
        .filter_map(|i| {
            chars
                .get(usize::try_from(i.mesh.0).ok()?.checked_sub(50)?)
                .copied()
        })
        .collect()
}

#[test]
fn the_text_says_what_to_do_when_the_game_is_decided() -> Result<(), Failure> {
    let glyphs = app_demolition::hud::Glyphs {
        first_mesh: 50,
        texture: render::ids::TextureId::from_raw(3, 1),
    };
    let texts = [
        (RECORDED[0].0, "LEVEL1WONNNEXTLEVELDOWN270/270"),
        (RECORDED[3].0, "LEVEL4WONALLLEVELSDONEDOWN120/120"),
        (RECORDED[1].1, "LEVEL2LOSTRTRYAGAINDOWN0/210"),
    ];
    for (text, expected) in texts {
        let replay = Replay::parse(text)?;
        let mut game = crate::common::game()?;
        game.set_glyphs(glyphs);
        game.select_level(usize::try_from(replay.level)?)?;
        let mut draw = Recorder::default();
        let mut player = Player::new(replay);
        while let Some((requests, ticks)) = player.next_frame(game.steps()) {
            game.frame(requests, ticks, &mut draw)?;
        }
        assert_eq!(said(&draw), expected);
    }
    Ok(())
}
