//! The pictures drawn on the bodies of the map.
//!
//! A picture here is a map, the way an atlas draws one: north at the top, east to the right,
//! longitude 0 in the middle, the whole sphere in one rectangle (equirectangular). The stock sphere
//! of the renderer runs its U the other way (it grows towards the west) and starts at longitude 0,
//! so [`Texels::for_sphere`] turns a map into the picture that sphere needs; the tests pin that the
//! marks of the map land on the right places of the sphere.
//!
//! Version 0 draws a test map, [`graticule`], on the Earth, the Moon and Mars: the body's own
//! colour with a line every 30 degrees and four marks that tell the directions apart. Real maps
//! replace it in the next card of S8; the rest of the path (the sphere, the turn, the upload, the
//! way a body is oriented) stays.
//!
//! Orientation, kept simple and stated: the axis of every body is the ecliptic north (no tilt), the
//! Moon always shows the Earth its longitude 0 (it is tidally locked), the other bodies do not
//! spin and keep longitude 0 towards +x.

use crate::bodies::{Body, position};
use app_sandbox3d::Error;
use assets::dtex::Texture;
use base::math::{Quat, Vec3};
use render::desc::{Rect, TextureDesc, TextureFormat};
use render::device::IRenderDevice;
use render::ids::TextureId;
use render::mips::{level_count, level_size, mip_chain_srgb};
use std::io::Read;
use std::path::Path;

/// Where the maps are looked for when the command line does not say: the folder `tools/imagery`
/// writes to, from the folder the game is run in.
pub const DEFAULT_MAPS: &str = "assets-cache/maps";
/// The largest map file read, bytes: a 4096 by 2048 `dtex` with its mip levels is 45 MB. (A square
/// 4096 by 4096 one is about 85 MB and is refused; that is the limit, on purpose.)
pub const MAX_MAP_BYTES: u64 = 64 * 1024 * 1024;
/// The most texels a map may have on a side (the render port's limit).
pub const MAX_MAP_SIDE: u32 = 4096;
/// Texels across a graticule.
pub const WIDTH: u32 = 256;
/// Texels down a graticule.
pub const HEIGHT: u32 = 128;
/// The colour of the north cap (the top eighth of the map).
pub const NORTH_MARK: [u8; 4] = [230, 60, 60, 255];
/// The colour of the south cap.
pub const SOUTH_MARK: [u8; 4] = [60, 100, 230, 255];
/// The colour of the line of longitude 0.
pub const PRIME_MARK: [u8; 4] = [250, 250, 250, 255];
/// The colour of the square at 90 degrees east, 45 degrees north.
pub const EAST_MARK: [u8; 4] = [250, 60, 230, 255];
/// Half the side of the east mark, texels.
const MARK_HALF: u32 = 6;
/// Texels between two lines of the grid: 30 degrees of longitude.
const GRID_COLUMNS: u32 = WIDTH / 12;
/// Texels between two lines of the grid: 30 degrees of latitude.
const GRID_ROWS: u32 = HEIGHT / 6;
/// Rows of each cap.
const CAP_ROWS: u32 = HEIGHT / 8;
/// How much a line of the grid darkens the colour of the body.
const LINE_DARKEN: f32 = 0.55;

/// A picture: RGBA8 texels, row by row, the first row at the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Texels {
    /// The picture of `width` by `height` texels made by `texel(x, y)`.
    fn made(width: u32, height: u32, texel: impl Fn(u32, u32) -> [u8; 4]) -> Self {
        let rgba = (0..height)
            .flat_map(|row| (0..width).map(move |column| (column, row)))
            .flat_map(|(column, row)| texel(column, row))
            .collect();
        Self {
            width,
            height,
            rgba,
        }
    }

    /// A picture of `width` by `height` texels from `rgba` (4 bytes a texel, row by row, the first
    /// row at the top); `None` when a side is zero or the bytes are not exactly that many.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        let size = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        (width > 0 && height > 0 && rgba.len() == size).then_some(Self {
            width,
            height,
            rgba,
        })
    }

    /// Texels across.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Texels down.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The texels, RGBA8, row by row.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The texel at column `x`, row `y`; the nearest edge texel for a place outside.
    #[must_use]
    pub fn texel(&self, column: u32, row: u32) -> [u8; 4] {
        let column = column.min(self.width.saturating_sub(1)) as usize;
        let row = row.min(self.height.saturating_sub(1)) as usize;
        let at = (row * self.width as usize + column) * 4;
        match self.rgba.get(at..at + 4) {
            Some(&[red, green, blue, alpha]) => [red, green, blue, alpha],
            _ => [0; 4],
        }
    }

    /// The texel under the texture coordinate (`u` to the right, `v` down, both 0 to 1), the way
    /// a nearest sampler with clamping reads it.
    #[must_use]
    pub fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        let at = |t: f32, size: u32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "a coordinate clamped to 0..=1 times a size of a few hundred"
            )]
            let texel = (t.clamp(0.0, 1.0) * size as f32) as u32;
            texel
        };
        self.texel(at(u, self.width), at(v, self.height))
    }

    /// This map as the stock sphere needs it. The sphere's U grows towards the west and its first
    /// column is longitude 0, a map has east on the right and longitude 0 in the middle: so the
    /// picture is mirrored and shifted half a turn. Column `x` of the result is column
    /// `(width / 2 + width - 1 - x) mod width` of the map.
    #[must_use]
    pub fn for_sphere(&self) -> Self {
        let (width, half) = (self.width, self.width / 2);
        Self::made(width, self.height, |x, y| {
            self.texel((half + width - 1 - x) % width, y)
        })
    }
}

/// The colour `base` times `scale`, as texel bytes.
fn scaled(base: [f32; 4], scale: f32) -> [u8; 4] {
    let byte = |c: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a colour of 0 to 1 times 255, rounded"
        )]
        let value = ((c * scale).clamp(0.0, 1.0) * 255.0).round() as u8;
        value
    };
    [byte(base[0]), byte(base[1]), byte(base[2]), 255]
}

/// The test map of a body of `base` colour: the colour, a darker line every 30 degrees, the line
/// of longitude 0 in white, a red cap in the north and a blue one in the south, and a violet square
/// at 90 degrees east and 45 degrees north (the one mark no mirror image keeps in place).
#[must_use]
pub fn graticule(base: [f32; 4]) -> Texels {
    let (ground, line) = (scaled(base, 1.0), scaled(base, LINE_DARKEN));
    Texels::made(WIDTH, HEIGHT, |x, y| {
        let (centre_x, centre_y) = (WIDTH * 3 / 4, HEIGHT / 4);
        let in_east = x.abs_diff(centre_x) <= MARK_HALF && y.abs_diff(centre_y) <= MARK_HALF;
        if in_east {
            EAST_MARK
        } else if y < CAP_ROWS {
            NORTH_MARK
        } else if y >= HEIGHT - CAP_ROWS {
            SOUTH_MARK
        } else if x == WIDTH / 2 - 1 || x == WIDTH / 2 {
            PRIME_MARK
        } else if x % GRID_COLUMNS == 0 || y % GRID_ROWS == 0 {
            line
        } else {
            ground
        }
    })
}

/// Whether the map shows a picture on `body`: the Earth, the Moon and Mars.
#[must_use]
pub fn has_map(body: Body) -> bool {
    matches!(body, Body::Earth | Body::Moon | Body::Mars)
}

/// How `body` is turned at `seconds`: longitude 0 towards +x and the north pole up, except the
/// Moon, whose longitude 0 faces the Earth.
#[must_use]
pub fn orientation(body: Body, seconds: f64) -> Quat {
    if body != Body::Moon {
        return Quat::IDENTITY;
    }
    let (earth, moon) = (
        position(Body::Earth, seconds),
        position(Body::Moon, seconds),
    );
    let (dx, dz) = (earth.x - moon.x, earth.z - moon.z);
    // Turning about +y by `a` takes +x to (cos a, 0, -sin a).
    let angle = (-dz).atan2(dx);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "an angle of a few radians, held to 7 digits"
    )]
    let angle = angle as f32;
    Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), angle).unwrap_or(Quat::IDENTITY)
}

/// The mip levels of `map`, level 0 first: the map is an sRGB texture, so the levels are averaged
/// in linear light and a far body is not too dark (card 9-183). `None` when the pixels do not fit
/// the size.
#[must_use]
pub fn map_chain(map: &Texels) -> Option<Vec<Vec<u8>>> {
    mip_chain_srgb(map.rgba(), map.width(), map.height())
}

/// Puts `map` on `device` as a texture with its whole chain of mip levels.
///
/// # Errors
/// [`Error::Render`] when the picture does not fit its size or the device refuses it.
pub fn upload(device: &mut dyn IRenderDevice, map: &Texels) -> Result<TextureId, Error> {
    let chain = map_chain(map)
        .ok_or_else(|| Error::Render("the map pixels do not fit its size".to_owned()))?;
    let render = |e: render::error::RenderError| Error::Render(format!("{e:?}"));
    let texture = device
        .create_texture(TextureDesc {
            width: map.width(),
            height: map.height(),
            mip_count: level_count(map.width(), map.height()),
            format: TextureFormat::Rgba8Srgb,
        })
        .map_err(render)?;
    for (level, texels) in (0..).zip(&chain) {
        let (width, height) = level_size(map.width(), map.height(), level);
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        if let Err(e) = device.write_texture_level(texture, level, area, texels) {
            // A texture that is not complete is of no use: give it back.
            device.destroy_texture(texture);
            return Err(render(e));
        }
    }
    Ok(texture)
}

/// The picture in the bytes of a `dtex` (its first level; the device makes its own mip levels).
fn decode(bytes: &[u8]) -> Result<Texels, Error> {
    let bad = |what: &str| Error::Render(format!("map file refused: {what}"));
    let texture = Texture::parse(bytes).map_err(|e| bad(&e.to_string()))?;
    let (width, height) = (texture.width(), texture.height());
    if width > MAX_MAP_SIDE || height > MAX_MAP_SIDE {
        return Err(bad("larger than 4096 texels"));
    }
    let level = texture.mip(0).ok_or_else(|| bad("no first level"))?;
    Texels::from_rgba(width, height, level.bytes.to_vec()).ok_or_else(|| bad("empty picture"))
}

/// The map of `body` in `dir`, from the file `<body>.dtex` (the name in lower case). `None` when
/// there is no such file; an error when there is one and it cannot be used (not a file, too large,
/// not a `dtex`, truncated, too wide). The file is opened once and at most [`MAX_MAP_BYTES`] bytes
/// are read, so a file that grows while it is read cannot make the read unbounded.
#[must_use]
pub fn read_map(dir: &Path, body: Body) -> Option<Result<Texels, Error>> {
    let path = dir.join(format!("{}.dtex", body.name().to_ascii_lowercase()));
    let refused = |what: String| Error::Render(format!("map file refused: {what}"));
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => return Some(Err(refused(e.to_string()))),
    };
    let mut bytes = Vec::new();
    let read = file.take(MAX_MAP_BYTES + 1).read_to_end(&mut bytes);
    Some(match read {
        Err(e) => Err(refused(e.to_string())),
        Ok(_) if bytes.len() as u64 > MAX_MAP_BYTES => {
            Err(refused("larger than the limit".to_owned()))
        }
        Ok(_) => decode(&bytes),
    })
}
