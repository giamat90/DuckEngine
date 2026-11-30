//! Test support (card 8-138): a flat grid as the bytes of a `dmesh`.

use assets::dmesh::{self, IndexType, Vertex};

/// A grid of this many vertices on a side has 66,049 vertices: more than 16-bit indices reach.
pub const WIDE_SIDE: u32 = 257;
/// The distance between two grid vertices, and where the grid starts: far from the origin.
const STEP: f32 = 4.0;
const START: f32 = 100.0;

/// A flat grid of `side` by `side` vertices, two triangles a cell, as the bytes of a `dmesh`.
pub fn grid_file(side: u32, index_type: IndexType) -> Vec<u8> {
    let vertices: Vec<Vertex> = (0..side * side)
        .map(|i| Vertex {
            position: [
                START + f32::from(u16::try_from(i % side).unwrap_or(0)) * STEP,
                0.0,
                f32::from(u16::try_from(i / side).unwrap_or(0)) * STEP,
            ],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
        })
        .collect();
    let mut indices = Vec::new();
    for row in 0..side - 1 {
        for column in 0..side - 1 {
            let corner = row * side + column;
            indices.extend([
                corner,
                corner + side,
                corner + 1,
                corner + 1,
                corner + side,
                corner + side + 1,
            ]);
        }
    }
    let mut bytes =
        vec![0u8; dmesh::encoded_len(vertices.len(), indices.len(), index_type).unwrap_or(0)];
    assert!(dmesh::encode_into(&mut bytes, &vertices, &indices, index_type).is_ok());
    bytes
}
