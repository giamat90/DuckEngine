use super::*;
use assets::dmesh::{IndexType, Mesh, Vertex};

fn must<T, E>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|_| unreachable!())
}

const TRIANGLE: &str =
    "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\n";

#[test]
fn a_triangle_becomes_three_vertices_and_three_indices() {
    let bytes = must(convert_obj(TRIANGLE.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!((mesh.vertex_count(), mesh.index_count()), (3, 3));
    assert_eq!(mesh.index_type(), IndexType::U16);
    // The v of the uv is flipped: OBJ images are bottom-up.
    let expected = Vertex {
        position: [1.0, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [1.0, 1.0],
    };
    assert_eq!(mesh.vertex(1), Some(expected));
}

#[test]
fn a_coloured_vertex_line_gives_the_same_mesh_as_a_plain_one() {
    let plain = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\n";
    let coloured = "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0 0 1\nvn 0 0 1\nf 1//1 2//1 3//1\n";
    assert_eq!(
        must(convert_obj(coloured.as_bytes())),
        must(convert_obj(plain.as_bytes()))
    );
}

#[test]
fn a_quad_is_two_triangles_that_share_their_vertices() {
    let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvn 0 0 1\nf 1//1 2//1 3//1 4//1\n";
    let mesh_bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&mesh_bytes));
    assert_eq!((mesh.vertex_count(), mesh.index_count()), (4, 6));
    let indices: Vec<u32> = (0..6).map(|i| mesh.index(i).unwrap_or(u32::MAX)).collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
}

#[test]
fn the_same_corner_in_two_faces_is_one_vertex() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nvn 0 0 1\nf 1//1 2//1 3//1\nf 2//1 4//1 3//1\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!((mesh.vertex_count(), mesh.index_count()), (4, 6));
}

#[test]
fn without_normals_each_triangle_gets_its_flat_normal_and_its_own_vertices() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nf 1 2 3\nf 2 4 3\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex_count(), 6);
    for i in 0..6 {
        // Counter-clockwise seen from +z, and no uv: zero.
        let position = mesh.vertex(i).map(|v| v.position).unwrap_or_default();
        let expected = Vertex {
            position,
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
        };
        assert_eq!(mesh.vertex(i), Some(expected));
    }
}

#[test]
fn a_clockwise_triangle_without_normals_faces_the_other_way() {
    let text = "v 0 0 0\nv 0 1 0\nv 1 0 0\nf 1 2 3\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex(0).map(|v| v.normal), Some([0.0, 0.0, -1.0]));
}

#[test]
fn a_degenerate_triangle_without_normals_gets_the_up_normal() {
    let text = "v 0 0 0\nv 1 0 0\nv 2 0 0\nf 1 2 3\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex(0).map(|v| v.normal), Some([0.0, 1.0, 0.0]));
}

#[test]
fn a_normal_the_file_gives_is_kept_as_it_is() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvn 0 3 0\nf 1//1 2//1 3//1\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex(0).map(|v| v.normal), Some([0.0, 3.0, 0.0]));
}

#[test]
fn a_file_without_faces_is_refused() {
    assert_eq!(convert_obj(b"v 0 0 0\n"), Err(ConvertError::NoTriangles));
    assert_eq!(convert_obj(b""), Err(ConvertError::NoTriangles));
}

#[test]
fn syntax_errors_and_non_finite_values_are_refused() {
    assert_eq!(convert_obj(b"v 0 0\n"), Err(ConvertError::MeshSyntax(1)));
    let text = "v 0 0 0\nv 1 0 nan\nv 0 1 0\nf 1 2 3\n";
    assert_eq!(
        convert_obj(text.as_bytes()),
        Err(ConvertError::Dmesh(assets::dmesh::DmeshError::BadVertex))
    );
}

#[test]
fn a_big_mesh_switches_to_32_bit_indices() {
    use core::fmt::Write;
    let triangles = 21_846; // 65,538 vertices without normals
    let mut text = String::new();
    for t in 0..triangles {
        let x = f32::from(u16::try_from(t % 1000).unwrap_or(0));
        let _ = writeln!(text, "v {x} 0 0\nv {x} 1 0\nv {x} 0 1");
        let first = t * 3 + 1;
        let _ = writeln!(text, "f {first} {} {}", first + 1, first + 2);
    }
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex_count(), 65_538);
    assert_eq!(mesh.index_type(), IndexType::U32);
    assert_eq!(mesh.index(65_537), Some(65_537));
}

#[test]
fn a_mesh_of_exactly_65536_vertices_keeps_16_bit_indices() {
    use core::fmt::Write;
    let mut text = String::from("vn 0 0 1\n");
    // 65,536 distinct positions, one triangle per three, the last triangle reusing the first.
    for p in 0..65_536u32 {
        let _ = writeln!(text, "v {} {} 0", p % 256, p / 256);
    }
    for t in 0..21_845u32 {
        let first = t * 3 + 1;
        let _ = writeln!(text, "f {first}//1 {}//1 {}//1", first + 1, first + 2);
    }
    let _ = writeln!(text, "f 65535//1 65536//1 1//1");
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    assert_eq!(mesh.vertex_count(), 65_536);
    assert_eq!(mesh.index_type(), IndexType::U16);
}

#[test]
fn conversion_is_deterministic() {
    assert_eq!(
        must(convert_obj(TRIANGLE.as_bytes())),
        must(convert_obj(TRIANGLE.as_bytes()))
    );
}
