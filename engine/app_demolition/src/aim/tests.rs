use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0e-5
}

#[test]
fn the_default_aim_points_at_the_tower_with_a_slight_lift() {
    let aim = Aim::default();
    assert!(close(aim.yaw(), 0.0));
    let v = aim.velocity();
    assert!(v.x > 0.0 && v.y > 0.0 && close(v.z, 0.0));
}

#[test]
fn the_direction_is_a_unit_vector_and_the_speed_is_the_power() {
    for (yaw, pitch, power) in [(0.0, 0.0, 10.0), (0.3, 0.4, 25.0), (-0.5, 0.6, 40.0)] {
        let aim = Aim::new(yaw, pitch, power);
        assert!(close(aim.direction().length(), 1.0));
        assert!((aim.velocity().length() - power).abs() < 1.0e-3);
    }
}

#[test]
fn a_positive_yaw_turns_toward_negative_z_and_a_pitch_lifts() {
    assert!(Aim::new(0.3, 0.0, 20.0).velocity().z < 0.0);
    assert!(Aim::new(-0.3, 0.0, 20.0).velocity().z > 0.0);
    assert!(close(Aim::new(0.0, 0.0, 20.0).velocity().y, 0.0));
    assert!(Aim::new(0.0, 0.5, 20.0).velocity().y > 0.0);
}

#[test]
fn every_value_is_held_to_its_limits() {
    let aim = Aim::new(9.0, -9.0, 999.0);
    assert!(close(aim.yaw(), MAX_YAW));
    assert!(close(aim.pitch(), MIN_PITCH));
    assert!(close(aim.power(), MAX_POWER));
    let aim = Aim::new(-9.0, 9.0, 0.0);
    assert!(close(aim.yaw(), -MAX_YAW));
    assert!(close(aim.pitch(), MAX_PITCH));
    assert!(close(aim.power(), MIN_POWER));
}

#[test]
fn a_value_that_is_not_a_number_gives_straight_on_or_the_lowest_one() {
    let aim = Aim::new(f32::NAN, f32::NAN, f32::NAN);
    assert!(close(aim.yaw(), 0.0));
    assert!(close(aim.pitch(), MIN_PITCH));
    assert!(close(aim.power(), MIN_POWER));
}

#[test]
fn adjusting_adds_and_stops_at_the_limits() {
    let mut aim = Aim::new(0.0, 0.1, 25.0);
    aim.adjust(0.1, 0.1, 1.0);
    assert!(close(aim.yaw(), 0.1) && close(aim.pitch(), 0.2) && close(aim.power(), 26.0));
    aim.adjust(10.0, 10.0, 100.0);
    assert!(close(aim.yaw(), MAX_YAW) && close(aim.pitch(), MAX_PITCH));
    assert!(close(aim.power(), MAX_POWER));
}
