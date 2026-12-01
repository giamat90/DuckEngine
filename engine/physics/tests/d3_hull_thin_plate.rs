//! Card 9-40: since card 9-39 the second and third build attempts of `Hull::new` accepted a very thin
//! plate whose noise is as large as its thickness, with a hull that leaves one of the points outside it. The points
//! below are the worst case of an independent fuzz of the 9-39 review: 13 points of a plate 2.2e-4 of
//! its size thick, 600 from the origin; the built hull had 10 corners, a volume 9.1% off the exact
//! hull's, and one point 1.7e-4 of the size outside it. They are generated points, not a model.

use base::math::Vec3;
use physics::core::PhysicsError;
use physics::d3::Hull;

/// The 13 points of the plate.
const NOISY_THIN_PLATE: [Vec3; 13] = [
    Vec3::new(609.819, -410.858_15, 507.716_74),
    Vec3::new(609.819, -410.858_22, 507.716_8),
    Vec3::new(610.064_2, -410.886_14, 507.736_42),
    Vec3::new(610.064_15, -410.886_2, 507.736_48),
    Vec3::new(610.194_46, -410.736_1, 507.884_16),
    Vec3::new(610.194_46, -410.736_15, 507.884_22),
    Vec3::new(610.079_47, -410.558_04, 508.012_15),
    Vec3::new(610.079_47, -410.558_1, 508.012_2),
    Vec3::new(609.834_3, -410.530_06, 507.992_46),
    Vec3::new(609.834_2, -410.530_12, 507.992_52),
    Vec3::new(609.704, -410.680_1, 507.844_73),
    Vec3::new(609.704, -410.680_15, 507.844_8),
    Vec3::new(610.045_65, -410.784_5, 507.817_84),
];

#[test]
fn a_hull_that_leaves_a_point_outside_is_refused() {
    assert_eq!(
        Hull::new(&NOISY_THIN_PLATE).err(),
        Some(PhysicsError::InvalidShape)
    );
}

/// Eight points of a fuzz case that `Hull::new` built before card 9-39 (and still builds): the built hull
/// leaves a point a few plane tolerances outside, and that is accepted as before.
const OFF_BY_A_FEW_TOLERANCES: [Vec3; 8] = [
    Vec3::new(-0.588_364_7, -1.208_895_1, -0.009_032_845_5),
    Vec3::new(-0.840_390_56, -0.702_174_4, 0.417_227_2),
    Vec3::new(-0.258_741_32, -0.880_814_85, 0.652_388_6),
    Vec3::new(-0.554_803_25, -1.184_970_9, -0.055_131_02),
    Vec3::new(-0.359_350_14, -0.289_593_94, -0.237_521_89),
    Vec3::new(0.970_085_56, 0.017_798_87, -0.784_670_35),
    Vec3::new(-0.554_884_2, -1.185_007_3, -0.055_167_08),
    Vec3::new(-0.532_464_3, -0.830_739_26, 0.491_024_58),
];

#[test]
fn a_hull_that_leaves_a_point_a_few_tolerances_out_is_kept() {
    assert!(Hull::new(&OFF_BY_A_FEW_TOLERANCES).is_ok());
}
