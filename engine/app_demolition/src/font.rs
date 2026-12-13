//! A bitmap font of 5 by 7 cells (card 9-20, W5): the shape of each character as text rows, and
//! the mesh of a character, one flat square for each lit cell, in a plane facing +z. The cell
//! size is one unit; an instance scales it. Only the characters the game writes are in it.

use app_sandbox3d::mesh::MeshData;
use render::mesh::MeshVertex;

/// Cells across one character.
pub const COLUMNS: usize = 5;
/// Cells down one character.
pub const ROWS: usize = 7;
/// The characters of the font, in the order of their meshes: a space has no mesh of its own.
pub const CHARACTERS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ:/-.";
/// The texture coordinate of every vertex: the one white texel of the overlay.
const TEXEL: [f32; 2] = [0.5, 0.5];

/// The shape of each character of [`CHARACTERS`], in that order, as seven rows of five cells
/// (`#` lit).
const SHAPES: [[&str; ROWS]; 40] = [
    [
        ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
    ], // 0
    [
        "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
    ], // 1
    [
        ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
    ], // 2
    [
        ".###.", "#...#", "....#", "..##.", "....#", "#...#", ".###.",
    ], // 3
    [
        "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
    ], // 4
    [
        "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
    ], // 5
    [
        "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.",
    ], // 6
    [
        "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
    ], // 7
    [
        ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
    ], // 8
    [
        ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..",
    ], // 9
    [
        ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
    ], // A
    [
        "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.",
    ], // B
    [
        ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.",
    ], // C
    [
        "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
    ], // D
    [
        "#####", "#....", "#....", "####.", "#....", "#....", "#####",
    ], // E
    [
        "#####", "#....", "#....", "####.", "#....", "#....", "#....",
    ], // F
    [
        ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####",
    ], // G
    [
        "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
    ], // H
    [
        ".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.",
    ], // I
    [
        "..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##..",
    ], // J
    [
        "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#",
    ], // K
    [
        "#....", "#....", "#....", "#....", "#....", "#....", "#####",
    ], // L
    [
        "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
    ], // M
    [
        "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
    ], // N
    [
        ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
    ], // O
    [
        "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
    ], // P
    [
        ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#",
    ], // Q
    [
        "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
    ], // R
    [
        ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
    ], // S
    [
        "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
    ], // T
    [
        "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
    ], // U
    [
        "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..",
    ], // V
    [
        "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "##.##", "#...#",
    ], // W
    [
        "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#",
    ], // X
    [
        "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..",
    ], // Y
    [
        "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####",
    ], // Z
    [
        ".....", "..#..", "..#..", ".....", "..#..", "..#..", ".....",
    ], // :
    [
        "....#", "....#", "...#.", "..#..", ".#...", "#....", "#....",
    ], // /
    [
        ".....", ".....", ".....", "#####", ".....", ".....", ".....",
    ], // -
    [
        ".....", ".....", ".....", ".....", ".....", ".##..", ".##..",
    ], // .
];

/// The seven rows of `c`, five cells each (`#` lit); `None` for a character that is not in the
/// font (a space included).
#[must_use]
pub fn rows(c: char) -> Option<[&'static str; ROWS]> {
    SHAPES.get(position(c)?).copied()
}

/// The place of `c` in [`CHARACTERS`].
fn position(c: char) -> Option<usize> {
    CHARACTERS.chars().position(|known| known == c)
}

/// The number of the mesh of `c` among the meshes of [`meshes`]; `None` for a space and for a
/// character that is not in the font.
#[must_use]
pub fn index_of(c: char) -> Option<u32> {
    position(c).and_then(|at| u32::try_from(at).ok())
}

/// The mesh of one character: a unit square for each lit cell, the top row at the top (y = 6 to
/// 7), the left column at the left (x = 0 to 1), facing +z. `None` for a character that is not in
/// the font.
#[must_use]
pub fn glyph_mesh(c: char) -> Option<MeshData> {
    let rows = rows(c)?;
    let mut mesh = MeshData::default();
    let lit = rows.iter().enumerate().flat_map(|(row, line)| {
        line.chars()
            .enumerate()
            .filter(|(_, cell)| *cell == '#')
            .map(move |(column, _)| (column, ROWS - 1 - row))
    });
    for (column, up) in lit {
        push_cell(&mut mesh, column, up);
    }
    Some(mesh)
}

/// Adds the square at `column`, `up` cells from the left and the bottom.
fn push_cell(mesh: &mut MeshData, column: usize, up: usize) {
    let (x, y) = (cell_number(column), cell_number(up));
    let first = u16::try_from(mesh.vertices.len()).unwrap_or(u16::MAX);
    for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        mesh.vertices.push(MeshVertex {
            position: [x + dx, y + dy, 0.0],
            normal: [0.0, 0.0, 1.0],
            uv: TEXEL,
        });
    }
    mesh.indices
        .extend([0, 1, 2, 2, 1, 3].map(|corner| first.saturating_add(corner)));
}

/// A cell number as a coordinate.
fn cell_number(n: usize) -> f32 {
    f32::from(u8::try_from(n).unwrap_or(u8::MAX))
}

/// The meshes of every character of [`CHARACTERS`], in that order.
#[must_use]
pub fn meshes() -> Vec<MeshData> {
    CHARACTERS.chars().filter_map(glyph_mesh).collect()
}

#[cfg(test)]
mod tests;
