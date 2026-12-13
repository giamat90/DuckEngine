use super::*;

fn near(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1.0e-4
}

#[test]
fn the_barrel_points_where_the_ball_will_leave_and_ends_at_the_muzzle() {
    for aim in [
        Aim::new(0.0, 0.0, 20.0),
        Aim::new(0.3, 0.4, 30.0),
        Aim::new(-0.5, 0.6, 40.0),
    ] {
        let along = barrel_rotation(&aim) * Vec3::X;
        assert!(near(along, aim.direction()), "{aim:?}");
        let front = barrel_centre(&aim) + aim.direction() * BARREL_HALF.x;
        assert!(near(front, MUZZLE), "{aim:?}");
    }
}

#[test]
fn the_base_stands_on_the_floor_under_the_barrel() {
    let base = base_centre();
    assert!((base.y - BASE_HALF.y).abs() < 1.0e-6, "on the floor");
    assert!(
        base.y + BASE_HALF.y <= MUZZLE.y - BARREL_HALF.y + 1.0e-4,
        "under the barrel"
    );
}
