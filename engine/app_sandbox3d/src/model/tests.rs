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
        ModelError::Mismatch('y'),
    ];
    let texts: Vec<String> = all.iter().map(ToString::to_string).collect();
    for (i, a) in texts.iter().enumerate() {
        assert!(!a.is_empty());
        assert!(texts[i + 1..].iter().all(|b| a != b));
    }
    assert!(texts[2].contains('3'));
    assert!(texts[5].contains('y'));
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

// ---- a hull that belongs to the mesh (card 9-56) -------------------------------------------

/// The mesh of a box of `half` sides at `at`, turned like a modelling tool might, loaded with the
/// hull file of the box of `hull_half` sides at `hull_at` (a hull of the same model has the same
/// `half` and `at`).
fn paired(half: Vec3, at: Vec3, hull_half: Vec3, hull_at: Vec3) -> Result<(), ModelError> {
    let mesh = dmesh_of(&corners(half, Quat::IDENTITY, at), Vec3::Z, IndexType::U16);
    let hull = hull_text(&corners(hull_half, Quat::IDENTITY, hull_at));
    Model::load(&mesh, &hull).map(|_| ())
}

const SIDES: Vec3 = Vec3::new(0.5, 1.0, 1.5);
const AWAY: Vec3 = Vec3::new(5.0, -3.0, 2.0);

#[test]
fn the_hull_of_the_same_model_is_accepted_wherever_the_modelling_tool_put_it() {
    assert_eq!(paired(SIDES, AWAY, SIDES, AWAY), Ok(()));
    assert_eq!(paired(SIDES, Vec3::ZERO, SIDES, Vec3::ZERO), Ok(()));
}

#[test]
fn the_hull_of_another_place_is_refused_and_names_the_axis() {
    // The same box, a metre away along y only: the hull leaves the box of the mesh on y.
    assert_eq!(
        paired(SIDES, AWAY, SIDES, AWAY + Vec3::new(0.0, 1.0, 0.0)),
        Err(ModelError::Mismatch('y'))
    );
    assert_eq!(
        paired(SIDES, AWAY, SIDES, AWAY + Vec3::new(1.0, 0.0, 0.0)),
        Err(ModelError::Mismatch('x'))
    );
    assert_eq!(
        paired(SIDES, AWAY, SIDES, AWAY + Vec3::new(0.0, 0.0, -1.0)),
        Err(ModelError::Mismatch('z'))
    );
}

#[test]
fn the_hull_of_a_much_smaller_model_is_refused() {
    // A tenth of the size on every axis, at the same centre: inside the box, but it covers far
    // less than half of it.
    assert_eq!(
        paired(SIDES, AWAY, SIDES * 0.1, AWAY),
        Err(ModelError::Mismatch('x'))
    );
    // Only one axis too short: that axis is the one named.
    assert_eq!(
        paired(SIDES, AWAY, Vec3::new(0.5, 0.3, 1.5), AWAY),
        Err(ModelError::Mismatch('y'))
    );
}

#[test]
fn a_hand_made_hull_that_covers_most_of_the_mesh_is_accepted() {
    // Smaller on every axis but over half of each extent, centred: a simplified hull.
    assert_eq!(paired(SIDES, AWAY, SIDES * 0.8, AWAY), Ok(()));
    assert_eq!(paired(SIDES, AWAY, SIDES * 0.55, AWAY), Ok(()));
    assert!(paired(SIDES, AWAY, SIDES * 0.45, AWAY).is_err());
}

#[test]
fn a_hull_that_leaves_the_box_of_the_mesh_by_less_than_a_hundredth_of_it_is_accepted() {
    // 0.2 % of the extent outside on each side of x: accepted; 3 % outside: refused.
    assert_eq!(
        paired(SIDES, AWAY, Vec3::new(0.502, 1.0, 1.5), AWAY),
        Ok(())
    );
    assert_eq!(
        paired(SIDES, AWAY, Vec3::new(0.53, 1.0, 1.5), AWAY),
        Err(ModelError::Mismatch('x'))
    );
}

#[test]
fn the_errors_of_the_file_come_before_the_mismatch() {
    // A hull of the wrong unit is "too big", not "mismatch", whatever the mesh is.
    let big = corners(Vec3::splat(100.0), Quat::IDENTITY, Vec3::ZERO);
    let small = dmesh_of(
        &corners(Vec3::splat(1.0), Quat::IDENTITY, Vec3::ZERO),
        Vec3::Z,
        IndexType::U16,
    );
    assert_eq!(
        Model::load(&small, &hull_text(&big)).map(|_| ()),
        Err(ModelError::TooBig)
    );
}

// ---- the limits of the rule, on boxes of 100 m so that the flat tolerance does not matter ---

/// The box of a mesh from 0 to 100 m on every axis.
const MESH_BOX: ([f32; 3], [f32; 3]) = ([0.0; 3], [100.0; 3]);

#[test]
fn the_overshoot_limit_is_a_hundredth_of_the_extent() {
    // 0.99 m outside of 100 m passes, 1.01 m fails, on either side of the box.
    let under = ([-0.99, 0.0, 0.0], [100.0, 100.0, 100.0]);
    let over = ([-1.01, 0.0, 0.0], [100.0, 100.0, 100.0]);
    assert_eq!(mismatched_axis(MESH_BOX, under), None);
    assert_eq!(mismatched_axis(MESH_BOX, over), Some('x'));
    let under = ([0.0, 0.0, 0.0], [100.0, 100.0, 100.99]);
    let over = ([0.0, 0.0, 0.0], [100.0, 100.0, 101.01]);
    assert_eq!(mismatched_axis(MESH_BOX, under), None);
    assert_eq!(mismatched_axis(MESH_BOX, over), Some('z'));
}

#[test]
fn the_cover_limit_is_half_of_the_extent() {
    // 50.5 m of 100 m passes, 49.5 m fails.
    let enough = ([0.0, 24.75, 0.0], [100.0, 75.25, 100.0]);
    let short = ([0.0, 25.25, 0.0], [100.0, 74.75, 100.0]);
    assert_eq!(mismatched_axis(MESH_BOX, enough), None);
    assert_eq!(mismatched_axis(MESH_BOX, short), Some('y'));
}

#[test]
fn a_flat_mesh_allows_a_hair_of_overshoot_and_no_thickness() {
    // A quad in the plane y = 0: a hull as flat as float noise passes, one with thickness does not.
    let flat = ([0.0, 0.0, 0.0], [10.0, 0.0, 10.0]);
    assert_eq!(
        mismatched_axis(flat, ([0.0, -5.0e-6, 0.0], [10.0, 5.0e-6, 10.0])),
        None
    );
    assert_eq!(
        mismatched_axis(flat, ([0.0, -5.0e-5, 0.0], [10.0, 5.0e-5, 10.0])),
        Some('y')
    );
}
