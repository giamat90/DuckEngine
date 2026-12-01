use super::*;
use assets::dmesh::{IndexType, Vertex, encode_into, encoded_len};
use base::math::{Quat, Vec3};

/// The 12 triangles of an indexed box of 8 corners.
const BOX_TRIANGLES: [u32; 36] = [
    0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5,
    7, 1, 7, 3,
];

/// The corners of a box of the given size, turned and moved the way a modelling tool might.
fn corners(half: Vec3, turn: Quat, at: Vec3) -> Vec<Vec3> {
    (0..8)
        .map(|k| {
            let sign = |bit: u32| if (k >> bit) & 1 == 1 { 1.0 } else { -1.0 };
            let local = Vec3::new(half.x * sign(0), half.y * sign(1), half.z * sign(2));
            turn.rotate(local) + at
        })
        .collect()
}

fn dmesh_of(points: &[Vec3], normal: Vec3, index_type: IndexType) -> Vec<u8> {
    let vertices: Vec<Vertex> = points
        .iter()
        .map(|p| Vertex {
            position: [p.x, p.y, p.z],
            normal: [normal.x, normal.y, normal.z],
            uv: [0.25, 0.75],
        })
        .collect();
    let len = encoded_len(vertices.len(), BOX_TRIANGLES.len(), index_type).unwrap_or(0);
    let mut bytes = vec![0_u8; len];
    assert!(encode_into(&mut bytes, &vertices, &BOX_TRIANGLES, index_type).is_ok());
    bytes
}

fn hull_text(points: &[Vec3]) -> String {
    let lines: Vec<String> = points
        .iter()
        .map(|p| format!("v {} {} {}", p.x, p.y, p.z))
        .collect();
    format!("# assetc hull: test\n{}\n", lines.join("\n"))
}

fn turned() -> Quat {
    Quat::from_axis_angle(
        Vec3::new(1.0, 2.0, 3.0).normalized().unwrap_or(Vec3::Y),
        0.9,
    )
    .unwrap_or(Quat::IDENTITY)
}

fn load(half: Vec3, turn: Quat, at: Vec3) -> Model {
    let points = corners(half, turn, at);
    let mesh = dmesh_of(&points, Vec3::Z, IndexType::U16);
    Model::load(&mesh, &hull_text(&points)).unwrap_or_else(|_| unreachable!())
}

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).length() < 1.0e-4
}

#[test]
fn the_baked_mesh_corners_are_the_corners_of_the_hull() {
    let model = load(
        Vec3::new(0.5, 1.0, 1.5),
        turned(),
        Vec3::new(5.0, -3.0, 2.0),
    );
    assert_eq!(model.mesh.vertices.len(), 8);
    for vertex in &model.mesh.vertices {
        let at = Vec3::new(vertex.position[0], vertex.position[1], vertex.position[2]);
        assert!(
            model.hull.vertices().iter().any(|c| close(*c, at)),
            "{at:?} is not a corner of the hull"
        );
    }
}

#[test]
fn the_baked_mesh_is_centred_on_the_centre_of_mass() {
    let model = load(
        Vec3::new(0.5, 1.0, 1.5),
        turned(),
        Vec3::new(5.0, -3.0, 2.0),
    );
    let sum = model.mesh.vertices.iter().fold(Vec3::ZERO, |sum, v| {
        sum + Vec3::new(v.position[0], v.position[1], v.position[2])
    });
    assert!(sum.length() < 1.0e-3, "{sum:?}");
}

#[test]
fn the_normals_are_turned_with_the_positions_and_the_uvs_and_triangles_are_kept() {
    let points = corners(
        Vec3::new(0.5, 1.0, 1.5),
        turned(),
        Vec3::new(5.0, -3.0, 2.0),
    );
    let bytes = dmesh_of(&points, Vec3::Z, IndexType::U16);
    let model = Model::load(&bytes, &hull_text(&points)).unwrap_or_else(|_| unreachable!());
    let expected = model.hull.orientation().conjugate().rotate(Vec3::Z);
    for vertex in &model.mesh.vertices {
        let normal = Vec3::new(vertex.normal[0], vertex.normal[1], vertex.normal[2]);
        assert!(close(normal, expected), "{normal:?} against {expected:?}");
        assert!((vertex.uv[0] - 0.25).abs() < 1e-6 && (vertex.uv[1] - 0.75).abs() < 1e-6);
    }
    let wanted: Vec<u16> = BOX_TRIANGLES
        .iter()
        .map(|&i| u16::try_from(i).unwrap_or(0))
        .collect();
    assert_eq!(model.mesh.indices, wanted);
}

#[test]
fn a_model_already_at_the_origin_and_aligned_is_not_moved() {
    let model = load(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO);
    for vertex in &model.mesh.vertices {
        let at = Vec3::new(vertex.position[0], vertex.position[1], vertex.position[2]);
        assert!(
            (at.x.abs() - 1.0).abs() < 1.0e-4
                && (at.y.abs() - 1.0).abs() < 1.0e-4
                && (at.z.abs() - 1.0).abs() < 1.0e-4
        );
    }
}

#[test]
fn hull_text_takes_comments_and_blank_lines_and_reports_the_line_of_a_bad_one() {
    let points = corners(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO);
    let mesh = dmesh_of(&points, Vec3::Z, IndexType::U16);
    let with_noise = format!("\n# a comment\n\n   {}\n# end\n", hull_text(&points));
    assert!(Model::load(&mesh, &with_noise).is_ok());
    let bad = hull_text(&points).replace("v -1 -1 -1", "v -1 -1");
    assert_eq!(
        Model::load(&mesh, &bad).map(|_| ()),
        Err(ModelError::HullSyntax(2))
    );
    let word = hull_text(&points).replacen("v ", "p ", 1);
    assert_eq!(
        Model::load(&mesh, &word).map(|_| ()),
        Err(ModelError::HullSyntax(2))
    );
    let number = hull_text(&points).replacen("v -1", "v x", 1);
    assert_eq!(
        Model::load(&mesh, &number).map(|_| ()),
        Err(ModelError::HullSyntax(2))
    );
}

#[test]
fn a_hull_that_does_not_build_is_refused() {
    let points = corners(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO);
    let mesh = dmesh_of(&points, Vec3::Z, IndexType::U16);
    let flat = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\n";
    assert_eq!(
        Model::load(&mesh, flat).map(|_| ()),
        Err(ModelError::Hull(PhysicsError::InvalidShape))
    );
    assert_eq!(
        Model::load(&mesh, "").map(|_| ()),
        Err(ModelError::Hull(PhysicsError::InvalidShape))
    );
    let nan = hull_text(&points).replacen("v -1", "v NaN", 1);
    assert_eq!(
        Model::load(&mesh, &nan).map(|_| ()),
        Err(ModelError::Hull(PhysicsError::NotFinite))
    );
}

#[test]
fn a_file_that_is_not_a_dmesh_or_has_wide_indices_is_refused() {
    let points = corners(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO);
    let text = hull_text(&points);
    assert!(matches!(
        Model::load(b"not a mesh", &text).map(|_| ()),
        Err(ModelError::Mesh(_))
    ));
    let wide = dmesh_of(&points, Vec3::Z, IndexType::U32);
    assert_eq!(
        Model::load(&wide, &text).map(|_| ()),
        Err(ModelError::WideIndices)
    );
}

#[test]
fn every_error_has_its_own_message() {
    let all = [
        ModelError::Mesh(assets::dmesh::DmeshError::Truncated),
        ModelError::WideIndices,
        ModelError::HullSyntax(3),
        ModelError::Hull(PhysicsError::InvalidShape),
        ModelError::TooBig,
    ];
    let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    for (i, a) in texts.iter().enumerate() {
        assert!(!a.is_empty());
        assert!(texts[i + 1..].iter().all(|b| a != b));
    }
    assert!(texts[2].contains('3'));
}

#[test]
fn a_model_in_the_wrong_unit_is_refused_and_a_byte_order_mark_is_not_a_problem() {
    let big = corners(Vec3::new(100.0, 100.0, 100.0), Quat::IDENTITY, Vec3::ZERO);
    let mesh = dmesh_of(&big, Vec3::Z, IndexType::U16);
    assert_eq!(
        Model::load(&mesh, &hull_text(&big)).map(|_| ()),
        Err(ModelError::TooBig)
    );
    let small = corners(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO);
    let mesh = dmesh_of(&small, Vec3::Z, IndexType::U16);
    let with_mark = format!("{}{}", '\u{feff}', hull_text(&small));
    assert!(Model::load(&mesh, &with_mark).is_ok());
}
