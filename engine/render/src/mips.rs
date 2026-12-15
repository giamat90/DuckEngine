//! Mip levels of a texture as plain functions (card 8-35): the size of a level, the length of the
//! full chain, and a box-filtered chain for 8-bit RGBA texels made on the CPU. The port does not
//! make levels (`IRenderDevice::write_texture_level` takes them one by one, the shape of Vulkan
//! and D3D12); this is the helper a sample or a loader uses when its texture has only level 0. The
//! size rule is the one of the `.dtex` texture format.
//!
//! The box filter of [`downsample`] and [`mip_chain`] averages the 8-bit values as they are (no gamma
//! curve), the right thing for data and for plain `Rgba8` texels; a mean of sRGB codes is too dark
//! (card 8-43). [`downsample_srgb`] and [`mip_chain_srgb`] are for the texels of an `Rgba8Srgb`
//! texture: the colour channels are averaged in linear light and written back as codes, alpha is
//! opacity and is averaged as it is (card 9-183).

use crate::srgb::{linear_table, mean_code_in};

/// Bytes per texel of the 8-bit formats.
const TEXEL: usize = 4;

/// Width and height of mip level `level` of a `width` by `height` texture: half of the level above
/// (rounded down), never below one texel.
#[must_use]
pub fn level_size(width: u32, height: u32, level: u32) -> (u32, u32) {
    let shrink = |side: u32| side.checked_shr(level).unwrap_or(0).max(1);
    (shrink(width), shrink(height))
}

/// Number of levels of the full chain, down to one texel (at least 1).
#[must_use]
pub fn level_count(width: u32, height: u32) -> u32 {
    u32::BITS - width.max(height).leading_zeros().min(u32::BITS - 1)
}

/// The next level of 8-bit RGBA `texels` (`width` by `height`): each texel is the average of a 2x2
/// block of the level above, channel by channel and rounded down (a side of one texel is not
/// halved; of an odd side above one, the last row or column is left out), with no gamma curve
/// applied. `None` for a size of zero, one texel (it has no next level) or a byte count that is not
/// `width * height * 4`.
#[must_use]
pub fn downsample(texels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    downsample_with(texels, width, height, &average_found)
}

/// [`downsample`] for the texels of an sRGB texture: the red, green and blue codes of a block are
/// averaged in linear light (see [`crate::srgb::mean_code`]) and alpha as it is, rounded down. The same sizes and
/// the same refusals as [`downsample`].
#[must_use]
pub fn downsample_srgb(texels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let table = linear_table();
    downsample_with(texels, width, height, &|found, count| {
        average_found_srgb(&table, found, count)
    })
}

/// How a block of texels becomes one texel.
type Average<'a> = &'a dyn Fn(&[[u8; TEXEL]; 4], usize) -> [u8; TEXEL];

fn downsample_with(
    texels: &[u8],
    width: u32,
    height: u32,
    average: Average<'_>,
) -> Option<Vec<u8>> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    if w == 0
        || h == 0
        || (w == 1 && h == 1)
        || texels.len() != w.checked_mul(h)?.checked_mul(TEXEL)?
    {
        return None;
    }
    let (next_w, next_h) = level_size(width, height, 1);
    let (next_w, next_h) = (usize::try_from(next_w).ok()?, usize::try_from(next_h).ok()?);
    let mut next = Vec::with_capacity(next_w * next_h * TEXEL);
    for y in 0..next_h {
        for x in 0..next_w {
            let (found, count) = block(texels, w, h, x, y);
            next.extend_from_slice(&average(&found, count));
        }
    }
    Some(next)
}

/// The (up to) 2x2 texels of the level above that make texel `(x, y)`, and how many there are.
fn block(texels: &[u8], w: usize, h: usize, x: usize, y: usize) -> ([[u8; TEXEL]; 4], usize) {
    let mut found = [[0_u8; TEXEL]; 4];
    let mut count = 0;
    for sy in (2 * y)..(2 * y + 2).min(h) {
        for sx in (2 * x)..(2 * x + 2).min(w) {
            found[count].copy_from_slice(&texels[(sy * w + sx) * TEXEL..][..TEXEL]);
            count += 1;
        }
    }
    (found, count)
}

/// The mean of channel `channel` of the first `count` texels, rounded down.
fn plain_mean(found: &[[u8; TEXEL]; 4], count: usize, channel: usize) -> u8 {
    let total: u32 = found[..count].iter().map(|t| u32::from(t[channel])).sum();
    let count = u32::try_from(count).unwrap_or(1).max(1);
    u8::try_from(total / count).unwrap_or(u8::MAX)
}

/// The average of the first `count` texels of a block.
fn average_found(found: &[[u8; TEXEL]; 4], count: usize) -> [u8; TEXEL] {
    [0, 1, 2, 3].map(|channel| plain_mean(found, count, channel))
}

/// [`average_found`] with the colour channels averaged in linear light.
fn average_found_srgb(table: &[f32; 256], found: &[[u8; TEXEL]; 4], count: usize) -> [u8; TEXEL] {
    let colour = |channel: usize| {
        let codes = found.map(|texel| texel[channel]);
        mean_code_in(table, &codes[..count])
    };
    [colour(0), colour(1), colour(2), plain_mean(found, count, 3)]
}

/// Every level of the full chain from `texels` (level 0, `width` by `height`, 8-bit RGBA): the
/// first element is a copy of the input. `None` when `texels` is not `width * height * 4` bytes or
/// a size is zero.
#[must_use]
pub fn mip_chain(texels: &[u8], width: u32, height: u32) -> Option<Vec<Vec<u8>>> {
    chain_with(texels, width, height, downsample)
}

/// [`mip_chain`] for the texels of an sRGB texture, made with [`downsample_srgb`].
#[must_use]
pub fn mip_chain_srgb(texels: &[u8], width: u32, height: u32) -> Option<Vec<Vec<u8>>> {
    chain_with(texels, width, height, downsample_srgb)
}

fn chain_with(
    texels: &[u8],
    width: u32,
    height: u32,
    step: fn(&[u8], u32, u32) -> Option<Vec<u8>>,
) -> Option<Vec<Vec<u8>>> {
    let expected = usize::try_from(width)
        .ok()?
        .checked_mul(usize::try_from(height).ok()?)?
        .checked_mul(TEXEL)?;
    if width == 0 || height == 0 || texels.len() != expected {
        return None;
    }
    let mut chain = vec![texels.to_vec()];
    let (mut w, mut h) = (width, height);
    while (w, h) != (1, 1) {
        let next = step(chain.last()?, w, h)?;
        (w, h) = level_size(w, h, 1);
        chain.push(next);
    }
    Some(chain)
}

#[cfg(test)]
mod tests;
