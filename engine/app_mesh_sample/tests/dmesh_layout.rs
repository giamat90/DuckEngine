//! Card 8-16: the vertex section of a `dmesh` file is the vertex buffer the 3D mesh frontend stages,
//! byte for byte, and its index section is the 16-bit index buffer, so a mesh read from a file can
//! be uploaded as it is. `assets` does not know the render crate; this test is where the two
//! layouts meet.

use assets::dmesh::{IndexType, Mesh, VERTEX_STRIDE, Vertex, encode_into, encoded_len};
use render::mesh::{
    MESH_VERTEX_STRIDE, MeshVertex, cube_indices, cube_vertices, encode_mesh_vertices,
};

fn file_of_the_cube() -> Vec<u8> {
    let vertices: Vec<Vertex> = cube_vertices()
        .iter()
        .map(|v| Vertex {
            position: v.position,
            normal: v.normal,
            uv: v.uv,
        })
        .collect();
    let indices: Vec<u32> = cube_indices().iter().map(|&i| u32::from(i)).collect();
    let len = encoded_len(vertices.len(), indices.len(), IndexType::U16).unwrap_or(0);
    let mut out = vec![0u8; len];
    assert_eq!(
        encode_into(&mut out, &vertices, &indices, IndexType::U16),
        Ok(len)
    );
    out
}

#[test]
fn the_vertex_stride_is_the_one_of_the_mesh_frontend() {
    assert_eq!(
        VERTEX_STRIDE,
        usize::try_from(MESH_VERTEX_STRIDE).unwrap_or(0)
    );
}

#[test]
fn the_vertex_section_is_the_staged_vertex_buffer() {
    let file = file_of_the_cube();
    let mesh = Mesh::parse(&file).unwrap_or_else(|_| unreachable!());
    let staged: Vec<MeshVertex> = cube_vertices().to_vec();
    let mut expected = vec![0u8; staged.len() * VERTEX_STRIDE];
    assert!(encode_mesh_vertices(&staged, &mut expected));
    assert_eq!(mesh.vertex_bytes(), expected.as_slice());
}

#[test]
fn the_index_section_is_the_16_bit_index_buffer() {
    let file = file_of_the_cube();
    let mesh = Mesh::parse(&file).unwrap_or_else(|_| unreachable!());
    let expected: Vec<u8> = cube_indices()
        .iter()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    assert_eq!(mesh.index_bytes(), expected.as_slice());
}
