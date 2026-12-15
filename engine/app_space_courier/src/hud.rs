//! The heads-up display (card 9-20, W5): lines of text over the picture, drawn through the
//! renderer's overlay. Each character is one instance of the mesh of its glyph (see
//! [`crate::font`]), flat, white texel times a colour, with a dark copy one step down and to the
//! right under it so the text reads over any background.
//!
//! The overlay has a camera of its own: at the origin, looking down -z, a quarter turn of lens, so
//! at distance one the view is 2 units high and `2 * aspect` wide, with (0, 0) in the middle.
//! Characters are placed at z = -1.

use crate::font::{ROWS, index_of};
use app_sandbox3d::Error;
use base::math::{Mat4, Vec3};
use core::fmt;
use render::camera::PerspectiveCamera;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use render::srgb::colour_to_linear;

/// Lines of text the HUD holds.
pub const LINES: usize = 8;
/// Characters of a line at most.
pub const LINE_CHARS: usize = 20;
/// Instances the overlay holds: a character and its shadow.
pub const INSTANCES: usize = LINES * LINE_CHARS * 2;
/// Size of one cell of a character, in overlay units (the view is 2 high).
pub const CELL: f32 = 0.012;
/// Cells from the start of one character to the start of the next.
const ADVANCE_CELLS: f32 = 6.0;
/// Cells from the top of one line to the top of the next.
const LINE_CELLS: f32 = 10.0;
/// Overlay units between the edge of the view and the text.
const MARGIN: f32 = 0.05;
/// Cells the shadow is shifted right and down.
const SHADOW_CELLS: f32 = 0.7;
/// The distance of the text from the overlay camera.
const DISTANCE: f32 = 1.0;
/// The lens of the overlay: a quarter turn, so the view is 2 high at distance one.
const OVERLAY_FOV: f32 = core::f32::consts::FRAC_PI_2;
const TEXT: [f32; 4] = [1.0, 0.93, 0.6, 1.0];
const SHADOW: [f32; 4] = [0.03, 0.03, 0.06, 1.0];

/// What the HUD needs from the renderer: where its glyph meshes start and the texture to draw with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyphs {
    /// The mesh number of the first character of [`crate::font::CHARACTERS`].
    pub first_mesh: u32,
    /// The white texture of the overlay.
    pub texture: TextureId,
}

/// A line of text of fixed size that is written to with `write!`: no allocation. Text that does
/// not fit is cut.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    bytes: [u8; LINE_CHARS],
    len: usize,
}

impl Line {
    /// An empty line.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: [0; LINE_CHARS],
            len: 0,
        }
    }

    /// The text written so far.
    #[must_use]
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

impl Default for Line {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Write for Line {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !text.is_ascii() {
            return Err(fmt::Error);
        }
        let taken = text.len().min(LINE_CHARS - self.len);
        self.bytes[self.len..self.len + taken].copy_from_slice(&text.as_bytes()[..taken]);
        self.len += taken;
        if taken < text.len() {
            return Err(fmt::Error);
        }
        Ok(())
    }
}

/// The overlay scene of the HUD.
pub struct Hud {
    scene: MeshScene,
    glyphs: Option<Glyphs>,
    aspect: f32,
}

/// The camera of the overlay for a view of `aspect` (width over height).
fn overlay_camera(aspect: f32) -> PerspectiveCamera {
    PerspectiveCamera {
        position: Vec3::ZERO,
        target: Vec3::new(0.0, 0.0, -1.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y: OVERLAY_FOV,
        aspect,
        near: 0.1,
        far: 10.0,
    }
}

/// Flat light: everything ambient, so a colour is drawn as it is.
fn flat_light() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(0.0, 0.0, -1.0),
        colour: [0.0, 0.0, 0.0],
        ambient: [1.0, 1.0, 1.0],
    }
}

/// The aspect of a view of `view` pixels; `None` for a zero side.
fn aspect_of(view: (u32, u32)) -> Option<f32> {
    if view.0 == 0 || view.1 == 0 {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "window sizes are far below 2^24, so the f32 ratio is exact enough for a lens"
    )]
    Some(view.0 as f32 / view.1 as f32)
}

/// A small count as a coordinate.
fn num(n: usize) -> f32 {
    f32::from(u8::try_from(n).unwrap_or(u8::MAX))
}

impl Hud {
    /// A HUD for a view of `view` pixels, with nothing to show until [`Self::set_glyphs`].
    ///
    /// # Errors
    /// [`Error::NoView`] for a view with a zero side.
    pub fn new(view: (u32, u32)) -> Result<Self, Error> {
        let aspect = aspect_of(view).ok_or(Error::NoView)?;
        let scene = MeshScene::new(INSTANCES, overlay_camera(aspect), flat_light())
            .map_err(|e| Error::Render(format!("{e:?}")))?;
        Ok(Self {
            scene,
            glyphs: None,
            aspect,
        })
    }

    /// Tells the HUD where the glyph meshes and the texture are; until then it shows nothing.
    pub fn set_glyphs(&mut self, glyphs: Glyphs) {
        self.glyphs = Some(glyphs);
    }

    /// Whether the HUD has glyphs to draw with.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.glyphs.is_some()
    }

    /// Follows a new view size.
    ///
    /// # Errors
    /// [`Error::NoView`] for a zero side; nothing changes then.
    pub fn resize(&mut self, view: (u32, u32)) -> Result<(), Error> {
        self.aspect = aspect_of(view).ok_or(Error::NoView)?;
        self.scene.set_camera(overlay_camera(self.aspect));
        Ok(())
    }

    /// Replaces the text with `lines`, top to bottom, from the top left of the view. Lines past
    /// [`LINES`], characters past [`LINE_CHARS`], and characters that are not in the font (a space
    /// is a gap) are left out.
    pub fn show(&mut self, lines: &[&str]) {
        self.scene.clear();
        let Some(glyphs) = self.glyphs else {
            return;
        };
        let left = -self.aspect + MARGIN;
        let top = 1.0 - MARGIN;
        for (row, line) in lines.iter().take(LINES).enumerate() {
            let y = top - CELL * (num(ROWS) + LINE_CELLS * num(row));
            self.show_line(glyphs, line, Vec3::new(left, y, -DISTANCE));
        }
    }

    /// One line of text, its first character at `start`.
    fn show_line(&mut self, glyphs: Glyphs, line: &str, start: Vec3) {
        for (slot, c) in line.chars().take(LINE_CHARS).enumerate() {
            let at = start + Vec3::new(CELL * ADVANCE_CELLS * num(slot), 0.0, 0.0);
            self.push_character(glyphs, c, at);
        }
    }

    /// The shadow of `c` at `at`, then `c`, so the shadow is drawn first.
    fn push_character(&mut self, glyphs: Glyphs, c: char, at: Vec3) {
        let Some(index) = index_of(c) else {
            return;
        };
        let shadow = at + Vec3::new(CELL * SHADOW_CELLS, -CELL * SHADOW_CELLS, 0.0);
        for (place, colour) in [(shadow, SHADOW), (at, TEXT)] {
            let instance = MeshInstance {
                mesh: MeshRef(glyphs.first_mesh.saturating_add(index)),
                model: Mat4::from_translation(place) * Mat4::from_scale(Vec3::splat(CELL)),
                material: Material {
                    colour: colour_to_linear(colour),
                },
                texture: glyphs.texture,
            };
            // Both fit: the capacity is a shadow and a character for every place of every line.
            let _ = self.scene.push(instance);
        }
    }

    /// The overlay scene, to hand to the renderer.
    #[must_use]
    pub fn scene(&self) -> &MeshScene {
        &self.scene
    }
}

#[cfg(test)]
mod tests;
