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

/// The triangles of a converted mesh as three positions and the sum of their vertex normals.
fn triangles(bytes: &[u8]) -> Vec<([[f32; 3]; 3], [f32; 3])> {
    let mesh = must(Mesh::parse(bytes));
    let vertex = |i: u32| mesh.vertex(i);
    (0..mesh.index_count() / 3)
        .map(|t| {
            let corners: Vec<Vertex> = (0..3)
                .map(|k| must(vertex(mesh.index(3 * t + k).unwrap_or(0)).ok_or(())))
                .collect();
            let sum = [0, 1, 2].map(|axis| corners.iter().map(|v| v.normal[axis]).sum::<f32>());
            (
                [
                    corners[0].position,
                    corners[1].position,
                    corners[2].position,
                ],
                sum,
            )
        })
        .collect()
}

fn geometric_normal(corners: [[f32; 3]; 3]) -> [f32; 3] {
    let a = sub(corners[0], corners[1]);
    let b = sub(corners[0], corners[2]);
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// How many triangles are wound against the sum of their vertex normals.
fn wound_against_their_normals(bytes: &[u8]) -> usize {
    triangles(bytes)
        .into_iter()
        .filter(|(corners, sum)| {
            let n = geometric_normal(*corners);
            n[0] * sum[0] + n[1] * sum[1] + n[2] * sum[2] < 0.0
        })
        .count()
}

/// A quad of Suzanne (Blender's head, card 9-42), corners and vertex normals as the file has them.
fn suzanne_quad(positions: [&str; 4], normals: [&str; 4]) -> String {
    let vertices = positions
        .map(|p| {
            format!(
                "v {p}
"
            )
        })
        .concat();
    let normals = normals
        .map(|n| {
            format!(
                "vn {n}
"
            )
        })
        .concat();
    format!(
        "{vertices}{normals}f 1//1 2//2 3//3 4//4
"
    )
}

fn quad_162() -> String {
    suzanne_quad(
        [
            "-2.369062 1.025123 4.853892",
            "-2.330000 1.009498 4.814830",
            "-2.369062 1.150123 4.916392",
            "-2.392500 1.103248 4.846080",
        ],
        [
            "0.812713 -0.275017 0.513676",
            "0.714310 0.072516 0.696062",
            "0.141702 -0.305627 0.941548",
            "0.694082 0.165340 0.700652",
        ],
    )
}

fn quad_143() -> String {
    suzanne_quad(
        [
            "-2.494062 1.064186 4.900767",
            "-2.494062 1.056373 4.853892",
            "-2.494062 1.111061 4.846080",
            "-2.533125 1.126686 4.885142",
        ],
        [
            "-0.000001 0.782774 0.622306",
            "-0.000005 0.713994 0.700152",
            "-0.000002 0.736985 0.675910",
            "0.446275 0.799591 0.401863",
        ],
    )
}

fn quad_494() -> String {
    suzanne_quad(
        [
            "-1.673750 1.579811 3.900767",
            "-1.603437 1.657936 3.869517",
            "-1.634687 1.634498 3.721080",
            "-1.720625 1.517311 3.666392",
        ],
        [
            "0.763071 0.353906 0.540807",
            "-0.460194 0.803504 0.377628",
            "-0.488877 0.515727 -0.703580",
            "0.636186 0.103506 -0.764561",
        ],
    )
}

fn quad_158() -> String {
    suzanne_quad(
        [
            "-2.494062 0.962623 4.908580",
            "-2.415937 1.001686 4.908580",
            "-2.384687 1.025123 4.932017",
            "-2.494062 1.048561 4.932017",
        ],
        [
            "0.000000 -0.524078 0.851670",
            "0.233670 -0.601708 0.763771",
            "0.474477 -0.086582 0.875999",
            "0.000000 0.043292 0.999062",
        ],
    )
}

#[test]
fn a_bent_quad_is_cut_along_the_diagonal_that_agrees_with_its_normals() {
    for quad in [quad_162(), quad_143(), quad_494()] {
        let bytes = must(convert_obj(quad.as_bytes()));
        assert_eq!(wound_against_their_normals(&bytes), 0, "{quad}");
    }
}

#[test]
fn a_bent_quad_that_the_fan_cuts_well_is_cut_by_the_fan() {
    let bytes = must(convert_obj(quad_158().as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    let indices: Vec<u32> = (0..6).map(|i| mesh.index(i).unwrap_or(u32::MAX)).collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(wound_against_their_normals(&bytes), 0);
}

#[test]
fn a_concave_quad_without_normals_is_cut_inside_itself() {
    // An arrowhead (area 4) whose reflex corner is the second: the fan from the first corner would
    // cut along the diagonal outside it.
    let text = "v 4 0 0
v 1 1 0
v 0 4 0
v 0 0 0
f 1 2 3 4
";
    let bytes = must(convert_obj(text.as_bytes()));
    let tris = triangles(&bytes);
    assert_eq!(tris.len(), 2);
    let mut area = 0.0;
    for (corners, _) in tris {
        let n = geometric_normal(corners);
        assert!(n[2] > 0.0, "a triangle is wound the wrong way: {n:?}");
        area += 0.5 * n[2];
    }
    assert!((area - 4.0).abs() < 1.0e-5, "{area}");
}

#[test]
fn a_polygon_of_five_corners_is_still_a_fan() {
    let text = "v 0 0 0
v 2 0 0
v 3 1 0
v 1 2 0
v -1 1 0
vn 0 0 1
f 1//1 2//1 3//1 4//1 5//1
";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    let indices: Vec<u32> = (0..9).map(|i| mesh.index(i).unwrap_or(u32::MAX)).collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3, 0, 3, 4]);
}

#[test]
fn a_quad_whose_diagonals_both_disagree_with_its_normals_keeps_the_fan() {
    // The normals point to the back of a flat convex quad: both cuts disagree equally.
    let text = "v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
vn 0 0 -1
f 1//1 2//1 3//1 4//1
";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    let indices: Vec<u32> = (0..6).map(|i| mesh.index(i).unwrap_or(u32::MAX)).collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
}

#[test]
fn a_concave_quad_with_a_normal_on_one_corner_only_is_cut_by_its_shape() {
    let text = "v 4 0 0
v 1 1 0
v 0 4 0
v 0 0 0
vn 0 0 1
f 1 2 3 4//1
";
    let bytes = must(convert_obj(text.as_bytes()));
    for (corners, _) in triangles(&bytes) {
        assert!(geometric_normal(corners)[2] > 0.0, "{corners:?}");
    }
}

/// The summed area of the triangles in the z = 0 plane, and whether all are wound counter-clockwise.
fn flat_area_and_winding(bytes: &[u8]) -> (f32, bool) {
    let tris = triangles(bytes);
    let up = tris
        .iter()
        .all(|(corners, _)| geometric_normal(*corners)[2] > 0.0);
    let area = tris
        .iter()
        .map(|(corners, _)| 0.5 * geometric_normal(*corners)[2])
        .sum();
    (area, up)
}

#[test]
fn a_concave_hexagon_is_cut_into_triangles_inside_it() {
    // An L (area 3) that starts at (2, 0): the fan from there winds the third triangle the wrong way.
    let text = "v 2 0 0
v 2 1 0
v 1 1 0
v 1 2 0
v 0 2 0
v 0 0 0
f 1 2 3 4 5 6
";
    let bytes = must(convert_obj(text.as_bytes()));
    assert_eq!(triangles(&bytes).len(), 4);
    let (area, up) = flat_area_and_winding(&bytes);
    assert!(up, "a triangle is wound the wrong way");
    assert!((area - 3.0).abs() < 1.0e-5, "{area}");
}

#[test]
fn a_concave_hexagon_listed_clockwise_keeps_its_winding() {
    // The same L listed clockwise from a corner whose fan fails: every triangle is wound clockwise.
    let text = "v 2 1 0
v 2 0 0
v 0 0 0
v 0 2 0
v 1 2 0
v 1 1 0
f 1 2 3 4 5 6
";
    let bytes = must(convert_obj(text.as_bytes()));
    let tris = triangles(&bytes);
    assert_eq!(tris.len(), 4);
    let (mut area, mut down) = (0.0, true);
    for (corners, _) in tris {
        let z = geometric_normal(corners)[2];
        down &= z < 0.0;
        area -= 0.5 * z;
    }
    assert!(down && (area - 3.0).abs() < 1.0e-5, "{down} {area}");
}

#[test]
fn a_convex_hexagon_is_still_a_fan() {
    let text = "v 1 0 0
v 2 0 0
v 3 1 0
v 2 2 0
v 1 2 0
v 0 1 0
vn 0 0 1
f 1//1 2//1 3//1 4//1 5//1 6//1
";
    let bytes = must(convert_obj(text.as_bytes()));
    let mesh = must(Mesh::parse(&bytes));
    let indices: Vec<u32> = (0..12).map(|i| mesh.index(i).unwrap_or(u32::MAX)).collect();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5]);
}

#[test]
fn a_concave_polygon_in_another_plane_is_cut_inside_itself() {
    // The L of the first test standing in the plane x = 0 (y, z as its two axes), seen from +x.
    let text = "v 0 2 0\nv 0 2 1\nv 0 1 1\nv 0 1 2\nv 0 0 2\nv 0 0 0\nf 1 2 3 4 5 6\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let tris = triangles(&bytes);
    assert_eq!(tris.len(), 4);
    let mut area = 0.0;
    for (corners, _) in tris {
        let x = geometric_normal(corners)[0];
        assert!(x > 0.0, "a triangle is wound the wrong way: {corners:?}");
        area += 0.5 * x;
    }
    assert!((area - 3.0).abs() < 1.0e-5, "{area}");
}

#[test]
fn a_polygon_that_crosses_itself_is_still_cut_into_triangles() {
    // Found by a search: no corner of it is an ear, so ear clipping gives up and the fan is used.
    let text = "v 3 3 0\nv 4 6 0\nv 6 0 0\nv 5 3 0\nv 2 5 0\nf 1 2 3 4 5\n";
    let bytes = must(convert_obj(text.as_bytes()));
    assert_eq!(triangles(&bytes).len(), 3);
}

#[test]
fn a_concave_hexagon_that_starts_at_its_reflex_corner_is_cut_inside_itself() {
    // The L again, listed from the inner corner: the first corner is not an ear.
    let text = "v 1 1 0\nv 1 2 0\nv 0 2 0\nv 0 0 0\nv 2 0 0\nv 2 1 0\nf 1 2 3 4 5 6\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let (area, up) = flat_area_and_winding(&bytes);
    assert!(up, "a triangle is wound the wrong way");
    assert!((area - 3.0).abs() < 1.0e-5, "{area}");
}

#[test]
fn a_concave_pentagon_is_cut_without_covering_its_notch() {
    // A square with a dent: the corner at (0, 0) is convex but its triangle contains the dent's tip.
    let text = "v 0 0 0\nv 4 0 0\nv 4 4 0\nv 2 1 0\nv 0 4 0\nf 1 2 3 4 5\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let (area, up) = flat_area_and_winding(&bytes);
    assert!(up, "a triangle is wound the wrong way");
    assert!((area - 10.0).abs() < 1.0e-5, "{area}");
}

#[test]
fn a_pentagon_with_a_reflex_corner_in_the_middle_is_cut_inside_itself() {
    // Found by a search among simple pentagons: the fan is wrong, and clipping a corner that turns
    // the wrong way would give a triangle wound against the polygon.
    let text = "v 0 3 0\nv 4 5 0\nv 1 1 0\nv 6 5 0\nv 6 8 0\nf 1 2 3 4 5\n";
    let bytes = must(convert_obj(text.as_bytes()));
    let (area, up) = flat_area_and_winding(&bytes);
    assert!(up, "a triangle is wound the wrong way");
    assert!((area - 11.0).abs() < 1.0e-4, "{area}");
}
