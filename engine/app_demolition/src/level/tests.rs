use super::*;

const FIRST: Level = LEVELS[0];

#[test]
fn the_first_tower_has_three_hundred_boxes() {
    assert_eq!(FIRST.boxes(), 300);
    assert_eq!(FIRST.tower().count(), FIRST.boxes());
}

#[test]
fn every_level_fits_the_room_and_is_playable_on_paper() {
    for level in LEVELS {
        assert_eq!(level.tower().count(), level.boxes(), "{}", level.name);
        assert!(level.boxes() <= MAX_BOXES, "{}", level.name);
        assert!(level.shots >= 1 && level.shots <= crate::game::MAX_SHOTS);
        let target = usize::try_from(level.target).unwrap_or(usize::MAX);
        assert!(
            target > 0 && target < level.boxes(),
            "{}: a target inside the tower",
            level.name
        );
        assert!(
            level
                .name
                .chars()
                .all(|c| crate::font::index_of(c).is_some()),
            "{}",
            level.name
        );
        assert!(level.distance > 0.0);
    }
}

#[test]
fn the_levels_are_different() {
    for (n, a) in LEVELS.iter().enumerate() {
        for b in &LEVELS[n + 1..] {
            assert_ne!(a.name, b.name);
            assert_ne!((a.wide, a.deep, a.high), (b.wide, b.deep, b.high));
        }
    }
}

#[test]
fn the_boxes_touch_and_stand_on_the_floor() {
    for level in LEVELS {
        let boxes: Vec<Vec3> = level.tower().collect();
        let lowest = boxes.iter().map(|b| b.y).fold(f32::MAX, f32::min);
        assert!(
            (lowest - HALF).abs() < 1.0e-6,
            "{}: the first layer rests on y = 0",
            level.name
        );
        let highest = boxes.iter().map(|b| b.y).fold(f32::MIN, f32::max);
        let top = HALF + f32::from(level.high - 1) * EDGE;
        assert!((highest - top).abs() < 1.0e-6, "{}", level.name);
        // No two centres are closer than one edge, and every box has a neighbour one edge away.
        for (i, a) in boxes.iter().enumerate() {
            let nearest = boxes
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, b)| (*a - *b).length())
                .fold(f32::MAX, f32::min);
            assert!(
                (nearest - EDGE).abs() < 1.0e-5,
                "{}: box {i} nearest {nearest}",
                level.name
            );
        }
    }
}

#[test]
fn every_tower_is_centred_on_the_vertical_axis() {
    for level in LEVELS {
        let boxes: Vec<Vec3> = level.tower().collect();
        let n = f32::from(u16::try_from(boxes.len()).unwrap_or(u16::MAX));
        let mean_x = boxes.iter().map(|b| b.x).sum::<f32>() / n;
        let mean_z = boxes.iter().map(|b| b.z).sum::<f32>() / n;
        assert!(
            mean_x.abs() < 1.0e-4 && mean_z.abs() < 1.0e-4,
            "{}",
            level.name
        );
    }
    let widest = FIRST.tower().map(|b| b.x.abs()).fold(0.0, f32::max);
    assert!((widest - 2.5 * EDGE).abs() < 1.0e-6);
}

#[test]
fn the_floor_top_is_at_zero_and_wider_than_the_tower() {
    assert!((floor_centre().y + floor_half().y).abs() < 1.0e-6);
    assert!(floor_half().x > 10.0 && floor_half().z > 10.0);
    for level in LEVELS {
        let across = f32::from(level.wide.max(level.deep)) * EDGE;
        assert!(across < FLOOR_HALF, "{}", level.name);
    }
}

#[test]
fn a_game_is_won_the_moment_the_target_is_down() {
    let target = FIRST.target;
    assert_eq!(FIRST.judge(target - 1, 5, 0), Outcome::Playing);
    assert_eq!(FIRST.judge(target, 5, 0), Outcome::Won);
    assert_eq!(
        FIRST.judge(target + 20, 0, 1000),
        Outcome::Won,
        "late is still a win"
    );
}

#[test]
fn a_game_is_lost_only_when_the_shots_are_gone_and_the_last_one_has_had_time() {
    let short = FIRST.target - 1;
    assert_eq!(
        FIRST.judge(short, 1, 10_000),
        Outcome::Playing,
        "a shot is left"
    );
    assert_eq!(
        FIRST.judge(short, 0, SETTLE_STEPS - 1),
        Outcome::Playing,
        "boxes may still fall"
    );
    assert_eq!(FIRST.judge(short, 0, SETTLE_STEPS), Outcome::Lost);
}

#[test]
fn the_longest_line_of_text_of_a_level_fits_a_line_of_the_screen() {
    for (number, level) in LEVELS.iter().enumerate() {
        let line = format!("LEVEL {} {}", number + 1, level.name);
        assert!(line.len() <= crate::hud::LINE_CHARS, "{line}");
    }
}
