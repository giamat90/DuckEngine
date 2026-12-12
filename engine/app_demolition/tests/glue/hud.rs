//! The score and the heads-up display of a game.

use crate::common::{Failure, Recorder, fire, game, run, step};
use app_demolition::aim::Aim;
use app_demolition::controls::Requests;
use app_demolition::font::index_of;
use app_demolition::game::{Game, MAX_SHOTS};
use app_demolition::hud::Glyphs;
use app_demolition::level::LEVELS;
use render::ids::TextureId;

fn glyphs() -> Glyphs {
    Glyphs {
        first_mesh: 50,
        texture: TextureId::from_raw(3, 1),
    }
}

fn game_with_hud() -> Result<Game, Failure> {
    let mut game = game()?;
    game.set_glyphs(glyphs());
    Ok(game)
}

/// The characters the overlay shows, in order, shadows left out (a shadow is drawn first).
fn shown(draw: &Recorder) -> String {
    let chars: Vec<char> = app_demolition::font::CHARACTERS.chars().collect();
    draw.overlay
        .iter()
        .skip(1)
        .step_by(2)
        .filter_map(|i| {
            chars
                .get((i.mesh.0 - glyphs().first_mesh) as usize)
                .copied()
        })
        .collect()
}

#[test]
fn a_game_with_no_glyphs_hands_over_no_overlay() -> Result<(), Failure> {
    let mut game = game()?;
    let mut draw = Recorder::default();
    run(&mut game, 3, &mut draw)?;
    assert_eq!(draw.overlays, 0);
    Ok(())
}

#[test]
fn nothing_is_down_while_the_tower_stands_and_after_a_reset() -> Result<(), Failure> {
    let mut game = game_with_hud()?;
    let mut draw = Recorder::default();
    for _ in 0..180 {
        step(&mut game, Requests::default(), &mut draw)?;
        assert_eq!(game.down(), 0);
    }
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    run(&mut game, 150, &mut draw)?;
    assert!(game.down() > 0);
    step(
        &mut game,
        Requests {
            reset: true,
            ..Requests::default()
        },
        &mut draw,
    )?;
    assert_eq!(game.down(), 0);
    Ok(())
}

#[test]
fn a_shot_knocks_boxes_down_and_the_count_is_never_more_than_the_tower() -> Result<(), Failure> {
    let mut game = game_with_hud()?;
    let mut draw = Recorder::default();
    step(&mut game, fire(Aim::new(0.0, 0.1, 35.0)), &mut draw)?;
    let mut most = 0;
    for _ in 0..300 {
        step(&mut game, Requests::default(), &mut draw)?;
        most = most.max(game.down());
        assert!(usize::try_from(game.down())? <= LEVELS[0].boxes());
    }
    assert!(
        most >= 5,
        "a shot at 35 m/s knocks down more than a few boxes: {most}"
    );
    Ok(())
}

#[test]
fn the_overlay_shows_the_shots_left_and_the_boxes_down() -> Result<(), Failure> {
    let mut game = game_with_hud()?;
    let mut draw = Recorder::default();
    step(&mut game, Requests::default(), &mut draw)?;
    assert_eq!(draw.overlays, 1);
    assert_eq!(shown(&draw), "LEVEL1TOWERSHOTS8/8DOWN0/270");
    assert_eq!(draw.overlay.len(), 2 * "LEVEL1TOWERSHOTS8/8DOWN0/270".len());
    step(&mut game, fire(Aim::default()), &mut draw)?;
    assert_eq!(shown(&draw), "LEVEL1TOWERSHOTS7/8DOWN0/270");
    run(&mut game, 200, &mut draw)?;
    let text = shown(&draw);
    assert!(text.starts_with("LEVEL1TOWERSHOTS7/8DOWN"), "{text}");
    assert!(
        text.ends_with(&format!("{}/270", game.down())),
        "{text} against {}",
        game.down()
    );
    assert!(index_of('S').is_some());
    Ok(())
}

#[test]
fn every_character_of_the_overlay_has_a_mesh_of_the_font() -> Result<(), Failure> {
    let mut game = game_with_hud()?;
    let mut draw = Recorder::default();
    for _ in 0..MAX_SHOTS {
        step(&mut game, fire(Aim::default()), &mut draw)?;
    }
    let meshes = u32::try_from(app_demolition::font::CHARACTERS.chars().count())?;
    for instance in &draw.overlay {
        let at = instance.mesh.0 - glyphs().first_mesh;
        assert!(at < meshes, "{at}");
        assert_eq!(instance.texture, glyphs().texture);
    }
    assert_eq!(
        shown(&draw).chars().skip(11).take(8).collect::<String>(),
        "SHOTS0/8"
    );
    Ok(())
}

#[test]
fn the_hud_changes_nothing_in_the_physics() -> Result<(), Failure> {
    let mut game = game_with_hud()?;
    let mut draw = Recorder::default();
    for frame in 0..900 {
        game.frame(
            app_demolition::script::requests(frame),
            crate::common::STEP_TICKS,
            &mut draw,
        )?;
    }
    assert_eq!(game.state_hash(), 0xa2fa_5e12_f3fc_b51d);
    assert!(
        game.down() > 20,
        "the scripted game knocks the tower about: {}",
        game.down()
    );
    Ok(())
}
