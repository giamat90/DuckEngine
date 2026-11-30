//! Card 9-38: `Hull::new` refused points whose hull is a valid convex solid. The points are the
//! 16 corners of the hull of one model of the Kenney Platformer Kit 4.1 (`platform-overhang`,
//! Creative Commons Zero, kenney.nl; found by card 9-2) and one more point that lies on the surface
//! of that hull, on the straight edge between two corners. Without the extra point the hull builds
//! (16 corners); with it `Hull::new` returned `InvalidShape`.

use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3::Hull;

/// The 16 corners of the hull.
const CORNERS: [Vec3; 16] = [
    Vec3::new(-0.5, 0.3575, -0.499_762_2),
    Vec3::new(-0.5, 0.3575, -0.042_262_19),
    Vec3::new(-0.5, 0.395, -0.499_762_2),
    Vec3::new(-0.5, 0.4325, -0.242_262_2),
    Vec3::new(-0.5, 0.4325, -0.042_262_19),
    Vec3::new(-0.38, 0.2375, -0.042_262_2),
    Vec3::new(-0.350_497_6, 0.0, -0.5),
    Vec3::new(-0.350_497_6, 0.12, -0.5),
    Vec3::new(0.349_502_4, 0.0, -0.5),
    Vec3::new(0.349_502_4, 0.12, -0.5),
    Vec3::new(0.38, 0.2375, -0.042_262_2),
    Vec3::new(0.5, 0.3575, -0.499_762_2),
    Vec3::new(0.5, 0.3575, -0.042_262_19),
    Vec3::new(0.5, 0.395, -0.042_262_19),
    Vec3::new(0.5, 0.4325, -0.499_762_2),
    Vec3::new(0.5, 0.4325, -0.299_762_2),
];

/// A point of the model that lies on the straight edge between the corners
/// (-0.3504976, 0.12, -0.5) and (0.3495024, 0.12, -0.5).
const ON_AN_EDGE: Vec3 = Vec3::new(-0.290_497_6, 0.12, -0.5);

#[test]
fn the_sixteen_corners_build_a_hull_of_sixteen_corners() -> Result<(), PhysicsError> {
    let hull = Hull::new(&CORNERS)?;
    assert_eq!(hull.vertices().len(), 16);
    Ok(())
}

#[test]
fn a_point_on_an_edge_between_two_corners_does_not_change_the_hull() -> Result<(), PhysicsError> {
    let mut points = CORNERS.to_vec();
    points.push(ON_AN_EDGE);
    let hull = Hull::new(&points)?;
    assert_eq!(hull.vertices().len(), 16);
    Ok(())
}

/// All 48 points of the model (card 9-2 found that `Hull::new` refused them): its 16 corners, the
/// 16 corners of its hull and 32 more points on or inside it.
const WHOLE_MODEL: [Vec3; 48] = [
    Vec3::new(-0.5, 0.3575, -0.499_762_2),
    Vec3::new(-0.5, 0.3575, -0.299_762_2),
    Vec3::new(-0.5, 0.3575, -0.242_262_2),
    Vec3::new(-0.5, 0.3575, -0.042_262_19),
    Vec3::new(-0.5, 0.395, -0.499_762_2),
    Vec3::new(-0.5, 0.395, -0.299_762_2),
    Vec3::new(-0.5, 0.4325, -0.242_262_2),
    Vec3::new(-0.5, 0.4325, -0.042_262_19),
    Vec3::new(-0.38, 0.2375, -0.499_762_2),
    Vec3::new(-0.38, 0.2375, -0.042_262_2),
    Vec3::new(-0.38, 0.3575, -0.499_762_2),
    Vec3::new(-0.38, 0.3575, -0.042_262_2),
    Vec3::new(-0.350_497_6, 0.0, -0.5),
    Vec3::new(-0.350_497_6, 0.12, -0.5),
    Vec3::new(-0.350_251_4, 0.2375, -0.285_908_6),
    Vec3::new(-0.35, 0.2375, -0.067_262_2),
    Vec3::new(-0.290_497_6, 0.0, -0.5),
    Vec3::new(-0.290_497_6, 0.12, -0.5),
    Vec3::new(-0.290_251_4, 0.2375, -0.285_908_6),
    Vec3::new(-0.29, 0.2375, -0.067_262_2),
    Vec3::new(-0.26, 0.2375, -0.499_762_2),
    Vec3::new(-0.26, 0.2375, -0.042_262_2),
    Vec3::new(-0.26, 0.3575, -0.499_762_2),
    Vec3::new(-0.26, 0.3575, -0.042_262_2),
    Vec3::new(0.26, 0.2375, -0.499_762_2),
    Vec3::new(0.26, 0.2375, -0.042_262_2),
    Vec3::new(0.26, 0.3575, -0.499_762_2),
    Vec3::new(0.26, 0.3575, -0.042_262_2),
    Vec3::new(0.289_502_4, 0.0, -0.5),
    Vec3::new(0.289_502_4, 0.12, -0.5),
    Vec3::new(0.289_748_6, 0.2375, -0.285_908_6),
    Vec3::new(0.29, 0.2375, -0.067_262_2),
    Vec3::new(0.349_502_4, 0.0, -0.5),
    Vec3::new(0.349_502_4, 0.12, -0.5),
    Vec3::new(0.349_748_6, 0.2375, -0.285_908_6),
    Vec3::new(0.35, 0.2375, -0.067_262_2),
    Vec3::new(0.38, 0.2375, -0.499_762_2),
    Vec3::new(0.38, 0.2375, -0.042_262_2),
    Vec3::new(0.38, 0.3575, -0.499_762_2),
    Vec3::new(0.38, 0.3575, -0.042_262_2),
    Vec3::new(0.5, 0.3575, -0.499_762_2),
    Vec3::new(0.5, 0.3575, -0.299_762_2),
    Vec3::new(0.5, 0.3575, -0.242_262_2),
    Vec3::new(0.5, 0.3575, -0.042_262_19),
    Vec3::new(0.5, 0.395, -0.242_262_2),
    Vec3::new(0.5, 0.395, -0.042_262_19),
    Vec3::new(0.5, 0.4325, -0.499_762_2),
    Vec3::new(0.5, 0.4325, -0.299_762_2),
];

#[test]
fn all_the_points_of_the_model_build_the_same_sixteen_corners() -> Result<(), PhysicsError> {
    let hull = Hull::new(&WHOLE_MODEL)?;
    assert_eq!(hull.vertices().len(), 16);
    Ok(())
}

/// The 27 points of the exact hull of the ramp model of the same kit (`platform-ramp`). One of its
/// corners lies 1.8e-6 off the straight line between two others (a tenth of the plane tolerance):
/// it is a corner, and the first form of the fix of this card dropped it and refused the hull.
const RAMP: [Vec3; 27] = [
    Vec3::new(-0.5, 0.120_002, 0.500_000_4),
    Vec3::new(-0.5, 0.178_108_8, 0.347_087_7),
    Vec3::new(-0.499_999_9, 0.155_056_4, 0.513_321),
    Vec3::new(-0.499_999_9, 0.191_949_6, 0.416_233_7),
    Vec3::new(-0.499_999_9, 0.273_108_8, 0.097_087_74),
    Vec3::new(-0.499_999_8, 0.248_217_6, 0.373_729_1),
    Vec3::new(-0.499_999_8, 0.368_108_8, -0.152_912_3),
    Vec3::new(-0.499_999_7, 0.441_895_2, -0.347_087),
    Vec3::new(-0.499_999_6, 0.438_217_6, -0.126_270_9),
    Vec3::new(-0.499_999_6, 0.500_002, -0.499_999_6),
    Vec3::new(-0.499_999_6, 0.535_056_4, -0.486_679),
    Vec3::new(-0.499_999_5, 0.512_004, -0.320_445_7),
    Vec3::new(-0.38, 0.0, 0.5),
    Vec3::new(-0.38, 0.38, -0.5),
    Vec3::new(-0.38, 0.5, -0.5),
    Vec3::new(0.379_994_4, 0.38, -0.5),
    Vec3::new(0.38, 0.0, 0.5),
    Vec3::new(0.5, 0.12, 0.5),
    Vec3::new(0.500_000_1, 0.178_106_8, 0.347_087_4),
    Vec3::new(0.500_000_2, 0.190_108_8, 0.526_641_3),
    Vec3::new(0.500_000_2, 0.227_002, 0.429_554),
    Vec3::new(0.500_000_2, 0.251_893_2, 0.152_912_6),
    Vec3::new(0.500_000_4, 0.417_002, -0.070_446_03),
    Vec3::new(0.500_000_4, 0.441_893_2, -0.347_087_4),
    Vec3::new(0.500_000_4, 0.5, -0.5),
    Vec3::new(0.500_000_5, 0.533_215_6, -0.376_271_3),
    Vec3::new(0.500_000_5, 0.570_108_8, -0.473_358_7),
];

#[test]
fn a_corner_a_little_off_the_line_between_two_others_is_kept() -> Result<(), PhysicsError> {
    let hull = Hull::new(&RAMP)?;
    assert_eq!(hull.vertices().len(), 15);
    Ok(())
}
