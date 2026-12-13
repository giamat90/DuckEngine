use super::*;
use crate::level::LEVELS;

const FIRST: Level = LEVELS[0];

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn a_flat_fast_shot_at_the_tower_hits_its_front_face() {
    let guide = predict(Aim::new(0.0, 0.05, 40.0), &FIRST);
    let hit = guide.hit().unwrap_or(Vec3::ZERO);
    let face = -f32::from(FIRST.wide) * EDGE / 2.0 - BALL_RADIUS;
    assert!(
        near(hit.x, face, 0.01),
        "x {} against the face {face}",
        hit.x
    );
    assert!(hit.z.abs() < 0.01, "straight on: z {}", hit.z);
    assert!(hit.y > BALL_RADIUS && hit.y < 5.0 * EDGE, "y {}", hit.y);
}

#[test]
fn a_weak_shot_lands_on_the_floor_short_of_the_tower() {
    let guide = predict(Aim::new(0.0, 0.0, 10.0), &FIRST);
    let hit = guide.hit().unwrap_or(Vec3::ZERO);
    assert!(near(hit.y, BALL_RADIUS, 0.01), "on the floor: y {}", hit.y);
    assert!(
        hit.x < -f32::from(FIRST.wide) * EDGE / 2.0,
        "short of the tower: x {}",
        hit.x
    );
}

#[test]
fn turning_the_cannon_turns_the_path_and_the_hit_to_the_matching_side() {
    let left = predict(Aim::new(0.2, 0.05, 40.0), &FIRST)
        .hit()
        .unwrap_or(Vec3::ZERO);
    let right = predict(Aim::new(-0.2, 0.05, 40.0), &FIRST)
        .hit()
        .unwrap_or(Vec3::ZERO);
    assert!(left.z < 0.0 && right.z > 0.0, "{} {}", left.z, right.z);
    assert!(near(left.z, -right.z, 1.0e-3), "symmetric");
}

#[test]
fn a_shot_that_goes_over_the_tower_comes_down_beyond_it() {
    let guide = predict(Aim::new(0.0, 0.6, 40.0), &FIRST);
    let hit = guide.hit().unwrap_or(Vec3::ZERO);
    assert!(near(hit.y, BALL_RADIUS, 0.01), "floor: y {}", hit.y);
    assert!(
        hit.x > f32::from(FIRST.wide) * EDGE / 2.0,
        "beyond the tower: x {}",
        hit.x
    );
}

#[test]
fn the_dots_follow_the_path_from_the_muzzle_and_stop_before_the_hit() {
    let guide = predict(Aim::new(0.0, 0.1, 25.0), &FIRST);
    let dots = guide.dots();
    assert!(dots.len() >= 2 && dots.len() <= DOTS, "{}", dots.len());
    let first = dots[0];
    let step = (first - MUZZLE).length();
    // Two steps at 25 m/s is 0.83 m, a little less than that along the path.
    assert!(step > 0.5 && step < 1.0, "{step}");
    let hit = guide.hit().unwrap_or(Vec3::ZERO);
    for dot in dots {
        assert!(
            !touches(*dot, &FIRST),
            "a dot is inside the tower or the floor"
        );
        assert!(
            dot.x <= hit.x + 0.01 || dot.y > hit.y,
            "no dot beyond the hit"
        );
    }
}

#[test]
fn the_same_shot_goes_over_a_low_tower_and_hits_a_tall_one() {
    let aim = Aim::new(0.0, 0.35, 28.0);
    let low = Level {
        high: 4,
        ..LEVELS[1]
    };
    let tall = Level {
        high: 24,
        ..LEVELS[1]
    };
    let face = -f32::from(low.wide) * EDGE / 2.0 - BALL_RADIUS;
    let over = predict(aim, &low).hit().unwrap_or(Vec3::ZERO);
    let hit = predict(aim, &tall).hit().unwrap_or(Vec3::ZERO);
    assert!(over.x > face + 1.0, "over the low one: x {}", over.x);
    assert!(near(hit.x, face, 0.01), "against the tall one: x {}", hit.x);
}

#[test]
fn an_empty_guide_has_nothing() {
    let guide = Guide::empty();
    assert!(guide.dots().is_empty());
    assert!(guide.hit().is_none());
}

#[test]
fn the_same_aim_gives_the_same_guide() {
    let a = predict(Aim::new(0.13, 0.21, 31.0), &FIRST);
    let b = predict(Aim::new(0.13, 0.21, 31.0), &FIRST);
    assert_eq!(a.dots().len(), b.dots().len());
    assert_eq!(
        a.hit().map(|v| v.to_array().map(f32::to_bits)),
        b.hit().map(|v| v.to_array().map(f32::to_bits))
    );
}

#[test]
fn the_scene_has_room_for_every_dot_and_the_marker() {
    assert_eq!(INSTANCES, DOTS + 1);
    assert_eq!(
        crate::game::SCENE_OBJECTS,
        crate::game::OBJECTS + INSTANCES + crate::pendulum::EXTRAS
    );
}
