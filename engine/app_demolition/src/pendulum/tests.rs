use super::*;
use crate::level::{EDGE, LEVELS};

const WRECKER: Level = LEVELS[3];

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

#[test]
fn the_lift_picks_the_length_of_the_rod_between_the_shortest_and_the_longest() {
    assert!(near(
        rod_length(&Aim::new(0.0, MIN_PITCH, 25.0)),
        MIN_ROD,
        1.0e-6
    ));
    assert!(near(
        rod_length(&Aim::new(0.0, MAX_PITCH, 25.0)),
        MAX_ROD,
        1.0e-6
    ));
    assert!(rod_length(&Aim::new(0.0, 0.3, 25.0)) > rod_length(&Aim::new(0.0, 0.1, 25.0)));
}

#[test]
fn a_longer_rod_meets_the_face_of_the_tower_lower() {
    let height = |pitch: f32| {
        swing(Aim::new(0.0, pitch, 40.0), &WRECKER)
            .hit()
            .map_or(f32::MAX, |hit| hit.y)
    };
    assert!(height(MAX_PITCH) < height(MIN_PITCH));
}

#[test]
fn the_power_picks_the_angle_of_the_rod_between_its_lowest_and_its_highest() {
    assert!(near(
        release_angle(&Aim::new(0.0, 0.0, MIN_POWER)),
        MIN_RELEASE,
        1.0e-6
    ));
    assert!(near(
        release_angle(&Aim::new(0.0, 0.0, MAX_POWER)),
        MAX_RELEASE,
        1.0e-6
    ));
    let middle = release_angle(&Aim::new(0.0, 0.0, f32::midpoint(MIN_POWER, MAX_POWER)));
    assert!(middle > MIN_RELEASE && middle < MAX_RELEASE);
    assert!(release_angle(&Aim::new(0.0, 0.0, 30.0)) > release_angle(&Aim::new(0.0, 0.0, 20.0)));
}

#[test]
fn the_ball_is_let_go_on_the_circle_of_the_rod_on_the_cannons_side_of_the_post() {
    for power in [10.0, 25.0, 40.0] {
        let at = release_at(&Aim::new(0.0, 0.0, power));
        assert!(
            near(
                (at - ANCHOR).length(),
                rod_length(&Aim::new(0.0, 0.0, power)),
                1.0e-4
            ),
            "{power}: on the circle"
        );
        assert!(at.x < ANCHOR.x, "{power}: on the side of the cannon");
        assert!(at.y < ANCHOR.y, "{power}: below the top of the post");
        assert!(at.z.abs() < 1.0e-4);
    }
}

#[test]
fn a_rod_straight_down_hangs_under_the_post_and_a_turn_swings_it_to_the_matching_side() {
    let down = on_circle(&Aim::new(0.0, 0.0, 25.0), 0.0);
    assert!(
        near(down.x, ANCHOR.x, 1.0e-4)
            && near(
                down.y,
                ANCHOR.y - rod_length(&Aim::new(0.0, 0.0, 25.0)),
                1.0e-4
            )
    );
    let left = release_at(&Aim::new(0.3, 0.0, 40.0));
    let right = release_at(&Aim::new(-0.3, 0.0, 40.0));
    assert!(
        left.z > 0.0 && right.z < 0.0,
        "mirrors the cannon: {} {}",
        left.z,
        right.z
    );
    assert!(near(left.z, -right.z, 1.0e-4));
}

#[test]
fn a_high_let_go_swings_into_the_face_of_the_tower_and_the_dots_lie_on_the_circle() {
    let guide = swing(Aim::new(0.0, 0.45, 40.0), &WRECKER);
    let hit = guide.hit().unwrap_or(Vec3::ZERO);
    let face = -f32::from(WRECKER.wide) * EDGE / 2.0 - crate::game::BALL_RADIUS;
    assert!(
        near(hit.x, face, 0.02),
        "x {} against the face {face}",
        hit.x
    );
    assert!(
        hit.y > 1.0 && hit.y < f32::from(WRECKER.high) * EDGE,
        "y {}",
        hit.y
    );
    let dots = guide.dots();
    assert!(dots.len() > 10 && dots.len() <= DOTS, "{}", dots.len());
    for dot in dots {
        assert!(
            near(
                (*dot - ANCHOR).length(),
                rod_length(&Aim::new(0.0, 0.45, 40.0)),
                1.0e-3
            ),
            "off the circle: {dot:?}"
        );
    }
    assert!(near(
        (dots[0] - release_at(&Aim::new(0.0, 0.45, 40.0))).length(),
        DOT_SPACING,
        0.01
    ));
}

#[test]
fn a_low_let_go_does_not_reach_the_tower() {
    let guide = swing(Aim::new(0.0, 0.0, 10.0), &WRECKER);
    assert!(guide.hit().is_none());
    assert!(!guide.dots().is_empty());
}

#[test]
fn a_swing_turned_far_to_one_side_passes_the_tower_by() {
    for yaw in [0.5, -0.5] {
        let guide = swing(Aim::new(yaw, 0.0, 40.0), &WRECKER);
        assert!(guide.hit().is_none(), "yaw {yaw}");
    }
}

#[test]
fn the_extras_have_room_for_the_post_its_arm_the_held_ball_and_the_rod() {
    let rod_dots = usize::from(MAX_ROD_DOTS);
    assert!(
        f32::from(MAX_ROD_DOTS) * ROD_DOT_SPACING >= MAX_ROD,
        "the rod's dots reach the ball"
    );
    assert!(EXTRAS >= rod_dots + 3, "{EXTRAS}");
    const {
        assert!(
            crate::game::SCENE_OBJECTS >= crate::game::OBJECTS + crate::guide::INSTANCES + EXTRAS
        );
    };
}
