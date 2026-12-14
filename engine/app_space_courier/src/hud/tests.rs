use super::*;
use crate::font::{CHARACTERS, glyph_mesh, rows};
use core::fmt::Write;
use render::srgb::colour_to_linear;

fn glyphs() -> Glyphs {
    Glyphs {
        first_mesh: 100,
        texture: TextureId::from_raw(0, 1),
    }
}

fn hud(view: (u32, u32)) -> Result<Hud, Error> {
    let mut hud = Hud::new(view)?;
    hud.set_glyphs(glyphs());
    Ok(hud)
}

#[test]
fn a_hud_without_glyphs_shows_nothing_and_with_them_draws_two_instances_a_character()
-> Result<(), Error> {
    let mut hud = Hud::new((800, 450))?;
    assert!(!hud.is_ready());
    hud.show(&["SHOTS 5"]);
    assert!(hud.scene().instances().is_empty());
    hud.set_glyphs(glyphs());
    assert!(hud.is_ready());
    hud.show(&["SHOTS 5"]);
    assert_eq!(
        hud.scene().instances().len(),
        2 * 6,
        "six characters and a gap"
    );
    hud.show(&[]);
    assert!(hud.scene().instances().is_empty());
    Ok(())
}

#[test]
fn characters_past_the_limits_and_outside_the_font_are_left_out() -> Result<(), Error> {
    let mut hud = hud((800, 450))?;
    hud.show(&["A", "B", "C", "D", "E", "F", "G", "H"]);
    assert_eq!(hud.scene().instances().len(), 2 * LINES);
    hud.show(&["AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"]);
    assert_eq!(hud.scene().instances().len(), 2 * LINE_CHARS);
    hud.show(&["a?! "]);
    assert!(hud.scene().instances().is_empty());
    Ok(())
}

#[test]
fn a_zero_view_is_refused_and_a_resize_keeps_the_text() -> Result<(), Error> {
    assert!(matches!(Hud::new((0, 450)), Err(Error::NoView)));
    let mut hud = hud((800, 450))?;
    hud.show(&["A"]);
    assert!(matches!(hud.resize((800, 0)), Err(Error::NoView)));
    hud.resize((450, 450))?;
    assert!((hud.scene().camera().aspect - 1.0).abs() < 1e-6);
    assert_eq!(hud.scene().instances().len(), 2);
    Ok(())
}

#[test]
fn a_line_is_written_with_write_and_cut_at_its_size() {
    let mut line = Line::new();
    assert!(write!(line, "SHOTS {}/{}", 5, 8).is_ok());
    assert_eq!(line.as_str(), "SHOTS 5/8");
    let mut full = Line::new();
    assert!(write!(full, "{}", "X".repeat(LINE_CHARS + 5)).is_err());
    assert_eq!(full.as_str().len(), LINE_CHARS);
    let mut odd = Line::new();
    assert!(write!(odd, "é").is_err());
    assert_eq!(odd.as_str(), "");
    assert_eq!(Line::default().as_str(), "");
}

/// A pixel count or number as a coordinate; the numbers here are far below 2^24.
#[expect(
    clippy::cast_precision_loss,
    reason = "screen sizes in a test are small"
)]
fn coord(n: impl Into<u64>) -> f32 {
    n.into() as f32
}

/// The pixel a coordinate falls in, 0 when it is off the screen to the left or top.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is clamped to zero or more and a screen is far below 2^32 pixels"
)]
fn pixel(at: f32) -> usize {
    at.max(0.0).floor() as usize
}

/// A bitmap of `view` pixels and what is drawn in it.
struct Bitmap {
    view: (u32, u32),
    set: Vec<bool>,
}

impl Bitmap {
    fn at(&self, x: usize, y: usize) -> bool {
        x < self.view.0 as usize
            && y < self.view.1 as usize
            && self.set[y * self.view.0 as usize + x]
    }

    /// The vertex as a position on the screen, in pixels.
    fn screen(&self, mvp: &base::math::Mat4, v: &render::mesh::MeshVertex) -> (f32, f32) {
        let clip = *mvp * base::math::Vec4::new(v.position[0], v.position[1], v.position[2], 1.0);
        let (x, y) = (clip.x / clip.w, clip.y / clip.w);
        (
            (x * 0.5 + 0.5) * coord(self.view.0),
            (0.5 - y * 0.5) * coord(self.view.1),
        )
    }

    /// Sets the pixels whose centre is inside the triangle.
    fn fill(&mut self, corners: [(f32, f32); 3]) {
        let xs = corners.map(|p| p.0);
        let ys = corners.map(|p| p.1);
        let low = |values: [f32; 3]| pixel(values.into_iter().fold(f32::MAX, f32::min));
        let high = |values: [f32; 3]| pixel(values.into_iter().fold(f32::MIN, f32::max)) + 1;
        let rows = low(ys)..high(ys).min(self.view.1 as usize);
        let columns = low(xs)..high(xs).min(self.view.0 as usize);
        let pixels = rows.flat_map(|row| columns.clone().map(move |column| (column, row)));
        let hits: Vec<usize> = pixels
            .filter(|(column, row)| {
                let centre = (
                    coord(u32::try_from(*column).unwrap_or(0)) + 0.5,
                    coord(u32::try_from(*row).unwrap_or(0)) + 0.5,
                );
                inside(corners, centre)
            })
            .map(|(column, row)| row * self.view.0 as usize + column)
            .collect();
        for at in hits {
            self.set[at] = true;
        }
    }
}

/// Whether `point` is inside the triangle `corners`, either winding.
fn inside(corners: [(f32, f32); 3], point: (f32, f32)) -> bool {
    let side = |from: (f32, f32), to: (f32, f32)| {
        (to.0 - from.0) * (point.1 - from.1) - (to.1 - from.1) * (point.0 - from.0)
    };
    let sides = [
        side(corners[0], corners[1]),
        side(corners[1], corners[2]),
        side(corners[2], corners[0]),
    ];
    sides.iter().all(|s| *s >= 0.0) || sides.iter().all(|s| *s <= 0.0)
}

/// Draws the overlay of `hud` the way the GPU would, into a bitmap of `view` pixels: every
/// triangle of every instance of `colour` through the camera of the overlay.
fn raster(hud: &Hud, view: (u32, u32), colour: [f32; 4]) -> Bitmap {
    let size = view.0 as usize * view.1 as usize;
    let mut bitmap = Bitmap {
        view,
        set: vec![false; size],
    };
    let Some(vp) = hud.scene().view_projection() else {
        return bitmap;
    };
    for instance in hud.scene().instances() {
        let index = (instance.mesh.0 - glyphs().first_mesh) as usize;
        let mesh = CHARACTERS.chars().nth(index).and_then(glyph_mesh);
        if instance.material.colour.map(f32::to_bits) != colour.map(f32::to_bits) || mesh.is_none()
        {
            continue;
        }
        let mesh = mesh.unwrap_or_default();
        let mvp = vp * instance.model;
        let screen: Vec<(f32, f32)> = mesh
            .vertices
            .iter()
            .map(|v| bitmap.screen(&mvp, v))
            .collect();
        for triangle in mesh.indices.chunks(3) {
            bitmap.fill([0, 1, 2].map(|n| screen[usize::from(triangle[n])]));
        }
    }
    bitmap
}

/// Whether the cell `column`, `row` (from the top) of the character in `slot` of `line` is lit
/// on the screen, sampled at its centre.
fn lit(bitmap: &Bitmap, (line, slot): (usize, usize), (column, row): (usize, usize)) -> bool {
    let (width, height) = (coord(bitmap.view.0), coord(bitmap.view.1));
    let aspect = width / height;
    let cells = |n: usize| coord(u32::try_from(n).unwrap_or(0));
    let x = -aspect + MARGIN + CELL * (ADVANCE_CELLS * cells(slot) + cells(column) + 0.5);
    let y = 1.0 - MARGIN - CELL * (LINE_CELLS * cells(line) + cells(row) + 0.5);
    bitmap.at(
        pixel((x / aspect * 0.5 + 0.5) * width),
        pixel((0.5 - y * 0.5) * height),
    )
}

/// Whether every cell of `c` is on the screen as the font says, in `slot` of `line`.
fn shows(bitmap: &Bitmap, at: (usize, usize), c: char) -> Result<(), String> {
    let Some(shape) = rows(c) else {
        return Ok(());
    };
    let cells = shape.iter().enumerate().flat_map(|(row, line)| {
        line.chars()
            .enumerate()
            .map(move |(column, cell)| (column, row, cell))
    });
    for (column, row, cell) in cells {
        if lit(bitmap, at, (column, row)) != (cell == '#') {
            return Err(format!("{c} at {at:?}: column {column}, row {row}"));
        }
    }
    Ok(())
}

#[test]
fn the_text_on_the_screen_is_the_text_of_the_font_not_mirrored_not_upside_down() -> Result<(), Error>
{
    let view = (1280, 720);
    let mut hud = hud(view)?;
    let lines = ["SHOTS 5/8", "DOWN 123/300"];
    hud.show(&lines);
    let bitmap = raster(&hud, view, colour_to_linear(TEXT));
    for (line, text) in lines.iter().enumerate() {
        for (slot, c) in text.chars().enumerate() {
            shows(&bitmap, (line, slot), c).map_err(Error::Render)?;
        }
    }
    Ok(())
}

#[test]
fn the_text_is_in_the_top_left_corner_and_is_big_enough_to_read() -> Result<(), Error> {
    let view = (1280, 720);
    let mut hud = hud(view)?;
    hud.show(&["SHOTS 5/8", "DOWN 123/300"]);
    let bitmap = raster(&hud, view, colour_to_linear(TEXT));
    let set: Vec<(usize, usize)> = (0..720)
        .flat_map(|y| (0..1280).map(move |x| (x, y)))
        .filter(|(x, y)| bitmap.at(*x, *y))
        .collect();
    let xs = set.iter().map(|p| p.0);
    let ys = set.iter().map(|p| p.1);
    assert!(xs.clone().min().unwrap_or(9999) < 60 && ys.clone().min().unwrap_or(9999) < 60);
    assert!(
        xs.max().unwrap_or(9999) < 1280 * 3 / 10,
        "the text does not run across the screen"
    );
    assert!(
        ys.max().unwrap_or(9999) < 720 / 4,
        "two lines stay in the top quarter"
    );
    Ok(())
}

#[test]
fn the_shadow_is_drawn_before_the_character_and_a_little_lower_and_to_the_right()
-> Result<(), Error> {
    let mut hud = hud((800, 450))?;
    hud.show(&["A"]);
    let [shadow, text] = hud.scene().instances() else {
        return Err(Error::Render("two instances".to_owned()));
    };
    assert_eq!(
        shadow.material.colour.map(f32::to_bits),
        colour_to_linear(SHADOW).map(f32::to_bits)
    );
    assert_eq!(
        text.material.colour.map(f32::to_bits),
        colour_to_linear(TEXT).map(f32::to_bits)
    );
    let (s, t) = (shadow.model.to_cols_array(), text.model.to_cols_array());
    assert!(s[12] > t[12] && s[13] < t[13], "to the right and lower");
    assert!((s[14] - t[14]).abs() < f32::EPSILON, "the same distance");
    assert_eq!(shadow.mesh, text.mesh);
    assert_eq!(
        shadow.mesh,
        MeshRef(glyphs().first_mesh + index_of('A').unwrap_or(0))
    );
    Ok(())
}
