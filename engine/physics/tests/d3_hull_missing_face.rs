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
