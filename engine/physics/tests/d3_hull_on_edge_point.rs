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

/// A thin box (4 by 2 by 0.12) with 43 more points on its faces, each pushed off its face by up to
/// 3e-6, a tenth of the plane tolerance. It built before card 9-38 (8 corners). The first form of the
/// fix kept the slightly tilted planes of one face apart, counted the face twice and refused it; the
/// rules of a fold are now only a second attempt, so what built before is built the same way.
const NOISY_PLATE: [Vec3; 51] = [
    Vec3::new(-2.0, -1.0, -0.06),
    Vec3::new(-2.0, -1.0, 0.06),
    Vec3::new(-2.0, 1.0, -0.06),
    Vec3::new(-2.0, 1.0, 0.06),
    Vec3::new(2.0, -1.0, -0.06),
    Vec3::new(2.0, -1.0, 0.06),
    Vec3::new(2.0, 1.0, -0.06),
    Vec3::new(2.0, 1.0, 0.06),
    Vec3::new(-1.429_022_6, 0.622_150_2, -0.060_000_807),
    Vec3::new(-1.999_998_6, 0.507_554_4, -0.001_848_421_1),
    Vec3::new(1.727_590_6, 0.510_650_5, -0.059_998_356),
    Vec3::new(-1.999_999_8, 0.737_448, 0.020_465_935),
    Vec3::new(1.777_988, 0.911_091_7, -0.060_000_524),
    Vec3::new(1.069_576_3, -0.999_999_9, 0.005_896_081_7),
    Vec3::new(1.408_626_8, -0.610_788_35, -0.060_002_89),
    Vec3::new(-1.397_986_4, 0.999_997_3, 0.017_154_6),
    Vec3::new(-2.0, 0.851_761_7, -0.047_369_342),
    Vec3::new(1.999_999_6, -0.118_421_2, -0.001_266_102_8),
    Vec3::new(1.112_741, 0.999_997_4, 0.000_339_739_32),
    Vec3::new(-2.000_002_4, 0.284_044_74, 0.027_139_412),
    Vec3::new(0.851_079_2, -1.000_003, 0.037_650_824),
    Vec3::new(-1.113_990_1, 0.999_998_75, 0.047_668_934),
    Vec3::new(1.999_997_3, 0.147_556_42, -0.001_533_980_4),
    Vec3::new(-1.962_348_7, 0.047_771_573, 0.059_999_146),
    Vec3::new(1.174_841_6, -0.999_997_26, 0.033_976_11),
    Vec3::new(1.999_998_2, 0.563_743_23, 0.004_197_235),
    Vec3::new(0.727_487_56, -1.000_001_8, -0.012_882_056),
    Vec3::new(0.822_821_4, -0.999_998_1, -0.022_774_858),
    Vec3::new(0.405_397_65, 0.933_094_86, -0.059_999_805),
    Vec3::new(-1.999_999_3, 0.625_357_87, 0.015_956_683),
    Vec3::new(-1.622_696_6, 0.697_666_3, -0.060_001_07),
    Vec3::new(-0.464_024_07, 0.999_999_05, 0.015_055_982),
    Vec3::new(1.174_373_1, -0.257_687_93, -0.060_000_293),
    Vec3::new(1.457_018_9, -1.000_000_4, -0.056_239_463),
    Vec3::new(1.999_997_5, -0.231_835_13, -0.057_370_08),
    Vec3::new(-1.999_912_7, 0.290_209_05, 0.060_002_033),
    Vec3::new(-1.367_574_2, -1.000_000_2, 0.023_253_828),
    Vec3::new(-1.651_576_8, -0.772_767_3, -0.060_000_733),
    Vec3::new(0.701_088_2, -1.000_000_4, 0.021_237_623),
    Vec3::new(0.819_976_33, 0.442_137_6, -0.060_002_8),
    Vec3::new(-0.573_382_6, -0.008_893_49, -0.059_997_212),
    Vec3::new(2.000_001_2, -0.644_041_9, 0.011_092_722),
    Vec3::new(0.842_287_54, 0.999_998_1, 0.043_610_714),
    Vec3::new(-1.539_467_1, 0.772_424_94, 0.059_999_008),
    Vec3::new(1.999_998_8, -0.522_677_3, -0.026_178_667),
    Vec3::new(1.622_466_6, 0.999_998, 0.019_333_413),
    Vec3::new(-0.878_388_64, -1.000_000_7, 0.011_687_987),
    Vec3::new(1.999_997_9, -0.257_478_95, 0.004_632_561),
    Vec3::new(-1.442_727_6, -0.999_997, 0.058_883_887),
    Vec3::new(1.905_754_1, -0.081_321_6, 0.059_998_244),
    Vec3::new(1.999_998_3, -0.683_044_55, -0.045_027_092),
];

#[test]
fn a_noisy_plate_that_built_before_still_builds() -> Result<(), PhysicsError> {
    let hull = Hull::new(&NOISY_PLATE)?;
    assert_eq!(hull.vertices().len(), 8);
    Ok(())
}
