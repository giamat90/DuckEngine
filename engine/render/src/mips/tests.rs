use super::*;

#[test]
fn level_zero_is_the_full_size_and_each_level_halves_down_to_one_texel() {
    assert_eq!(level_size(8, 4, 0), (8, 4));
    assert_eq!(level_size(8, 4, 1), (4, 2));
    assert_eq!(level_size(8, 4, 2), (2, 1));
    assert_eq!(level_size(8, 4, 3), (1, 1));
    // An odd size rounds down; the chain never goes below one texel, however far the level.
    assert_eq!(level_size(5, 3, 1), (2, 1));
    assert_eq!(level_size(5, 3, 2), (1, 1));
    assert_eq!(level_size(5, 3, 40), (1, 1));
}

#[test]
fn the_full_chain_has_a_level_for_every_halving_of_the_longer_side() {
    assert_eq!(level_count(1, 1), 1);
    assert_eq!(level_count(4, 2), 3);
    assert_eq!(level_count(5, 3), 3);
    assert_eq!(level_count(64, 64), 7);
    assert_eq!(level_count(1, 256), 9);
}

#[test]
fn the_last_level_of_the_full_chain_is_one_texel() {
    for (w, h) in [(1, 1), (4, 2), (5, 3), (64, 64), (1, 256), (100, 37)] {
        assert_eq!(level_size(w, h, level_count(w, h) - 1), (1, 1), "{w}x{h}");
    }
}

fn texels(values: &[[u8; 4]]) -> Vec<u8> {
    values.iter().flatten().copied().collect()
}

#[test]
fn a_two_by_two_averages_to_one_texel() {
    let level = texels(&[
        [0, 0, 0, 255],
        [100, 40, 8, 255],
        [200, 0, 0, 255],
        [100, 80, 4, 255],
    ]);
    assert_eq!(downsample(&level, 2, 2), Some(vec![100, 30, 3, 255]));
}

#[test]
fn a_checker_averages_to_the_middle_value_and_keeps_the_size_arithmetic() {
    let (dark, light) = ([0, 0, 0, 255], [200, 200, 200, 255]);
    let level: Vec<u8> = (0..16_usize)
        .flat_map(|i| {
            if (i % 4 + i / 4) % 2 == 0 {
                dark
            } else {
                light
            }
        })
        .collect();
    let next = downsample(&level, 4, 4);
    assert_eq!(next, Some(texels(&[[100, 100, 100, 255]; 4])));
}

#[test]
fn an_odd_size_drops_the_last_row_and_column_like_the_level_size_says() {
    // 3x3 -> 1x1: the texel is the average of the top-left 2x2 only.
    let mut level = vec![0_u8; 3 * 3 * 4];
    for (i, texel) in level.chunks_exact_mut(4).enumerate() {
        let value = u8::try_from(i * 10).unwrap_or(u8::MAX);
        texel.copy_from_slice(&[value, value, value, 255]);
    }
    // texels 0, 1, 3, 4 are the top-left 2x2: (0 + 10 + 30 + 40) / 4 = 20.
    assert_eq!(downsample(&level, 3, 3), Some(vec![20, 20, 20, 255]));
}

#[test]
fn a_size_of_one_in_a_direction_averages_along_the_other_only() {
    let level = texels(&[
        [10, 0, 0, 255],
        [30, 0, 0, 255],
        [50, 0, 0, 255],
        [70, 0, 0, 255],
    ]);
    assert_eq!(
        downsample(&level, 4, 1),
        Some(texels(&[[20, 0, 0, 255], [60, 0, 0, 255]]))
    );
}

#[test]
fn a_wrong_byte_count_or_a_zero_size_gives_nothing() {
    assert_eq!(downsample(&[0; 15], 2, 2), None);
    assert_eq!(downsample(&[0; 17], 2, 2), None);
    assert_eq!(downsample(&[], 0, 4), None);
    assert_eq!(
        downsample(&[0; 4], 1, 1),
        None,
        "one texel has no next level"
    );
}

#[test]
fn the_chain_runs_from_the_given_level_down_to_one_texel() {
    let level0 = texels(&[[8; 4]; 8]); // 4x2
    let chain = mip_chain(&level0, 4, 2);
    let sizes: Option<Vec<usize>> = chain.as_ref().map(|c| c.iter().map(Vec::len).collect());
    assert_eq!(sizes, Some(vec![32, 8, 4]));
    assert_eq!(
        chain.as_ref().map(Vec::len),
        Some(level_count(4, 2) as usize)
    );
    assert_eq!(chain.as_ref().and_then(|c| c.first()), Some(&level0));
    assert_eq!(
        chain.as_ref().and_then(|c| c.last()),
        Some(&vec![8, 8, 8, 8])
    );
}

#[test]
fn a_chain_of_a_wrong_sized_image_is_none() {
    assert_eq!(mip_chain(&[0; 7], 2, 1), None);
    assert_eq!(mip_chain(&[0; 7], 1, 1), None);
    assert_eq!(mip_chain(&[], 0, 4), None);
    assert_eq!(mip_chain(&[0; 4], 1, 1), Some(vec![vec![0; 4]]));
}

// Card 9-183: the chain of an sRGB texture averages in linear light.

fn checker_2x2() -> Vec<u8> {
    texels(&[
        [0, 0, 0, 255],
        [255, 255, 255, 255],
        [255, 255, 255, 255],
        [0, 0, 0, 255],
    ])
}

#[test]
fn an_srgb_block_of_black_and_white_codes_averages_to_188_and_the_plain_one_to_127() {
    assert_eq!(
        downsample_srgb(&checker_2x2(), 2, 2),
        Some(vec![188, 188, 188, 255])
    );
    // The plain chain is not changed by this card.
    assert_eq!(
        downsample(&checker_2x2(), 2, 2),
        Some(vec![127, 127, 127, 255])
    );
}

#[test]
fn an_srgb_flat_colour_keeps_its_codes_in_every_level() {
    for code in [0_u8, 1, 12, 100, 128, 200, 254, 255] {
        let level = texels(&[[code, 255 - code, code / 2, 77]; 16]);
        let chain = mip_chain_srgb(&level, 4, 4);
        let flat = vec![code, 255 - code, code / 2, 77];
        assert_eq!(
            chain.as_ref().and_then(|c| c.last()),
            Some(&flat),
            "code {code}"
        );
        assert_eq!(chain.as_ref().map(Vec::len), Some(3));
    }
}

#[test]
fn the_alpha_of_an_srgb_chain_is_averaged_as_it_is_not_as_a_colour() {
    // Alpha is opacity and linear: 0, 0, 0, 255 is 63 (rounded down), not the 137 of a code mean.
    let level = texels(&[
        [10, 10, 10, 0],
        [10, 10, 10, 0],
        [10, 10, 10, 0],
        [10, 10, 10, 255],
    ]);
    assert_eq!(downsample_srgb(&level, 2, 2), Some(vec![10, 10, 10, 63]));
}

#[test]
fn an_srgb_chain_has_the_sizes_of_the_plain_chain_and_a_copy_of_level_zero_first() {
    let level0 = texels(&[[8, 16, 24, 255]; 15]); // 5x3
    let (srgb, plain) = (mip_chain_srgb(&level0, 5, 3), mip_chain(&level0, 5, 3));
    let sizes = |c: &Option<Vec<Vec<u8>>>| c.as_ref().map(|c| c.iter().map(Vec::len).collect());
    let srgb_sizes: Option<Vec<usize>> = sizes(&srgb);
    assert_eq!(srgb_sizes, sizes(&plain));
    assert_eq!(srgb.as_ref().and_then(|c| c.first()), Some(&level0));
}

#[test]
fn an_srgb_odd_size_drops_the_last_row_and_column_like_the_plain_chain() {
    // 3x3 -> 1x1 averages the top-left 2x2 only: codes 0, 255, 255, 0 -> 188.
    let mut level = vec![9_u8; 3 * 3 * 4];
    for (i, texel) in level.chunks_exact_mut(4).enumerate() {
        let value = if matches!(i, 0 | 4) { 0 } else { 255 };
        texel.copy_from_slice(&[value, value, value, 255]);
    }
    assert_eq!(
        downsample_srgb(&level, 3, 3),
        Some(vec![188, 188, 188, 255])
    );
}

#[test]
fn the_end_of_an_srgb_chain_of_a_checker_is_one_texel_of_188() {
    let side = 8_u32;
    let level: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            let value = if (i % side + i / side).is_multiple_of(2) {
                0
            } else {
                255
            };
            [value, value, value, 255]
        })
        .collect();
    let chain = mip_chain_srgb(&level, side, side);
    assert_eq!(
        chain.as_ref().and_then(|c| c.last()),
        Some(&vec![188, 188, 188, 255])
    );
}

#[test]
fn an_srgb_chain_or_step_of_a_wrong_sized_image_is_none() {
    assert_eq!(downsample_srgb(&[0; 15], 2, 2), None);
    assert_eq!(downsample_srgb(&[], 0, 4), None);
    assert_eq!(downsample_srgb(&[0; 4], 1, 1), None);
    assert_eq!(mip_chain_srgb(&[0; 7], 2, 1), None);
    assert_eq!(mip_chain_srgb(&[], 0, 0), None);
}

#[test]
fn an_srgb_edge_block_of_fewer_texels_divides_by_its_own_count() {
    // 3x1 -> 1x1 reads two texels (10 and 100): the light of both, code 72, not a mean over four.
    let level = texels(&[
        [10, 10, 10, 255],
        [100, 100, 100, 255],
        [200, 200, 200, 255],
    ]);
    assert_eq!(downsample_srgb(&level, 3, 1), Some(vec![72, 72, 72, 255]));
}
