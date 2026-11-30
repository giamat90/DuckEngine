use super::*;

fn must<T, E>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|_| unreachable!())
}

fn vertex(x: f32, y: f32, z: f32) -> Vertex {
    Vertex {
        position: [x, y, z],
        normal: [0.0, 0.0, 1.0],
        uv: [x, y],
    }
}

fn triangle() -> [Vertex; 3] {
    [
        vertex(0.0, 0.0, 0.0),
        vertex(1.0, 0.0, 0.0),
        vertex(0.0, 1.0, 0.0),
    ]
}

fn file(vertices: &[Vertex], indices: &[u32], index_type: IndexType) -> Vec<u8> {
    let mut out = vec![0u8; must(encoded_len(vertices.len(), indices.len(), index_type))];
    must(encode_into(&mut out, vertices, indices, index_type));
    out
}

fn triangle_file() -> Vec<u8> {
    file(&triangle(), &[0, 1, 2], IndexType::U16)
}

#[test]
fn round_trip_with_16_bit_indices() {
    let bytes = triangle_file();
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!((mesh.vertex_count(), mesh.index_count()), (3, 3));
    assert_eq!(mesh.index_type(), IndexType::U16);
    assert_eq!(mesh.vertex(1), Some(vertex(1.0, 0.0, 0.0)));
    assert_eq!(mesh.vertex(2), Some(vertex(0.0, 1.0, 0.0)));
    assert_eq!(
        (mesh.index(0), mesh.index(1), mesh.index(2)),
        (Some(0), Some(1), Some(2))
    );
}

#[test]
fn round_trip_with_32_bit_indices() {
    let bytes = file(&triangle(), &[2, 1, 0, 0, 1, 2], IndexType::U32);
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.index_type(), IndexType::U32);
    assert_eq!(mesh.index_count(), 6);
    assert_eq!(mesh.index(0), Some(2));
    assert_eq!(mesh.index(5), Some(2));
    assert_eq!(mesh.index_bytes().len(), 24);
}

#[test]
fn header_and_body_layout_is_fixed() {
    let bytes = triangle_file();
    assert_eq!(&bytes[0..4], b"DMSH");
    assert_eq!(bytes[4..6], 0u16.to_le_bytes());
    assert_eq!(bytes[6], 0, "vertex format: position, normal, uv");
    assert_eq!(bytes[7], 0, "index type: 16 bit");
    assert_eq!(bytes[8..12], 3u32.to_le_bytes());
    assert_eq!(bytes[12..16], 3u32.to_le_bytes());
    assert_eq!(HEADER_LEN, 16);
    assert_eq!(VERTEX_STRIDE, 32);
    assert_eq!(bytes.len(), HEADER_LEN + 3 * 32 + 3 * 2);
    // The second vertex: position (1, 0, 0), normal (0, 0, 1), uv (1, 0), each a little-endian f32.
    let second = &bytes[HEADER_LEN + 32..HEADER_LEN + 64];
    let floats = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0];
    for (slot, value) in second.chunks_exact(4).zip(floats) {
        assert_eq!(slot, value.to_le_bytes());
    }
    // The indices come after the vertices, little-endian.
    assert_eq!(&bytes[HEADER_LEN + 96..], &[0, 0, 1, 0, 2, 0]);
}

#[test]
fn the_byte_views_are_the_file_sections() {
    let bytes = triangle_file();
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex_bytes(), &bytes[HEADER_LEN..HEADER_LEN + 96]);
    assert_eq!(mesh.index_bytes(), &bytes[HEADER_LEN + 96..]);
}

#[test]
fn views_past_the_end_are_none() {
    let bytes = triangle_file();
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex(3), None);
    assert_eq!(mesh.index(3), None);
}

#[test]
fn encoded_len_counts_header_vertices_and_indices() {
    assert_eq!(must(encoded_len(3, 3, IndexType::U16)), 16 + 96 + 6);
    assert_eq!(must(encoded_len(3, 3, IndexType::U32)), 16 + 96 + 12);
    assert_eq!(
        must(encode_into(
            &mut [0u8; 118],
            &triangle(),
            &[0, 1, 2],
            IndexType::U16
        )),
        118
    );
}

#[test]
fn rejects_empty_input_and_a_short_header() {
    assert_eq!(Mesh::parse(&[]), Err(DmeshError::Truncated));
    assert_eq!(
        Mesh::parse(&triangle_file()[..HEADER_LEN - 1]),
        Err(DmeshError::Truncated)
    );
}

#[test]
fn rejects_wrong_magic_version_and_formats() {
    let mut bytes = triangle_file();
    bytes[0] = b'X';
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::BadMagic));
    let mut bytes = triangle_file();
    bytes[4] = 1;
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::UnsupportedVersion(1)));
    let mut bytes = triangle_file();
    bytes[6] = 9;
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::UnsupportedFormat(9)));
    let mut bytes = triangle_file();
    bytes[7] = 2;
    assert_eq!(
        Mesh::parse(&bytes),
        Err(DmeshError::UnsupportedIndexType(2))
    );
}

#[test]
fn rejects_zero_and_too_many_vertices_and_indices() {
    let with_counts = |vertices: u32, indices: u32| {
        let mut bytes = triangle_file();
        bytes[8..12].copy_from_slice(&vertices.to_le_bytes());
        bytes[12..16].copy_from_slice(&indices.to_le_bytes());
        bytes
    };
    for (vertices, indices) in [(0, 3), (3, 0)] {
        assert_eq!(
            Mesh::parse(&with_counts(vertices, indices)),
            Err(DmeshError::BadCounts)
        );
    }
    let max_v = u32::try_from(MAX_VERTICES).unwrap_or(u32::MAX);
    let max_i = u32::try_from(MAX_INDICES).unwrap_or(u32::MAX);
    for (vertices, indices) in [(max_v + 1, 3), (3, max_i + 3), (u32::MAX, u32::MAX)] {
        assert_eq!(
            Mesh::parse(&with_counts(vertices, indices)),
            Err(DmeshError::BadCounts)
        );
    }
}

#[test]
fn rejects_an_index_count_that_is_not_whole_triangles() {
    let mut bytes = triangle_file();
    bytes[12..16].copy_from_slice(&4u32.to_le_bytes());
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::BadCounts));
}

#[test]
fn a_header_that_claims_a_huge_mesh_is_refused_from_the_length_alone() {
    let mut bytes = file(&triangle(), &[0, 1, 2], IndexType::U32);
    let max_v = u32::try_from(MAX_VERTICES).unwrap_or(u32::MAX);
    bytes[8..12].copy_from_slice(&max_v.to_le_bytes());
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::Truncated));
}

#[test]
fn rejects_truncated_and_trailing_data() {
    let bytes = triangle_file();
    assert_eq!(
        Mesh::parse(&bytes[..bytes.len() - 1]),
        Err(DmeshError::Truncated)
    );
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(Mesh::parse(&longer), Err(DmeshError::TrailingData));
}

#[test]
fn rejects_an_index_past_the_last_vertex() {
    let mut bytes = triangle_file();
    let at = HEADER_LEN + 96 + 4;
    bytes[at..at + 2].copy_from_slice(&3u16.to_le_bytes());
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::BadIndex));
    let mut wide = file(&triangle(), &[0, 1, 2], IndexType::U32);
    let at = HEADER_LEN + 96 + 8;
    wide[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Mesh::parse(&wide), Err(DmeshError::BadIndex));
}

#[test]
fn rejects_a_vertex_value_that_is_not_finite() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        // Each of the eight floats of the second vertex in turn.
        for float in 0..8 {
            let mut bytes = triangle_file();
            let at = HEADER_LEN + 32 + 4 * float;
            bytes[at..at + 4].copy_from_slice(&bad.to_le_bytes());
            assert_eq!(
                Mesh::parse(&bytes),
                Err(DmeshError::BadVertex),
                "{bad} {float}"
            );
        }
    }
}

#[test]
fn sixteen_bit_indices_cannot_address_more_than_65536_vertices() {
    let many = vec![vertex(0.0, 0.0, 0.0); 65_537];
    assert_eq!(
        encoded_len(many.len(), 3, IndexType::U16),
        Err(DmeshError::BadCounts)
    );
    let ok = vec![vertex(0.0, 0.0, 0.0); 65_536];
    assert!(encoded_len(ok.len(), 3, IndexType::U16).is_ok());
    // The reader refuses the same file from its header, before reading the body.
    let mut bytes = triangle_file();
    bytes[8..12].copy_from_slice(&65_537u32.to_le_bytes());
    assert_eq!(Mesh::parse(&bytes), Err(DmeshError::BadCounts));
}

#[test]
fn encode_rejects_wrong_arguments() {
    let t = triangle();
    let mut out = [0u8; 118];
    assert_eq!(
        encode_into(&mut out, &t, &[0, 1, 3], IndexType::U16),
        Err(DmeshError::BadIndex)
    );
    assert_eq!(
        encode_into(&mut out, &t, &[0, 1, 70_000], IndexType::U16),
        Err(DmeshError::BadIndex)
    );
    assert_eq!(
        encode_into(&mut out, &t, &[0, 1], IndexType::U16),
        Err(DmeshError::BadCounts)
    );
    assert_eq!(
        encode_into(&mut out, &[], &[0, 1, 2], IndexType::U16),
        Err(DmeshError::BadCounts)
    );
    assert_eq!(
        encode_into(&mut [0u8; 117], &t, &[0, 1, 2], IndexType::U16),
        Err(DmeshError::Truncated)
    );
    let mut bad = triangle();
    bad[1].normal[2] = f32::NAN;
    assert_eq!(
        encode_into(&mut out, &bad, &[0, 1, 2], IndexType::U16),
        Err(DmeshError::BadVertex)
    );
}

#[test]
fn encode_writes_only_the_bytes_of_the_file() {
    let mut out = [0xAAu8; 130];
    let written = must(encode_into(
        &mut out,
        &triangle(),
        &[0, 1, 2],
        IndexType::U16,
    ));
    assert_eq!(written, 118);
    assert!(out[118..].iter().all(|&b| b == 0xAA));
}

/// A small deterministic generator for the hostile-input test.
fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 33
}

/// Every index of the mesh names a vertex that can be read.
fn fully_readable(mesh: &Mesh<'_>) -> bool {
    (0..mesh.index_count()).all(|i| {
        let index = mesh.index(i).unwrap_or(u32::MAX);
        mesh.vertex(index).is_some()
    })
}

#[test]
fn hostile_input_never_panics() {
    let bytes = file(&triangle(), &[0, 1, 2, 2, 1, 0], IndexType::U32);
    for cut in 0..bytes.len() {
        assert!(Mesh::parse(&bytes[..cut]).is_err(), "prefix {cut}");
    }
    let mut state = 7;
    for _ in 0..2000 {
        let mut copy = bytes.clone();
        for _ in 0..=next(&mut state) % 3 {
            let at = usize::try_from(next(&mut state)).unwrap_or(0) % copy.len();
            copy[at] = u8::try_from(next(&mut state) & 0xFF).unwrap_or(0);
        }
        // Whatever the bytes are, parsing answers; an accepted file is fully readable.
        if let Ok(mesh) = Mesh::parse(&copy) {
            assert!(fully_readable(&mesh));
        }
    }
}

#[test]
fn every_error_has_its_own_message() {
    let all = [
        DmeshError::Truncated,
        DmeshError::BadMagic,
        DmeshError::UnsupportedVersion(1),
        DmeshError::UnsupportedFormat(1),
        DmeshError::UnsupportedIndexType(1),
        DmeshError::BadCounts,
        DmeshError::BadIndex,
        DmeshError::BadVertex,
        DmeshError::TrailingData,
    ];
    let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    for (i, a) in texts.iter().enumerate() {
        assert!(!a.is_empty());
        assert!(texts[i + 1..].iter().all(|b| a != b));
    }
}
