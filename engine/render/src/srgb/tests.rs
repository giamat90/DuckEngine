use super::*;

const EPS: f32 = 1.0e-6;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < EPS
}

#[test]
fn black_and_white_stay_where_they_are() {
    assert!(close(to_linear(0.0), 0.0));
    assert!(close(to_linear(1.0), 1.0));
    assert!(close(to_srgb(0.0), 0.0));
    assert!(close(to_srgb(1.0), 1.0));
}

#[test]
fn a_code_of_one_half_is_about_a_fifth_in_linear_light() {
    // The IEC 61966-2-1 curve at 0.5 is 0.21404114.
    assert!((to_linear(0.5) - 0.214_041_14).abs() < 1.0e-5);
    assert!((to_srgb(0.214_041_14) - 0.5).abs() < 1.0e-5);
}

#[test]
fn the_straight_part_near_black_is_the_slope_of_12_92() {
    assert!(close(to_linear(0.04), 0.04 / 12.92));
    assert!(close(to_srgb(0.003), 0.003 * 12.92));
}

#[test]
fn the_two_pieces_of_the_curve_meet_at_the_knee() {
    let below = to_linear(0.040_44);
    let above = to_linear(0.040_46);
    assert!(above > below && above - below < 1.0e-5, "{below} {above}");
    let below = to_srgb(0.003_13);
    let above = to_srgb(0.003_14);
    assert!(above > below && above - below < 1.0e-3, "{below} {above}");
}

#[test]
fn every_byte_code_survives_decoding_and_encoding() {
    for code in 0..=u8::MAX {
        let back = byte_from_linear(linear_from_byte(code));
        assert_eq!(back, code, "code {code}");
    }
}

#[test]
fn the_curve_only_rises() {
    let mut last = -1.0;
    for step in 0..=255 {
        let linear = linear_from_byte(step);
        assert!(linear > last || step == 0, "step {step}");
        last = linear;
    }
}

#[test]
fn a_value_outside_zero_to_one_is_clamped_by_the_encoder_and_passed_by_the_decoder() {
    assert!(close(to_srgb(-0.5), 0.0));
    assert!(close(to_srgb(7.0), 1.0));
    assert!(to_linear(3.0) > 1.0, "a glow above one stays above one");
    assert!(close(to_linear(-0.2), 0.0), "below zero is zero");
    assert!(close(to_srgb(f32::NAN), 0.0));
}

#[test]
fn three_channels_are_decoded_one_by_one() {
    let out = rgb_to_linear([0.5, 1.0, 0.0]);
    assert!(close(out[0], to_linear(0.5)) && close(out[1], 1.0) && close(out[2], 0.0));
}

#[test]
fn a_colour_is_decoded_in_its_colour_channels_and_alpha_is_left_alone() {
    let out = colour_to_linear([0.5, 1.0, 0.0, 0.5]);
    assert!(close(out[0], to_linear(0.5)));
    assert!(close(out[1], 1.0));
    assert!(close(out[2], 0.0));
    assert!(close(out[3], 0.5));
}

#[test]
fn a_known_texel_at_half_light_is_92_not_64() {
    // The image tests of the GPU adapters expect this number: a code of 128 under half the light.
    // Half of the code (64) is what lighting in code values gives, and is too dark.
    assert_eq!(byte_from_linear(linear_from_byte(128) * 0.5), 92);
}

#[test]
fn the_mean_of_black_and_white_codes_is_188_not_127() {
    // Half of the light of white is 0.5 linear, which is code 188 (0.735 of 255); the mean of the
    // codes themselves would be 127 or 128 and too dark.
    assert_eq!(mean_code(&[0, 255]), 188);
    assert_eq!(mean_code(&[0, 255, 0, 255]), 188);
    assert_eq!(mean_code(&[255, 0, 0, 0]), byte_from_linear(0.25));
}

#[test]
fn the_mean_of_equal_codes_is_that_code_for_every_code() {
    for code in 0..=u8::MAX {
        assert_eq!(mean_code(&[code]), code, "one texel of {code}");
        assert_eq!(mean_code(&[code; 4]), code, "four texels of {code}");
        assert_eq!(mean_code(&[code; 3]), code, "three texels of {code}");
    }
}

#[test]
fn the_mean_of_nothing_is_black() {
    assert_eq!(mean_code(&[]), 0);
}

#[test]
fn the_mean_of_two_codes_lies_between_them_and_does_not_depend_on_their_order() {
    for (a, b) in [(0_u8, 10_u8), (10, 200), (37, 38), (254, 255), (0, 255)] {
        let mean = mean_code(&[a, b]);
        assert!(a <= mean && mean <= b, "{a} {b} -> {mean}");
        assert_eq!(mean, mean_code(&[b, a]));
    }
}

#[test]
fn the_nearest_code_search_agrees_with_the_curve_at_every_code_and_between() {
    // Each code, and linear values a little off it, must come back as the nearest code.
    for code in 0..=u8::MAX {
        let linear = linear_from_byte(code);
        assert_eq!(byte_from_linear(linear), code);
        assert_eq!(byte_from_linear(linear * 1.000_1), code);
    }
    assert_eq!(byte_from_linear(-1.0), 0);
    assert_eq!(byte_from_linear(2.0), 255);
    assert_eq!(byte_from_linear(f32::NAN), 0);
}

#[test]
fn the_table_holds_the_linear_light_of_every_code_and_the_mean_with_it_is_the_plain_mean() {
    let table = linear_table();
    for code in 0..=u8::MAX {
        assert!(close(table[usize::from(code)], linear_from_byte(code)));
    }
    assert!(close(table[0], 0.0));
    assert!(close(table[255], 1.0));
    assert_eq!(mean_code_in(&table, &[0, 255]), mean_code(&[0, 255]));
    assert_eq!(mean_code_in(&table, &[]), 0);
}

#[test]
fn the_mean_of_mixed_codes_is_the_code_of_the_mean_light_worked_out_by_hand() {
    // Linear light of 10, 100, 200 is 0.00304, 0.12744, 0.57758; the mean over three is 0.23602,
    // and the code of that light is 133. Over two (10 and 100) it is 0.06524, which is code 72.
    assert_eq!(mean_code(&[10, 100, 200]), 133);
    assert_eq!(mean_code(&[10, 100]), 72);
}
