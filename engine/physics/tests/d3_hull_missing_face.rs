//! Card 9-39: `Hull::new` refused two sets of points whose hulls are valid convex solids (found by card 9-15;
//! card 9-38 had fixed the other four). Both come from models of the Kenney Platformer Kit 4.1
//! (Creative Commons Zero, kenney.nl): the points of a 14-slab hull of `platform-overhang` and the points
//! of an outer plane-removal hull of `block-grass-overhang-large-slope-narrow`. The first has 22 points,
//! the second 32.

use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3::Hull;

/// The 22 points of the 14-slab hull of `platform-overhang`.
const SLAB_HULL: [Vec3; 22] = [
    Vec3::new(-0.5, 0.024_632_296, -0.375_129_9),
    Vec3::new(-0.5, 0.149_502_4, -0.5),
    Vec3::new(-0.5, 0.3575, -0.042_262_19),
    Vec3::new(-0.5, 0.394_762_2, -0.5),
    Vec3::new(-0.5, 0.4325, -0.462_262_2),
    Vec3::new(-0.5, 0.4325, -0.042_262_19),
    Vec3::new(-0.475_367_7, 0.0, -0.375_129_9),
    Vec3::new(-0.462_262_2, 0.4325, -0.5),
    Vec3::new(-0.350_497_6, 0.0, -0.5),
    Vec3::new(-0.1425, 0.0, -0.042_262_19),
    Vec3::new(0.1425, 0.0, -0.042_262_19),
    Vec3::new(0.349_502_4, 0.0, -0.5),
    Vec3::new(0.4625, 0.4325, -0.042_262_19),
    Vec3::new(0.474_870_12, -0.0, -0.374_632_3),
    Vec3::new(0.499_762_2, 0.4325, -0.5),
    Vec3::new(0.5, 0.025_129_896, -0.374_632_3),
    Vec3::new(0.5, 0.150_497_6, -0.5),
    Vec3::new(0.5, 0.3575, -0.042_262_19),
    Vec3::new(0.5, 0.395, -0.042_262_19),
    Vec3::new(0.5, 0.432_262_2, -0.5),
    Vec3::new(0.5, 0.4325, -0.499_762_2),
    Vec3::new(0.5, 0.4325, -0.079_762_19),
];

/// The 32 points of the outer plane-removal hull of `block-grass-overhang-large-slope-narrow`.
const PLANE_REMOVAL_HULL: [Vec3; 32] = [
    Vec3::new(-0.541_062_65, -0.117_312_16, 0.818_542_36),
    Vec3::new(-0.541_062_6, 0.151_555_85, 0.890_585_4),
    Vec3::new(-0.541_062_53, -0.008_812_281, -0.610_263_5),
    Vec3::new(-0.541_062_5, 0.615_489_07, -0.840_837_06),
    Vec3::new(-0.509_976_7, 0.751_039_5, -0.981_096_86),
    Vec3::new(-0.500_000_2, 0.267_894_48, 0.939_366_94),
    Vec3::new(-0.500_000_1, 0.698_895_6, -0.669_151_3),
    Vec3::new(-0.500_000_06, 0.780_374_94, -0.973_236_44),
    Vec3::new(-0.475_584_45, 0.594_451_2, -1.023_055),
    Vec3::new(-0.426_557_75, 0.013_118_986, -0.950_604_8),
    Vec3::new(-0.420_813_26, 0.014_253_641, -0.967_691_84),
    Vec3::new(-0.253_625_8, 0.241_481_53, 1.037_941_3),
    Vec3::new(-0.253_625_15, -0.136_113_33, 0.936_765_3),
    Vec3::new(-0.22625, 0.010_627_76, -0.998_278_3),
    Vec3::new(-1.79e-07, -0.144_608_51, 0.934_489_1),
    Vec3::new(-1.79e-07, -0.144_608_5, 0.934_488_9),
    Vec3::new(-2.6e-08, 0.013_547_811, -1.034_634_4),
    Vec3::new(6e-08, 0.394_286_84, -1.076_689_2),
    Vec3::new(0.22625, 0.010_627_76, -0.998_278_3),
    Vec3::new(0.253_625_5, -0.136_113_32, 0.936_765_3),
    Vec3::new(0.253_626_14, 0.241_481_53, 1.037_941_3),
    Vec3::new(0.422_002, 0.571_899_24, -1.029_097_8),
    Vec3::new(0.422_002_17, 0.780_374_94, -0.973_236_44),
    Vec3::new(0.430_094_06, 0.014_426_599, -0.966_232_84),
    Vec3::new(0.500_000_06, 0.267_894_45, 0.939_366_94),
    Vec3::new(0.500_000_2, 0.698_895_6, -0.669_151_3),
    Vec3::new(0.500_000_2, 0.731_638_4, -0.791_349_1),
    Vec3::new(0.511_853_1, 0.016_247_312, -0.953_412_65),
    Vec3::new(0.541_062_5, 0.151_555_88, 0.890_585_4),
    Vec3::new(0.541_062_5, -0.117_312_156, 0.818_542_4),
    Vec3::new(0.541_062_6, 0.585_240_07, -0.727_946_16),
    Vec3::new(0.541_062_6, 0.011_792_392, -0.881_600_9),
];

#[test]
fn the_points_of_the_14_slab_hull_build() -> Result<(), PhysicsError> {
    let hull = Hull::new(&SLAB_HULL)?;
    assert!(hull.vertices().len() >= 4);
    Ok(())
}

#[test]
fn the_points_of_the_plane_removal_hull_build() -> Result<(), PhysicsError> {
    let hull = Hull::new(&PLANE_REMOVAL_HULL)?;
    assert!(hull.vertices().len() >= 4);
    Ok(())
}

// Inputs that pin which rules each attempt uses (found by a differential fuzz of the reviewer's kind:
// a wedge of two nearly parallel faces and thin plates, offset from the origin, with noise of a
// few units of one hundred-thousandth). Each is a valid convex solid (its volume equals that of the
// exact hull to a few millionths) and is built with the number of corners below by the rules of
// the third attempt; a change of the reach or the area limit of any attempt refuses it or changes
// the corner count.

const NOISY_WEDGE: [Vec3; 12] = [
    Vec3::new(-17.120_314, -33.381_428, 42.220_226),
    Vec3::new(-17.120_275, -33.381_447, 43.220_215),
    Vec3::new(-17.120_275, -31.381_422, 42.204_742),
    Vec3::new(-17.120_285, -31.381_422, 43.204_723),
    Vec3::new(-15.120_316, -33.381_454, 42.220_17),
    Vec3::new(-15.120_31, -33.381_44, 43.2202),
    Vec3::new(-15.120_301, -31.381_41, 42.235_65),
    Vec3::new(-15.1203, -31.381_435, 43.235_657),
    Vec3::new(-15.170_575, -33.331_158, 42.219_784),
    Vec3::new(-17.120_325, -32.713_48, 42.881_08),
    Vec3::new(-17.120_29, -33.348_557, 43.219_917),
    Vec3::new(-16.067_837, -32.433_865, 43.212_85),
];

const NOISY_PLATE_OF_9: [Vec3; 9] = [
    Vec3::new(35.745_407, 0.902_456_5, -16.325_554),
    Vec3::new(35.745_396, 0.902_468_9, -16.315_607),
    Vec3::new(35.745_37, 2.902_492_5, -16.325_563),
    Vec3::new(35.745_407, 2.902_468, -16.315_59),
    Vec3::new(37.7454, 0.902_488_2, -16.325_556),
    Vec3::new(37.745_365, 0.902_502, -16.315_563),
    Vec3::new(37.7454, 2.902_503, -16.325_544),
    Vec3::new(37.745_37, 2.902_486_8, -16.315_59),
    Vec3::new(35.745_388, 2.902_485_4, -16.316_998),
];

const NOISY_PLATE_OF_10: [Vec3; 10] = [
    Vec3::new(14.537_056, -42.123, 2.845_451),
    Vec3::new(14.537_053, -42.122_997, 2.859_981_5),
    Vec3::new(14.537_052, -40.122_993, 2.845_452_5),
    Vec3::new(14.537_058, -40.122_997, 2.859_985_8),
    Vec3::new(16.537_052, -42.122_997, 2.845_449),
    Vec3::new(16.537_056, -42.123, 2.859_990_1),
    Vec3::new(16.537_062, -40.122_997, 2.845_452),
    Vec3::new(16.537_054, -40.122_997, 2.859_987_5),
    Vec3::new(16.537_056, -42.122_997, 2.847_177_3),
    Vec3::new(16.537_054, -40.122_993, 2.859_986_5),
];

#[test]
fn a_noisy_wedge_of_12_points_builds_with_10_corners() -> Result<(), PhysicsError> {
    let hull = Hull::new(&NOISY_WEDGE)?;
    assert_eq!(hull.vertices().len(), 10);
    Ok(())
}

#[test]
fn a_noisy_plate_of_9_points_builds_with_8_corners() -> Result<(), PhysicsError> {
    let hull = Hull::new(&NOISY_PLATE_OF_9)?;
    assert_eq!(hull.vertices().len(), 8);
    Ok(())
}

#[test]
fn a_noisy_plate_of_10_points_builds_with_8_corners() -> Result<(), PhysicsError> {
    let hull = Hull::new(&NOISY_PLATE_OF_10)?;
    assert_eq!(hull.vertices().len(), 8);
    Ok(())
}
