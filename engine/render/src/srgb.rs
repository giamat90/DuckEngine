//! The sRGB transfer curve (IEC 61966-2-1) as plain functions (card 9-25): the code a picture file
//! stores, or an author types as a colour, and the linear light that lighting adds and multiplies.
//!
//! A texture of format [`crate::desc::TextureFormat::Rgba8Srgb`] is decoded by the device when a
//! shader samples it; a colour that is given to the scene is decoded once with
//! [`colour_to_linear`]; a lit shader writes [`to_srgb`] of its result (the GLSL of
//! `lit_srgb.frag` is the same curve). The image tests of the GPU adapters check the device and the
//! shader against these functions.

/// Highest value of an 8-bit channel.
const BYTE_MAX: f32 = 255.0;
/// Where the straight part of the sRGB code ends (the knee), in code units.
const CODE_KNEE: f32 = 0.040_45;
/// Where the straight part of the curve ends, in linear light.
const LINEAR_KNEE: f32 = 0.003_130_8;
/// Slope of the straight part.
const SLOPE: f32 = 12.92;
/// The power part: `((x + OFFSET) / SCALE) ^ GAMMA` and its inverse.
const OFFSET: f32 = 0.055;
const SCALE: f32 = 1.055;
const GAMMA: f32 = 2.4;

/// Linear light of an sRGB code `code` in 0 to 1. Below zero is zero; above one is not clamped
/// (a colour made brighter than white stays brighter than white).
#[must_use]
pub fn to_linear(code: f32) -> f32 {
    if code.is_nan() || code <= 0.0 {
        0.0
    } else if code <= CODE_KNEE {
        code / SLOPE
    } else {
        ((code + OFFSET) / SCALE).powf(GAMMA)
    }
}

/// The sRGB code of linear light `linear`, clamped to 0 to 1 (not a number gives 0).
#[must_use]
pub fn to_srgb(linear: f32) -> f32 {
    if linear.is_nan() || linear <= 0.0 {
        0.0
    } else if linear >= 1.0 {
        1.0
    } else if linear <= LINEAR_KNEE {
        linear * SLOPE
    } else {
        SCALE * linear.powf(1.0 / GAMMA) - OFFSET
    }
}

/// Linear light of the 8-bit sRGB code `code`.
#[must_use]
pub fn linear_from_byte(code: u8) -> f32 {
    to_linear(f32::from(code) / BYTE_MAX)
}

/// The 8-bit sRGB code nearest to linear light `linear`.
#[must_use]
pub fn byte_from_linear(linear: f32) -> u8 {
    // `to_srgb` is in 0 to 1, so `scaled` is in 0 to 255.
    let scaled = (to_srgb(linear) * BYTE_MAX).round();
    // The first code that is not below `scaled`, by halving the range of codes.
    let (mut low, mut high) = (0_u8, u8::MAX);
    while low < high {
        let middle = low + (high - low) / 2;
        if f32::from(middle) >= scaled {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

/// Linear light of every 8-bit sRGB code, by code: a table for code that decodes many texels (a
/// whole picture), where [`linear_from_byte`] one by one would evaluate the curve for each.
#[must_use]
pub fn linear_table() -> [f32; 256] {
    let mut table = [0.0; 256];
    for (code, slot) in (0..=u8::MAX).zip(table.iter_mut()) {
        *slot = linear_from_byte(code);
    }
    table
}

/// The mean of 8-bit sRGB codes taken in linear light, as a code: the code of the light of
/// several texels together (a block of a picture that is shown smaller), not the mean of the codes
/// (card 9-183: black and white codes average to 188, not 127). No codes give 0. It makes the
/// table of [`linear_table`] on each call; for many blocks use [`mean_code_in`].
#[must_use]
pub fn mean_code(codes: &[u8]) -> u8 {
    mean_code_in(&linear_table(), codes)
}

/// [`mean_code`] with the table of [`linear_table`] made by the caller once. It is meant for a few
/// codes (a block of a picture); beyond 65,535 codes the count saturates and the mean is wrong.
#[must_use]
pub fn mean_code_in(table: &[f32; 256], codes: &[u8]) -> u8 {
    let count = f32::from(u16::try_from(codes.len()).unwrap_or(u16::MAX));
    if count == 0.0 {
        return 0;
    }
    let total: f32 = codes.iter().map(|code| table[usize::from(*code)]).sum();
    byte_from_linear(total / count)
}

/// A colour of four channels with its colour channels decoded to linear light; alpha is opacity
/// and is left alone.
#[must_use]
pub fn colour_to_linear([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [to_linear(r), to_linear(g), to_linear(b), a]
}

/// Three colour channels decoded to linear light (the colour of a light).
#[must_use]
pub fn rgb_to_linear([r, g, b]: [f32; 3]) -> [f32; 3] {
    [to_linear(r), to_linear(g), to_linear(b)]
}

#[cfg(test)]
mod tests;
