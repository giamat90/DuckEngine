use super::*;

/// The character as the lines of a drawing, `#` and `.`.
fn drawing(c: char) -> Vec<String> {
    rows(c)
        .map(|rows| rows.iter().map(|r| (*r).to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn every_character_of_the_font_has_seven_rows_of_five_cells() {
    for c in CHARACTERS.chars() {
        let rows = rows(c);
        assert!(rows.is_some(), "{c}");
        for row in rows.unwrap_or_default() {
            assert_eq!(row.chars().count(), COLUMNS, "{c}: {row}");
            assert!(row.chars().all(|cell| cell == '#' || cell == '.'), "{c}");
        }
        assert!(
            rows.unwrap_or_default().iter().any(|r| r.contains('#')),
            "{c} is not blank"
        );
    }
}

#[test]
fn no_two_characters_look_alike() {
    let all: Vec<(char, Vec<String>)> = CHARACTERS.chars().map(|c| (c, drawing(c))).collect();
    for (n, (a, shape)) in all.iter().enumerate() {
        for (b, other) in &all[n + 1..] {
            assert_ne!(shape, other, "{a} and {b}");
        }
    }
}

#[test]
fn some_characters_read_as_they_should() {
    assert_eq!(
        drawing('1'),
        [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."
        ]
    );
    assert_eq!(drawing('H')[3], "#####");
    assert_eq!(drawing('T')[0], "#####");
    assert!(drawing('T')[1..].iter().all(|r| r == "..#.."));
    assert_eq!(
        drawing('/')[0],
        "....#",
        "a slash leans to the right: high on the right"
    );
    assert_eq!(drawing('/')[6], "#....");
}

#[test]
fn a_space_and_a_character_outside_the_font_have_no_shape() {
    assert!(rows(' ').is_none());
    assert!(rows('a').is_none());
    assert!(index_of(' ').is_none());
    assert!(glyph_mesh('?').is_none());
}

#[test]
fn the_index_of_a_character_is_the_place_of_its_mesh() {
    let meshes = meshes();
    assert_eq!(meshes.len(), CHARACTERS.chars().count());
    for c in CHARACTERS.chars() {
        let at = index_of(c).map(|i| i as usize);
        assert_eq!(
            at.and_then(|i| meshes.get(i)),
            glyph_mesh(c).as_ref(),
            "{c}"
        );
    }
}

#[test]
fn a_mesh_has_a_square_of_two_triangles_for_each_lit_cell() {
    for c in CHARACTERS.chars() {
        let lit = drawing(c)
            .iter()
            .map(|r| r.matches('#').count())
            .sum::<usize>();
        let mesh = glyph_mesh(c).unwrap_or_default();
        assert_eq!(mesh.vertices.len(), lit * 4, "{c}");
        assert_eq!(mesh.indices.len(), lit * 6, "{c}");
        assert!(
            mesh.indices
                .iter()
                .all(|i| usize::from(*i) < mesh.vertices.len())
        );
    }
}

#[test]
fn the_top_row_is_at_the_top_and_the_left_column_at_the_left() {
    // F: the top row is full, so the highest vertices reach y = 7 and x spans 0 to 5; the stem
    // is on the left, so below the middle bar only x = 0 to 1 is lit.
    let mesh = glyph_mesh('F').unwrap_or_default();
    let ys: Vec<f32> = mesh.vertices.iter().map(|v| v.position[1]).collect();
    let xs: Vec<f32> = mesh.vertices.iter().map(|v| v.position[0]).collect();
    assert!((ys.iter().copied().fold(f32::MIN, f32::max) - 7.0).abs() < 1e-6);
    assert!((ys.iter().copied().fold(f32::MAX, f32::min)).abs() < 1e-6);
    assert!((xs.iter().copied().fold(f32::MAX, f32::min)).abs() < 1e-6);
    assert!((xs.iter().copied().fold(f32::MIN, f32::max) - 5.0).abs() < 1e-6);
    let low_right = mesh
        .vertices
        .iter()
        .filter(|v| v.position[1] < 3.0 && v.position[0] > 1.0)
        .count();
    assert_eq!(low_right, 0, "below the bar of an F there is only the stem");
}

#[test]
fn every_vertex_faces_the_camera_and_samples_the_white_texel() {
    for c in ['0', 'S', 'W'] {
        for v in glyph_mesh(c).unwrap_or_default().vertices {
            assert_eq!(
                v.normal.map(f32::to_bits),
                [0.0, 0.0, 1.0].map(f32::to_bits)
            );
            assert_eq!(v.uv.map(f32::to_bits), TEXEL.map(f32::to_bits));
            assert!(v.position[2].abs() < f32::EPSILON);
        }
    }
}
