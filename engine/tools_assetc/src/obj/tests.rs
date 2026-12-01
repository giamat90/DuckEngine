use super::*;

fn must<T, E>(r: Result<T, E>) -> T {
    r.unwrap_or_else(|_| unreachable!())
}

const TRIANGLE: &str = "\
# a triangle
o tri
v 0 0 0
v 1 0 0
v 0 1 0
vt 0 0
vt 1 0
vt 0 1
vn 0 0 1
f 1/1/1 2/2/1 3/3/1
";

#[test]
fn reads_positions_uvs_normals_and_a_face() {
    let obj = must(parse(TRIANGLE.as_bytes()));
    assert_eq!(
        obj.positions,
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    );
    assert_eq!(obj.uvs, [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    assert_eq!(obj.normals, [[0.0, 0.0, 1.0]]);
    assert_eq!(
        obj.faces,
        [vec![
            Corner {
                position: 0,
                uv: Some(0),
                normal: Some(0)
            },
            Corner {
                position: 1,
                uv: Some(1),
                normal: Some(0)
            },
            Corner {
                position: 2,
                uv: Some(2),
                normal: Some(0)
            },
        ]]
    );
}

#[test]
fn reads_the_four_corner_forms() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvn 0 0 1\nf 1 2 3\nf 1/1 2/1 3/1\nf 1//1 2//1 3//1\nf 1/1/1 2/1/1 3/1/1\n";
    let obj = must(parse(text.as_bytes()));
    let first = |face: usize| obj.faces[face][0];
    assert_eq!((first(0).uv, first(0).normal), (None, None));
    assert_eq!((first(1).uv, first(1).normal), (Some(0), None));
    assert_eq!((first(2).uv, first(2).normal), (None, Some(0)));
    assert_eq!((first(3).uv, first(3).normal), (Some(0), Some(0)));
}

#[test]
fn ignores_comments_blank_lines_and_statements_it_does_not_use() {
    let text = "# c\n\nmtllib a.mtl\ng group\ns off\nusemtl red\nv 0 0 0 1\nv 1 0 0\nv 0 1 0\nl 1 2\nf 1 2 3\r\n";
    let obj = must(parse(text.as_bytes()));
    assert_eq!(obj.positions.len(), 3);
    assert_eq!(obj.faces.len(), 1);
}

#[test]
fn negative_indices_count_back_from_the_latest() {
    let text = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
    let obj = must(parse(text.as_bytes()));
    let positions: Vec<usize> = obj.faces[0].iter().map(|c| c.position).collect();
    assert_eq!(positions, [0, 1, 2]);
}

#[test]
fn a_polygon_keeps_all_its_corners() {
    let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n";
    assert_eq!(must(parse(text.as_bytes())).faces[0].len(), 4);
}

fn line_of(text: &str) -> Result<Obj, ConvertError> {
    parse(text.as_bytes())
}

#[test]
fn a_vertex_colour_after_the_position_is_dropped() {
    // The extension of several exporters: `v x y z r g b`.
    let text = "v 1 2 3 0.5 0.25 1\nv 4 5 6 1 1 1\nv 7 8 9 0 0 0\nf 1 2 3\n";
    let obj = must(parse(text.as_bytes()));
    assert_eq!(
        obj.positions,
        [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
    );
    assert_eq!(obj.faces.len(), 1);
}

#[test]
fn a_file_may_mix_plain_and_coloured_vertices() {
    let text = "v 1 2 3\nv 4 5 6 1 1 1\nv 7 8 9 1\nf 1 2 3\n";
    let obj = must(parse(text.as_bytes()));
    assert_eq!(
        obj.positions,
        [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
    );
}

#[test]
fn reports_the_line_of_a_malformed_statement() {
    let bad = [
        ("v 0 0\n", 1),
        ("v 0 0 x\n", 1),
        ("v 0 0 0 0 0\n", 1),
        ("v 0 0 0 1 1 1 1\n", 1),
        ("v 0 0 0 1 1 x\n", 1),
        ("vt\n", 1),
        ("vt 0 0 0 0\n", 1),
        ("vn 1 2\n", 1),
        ("v 0 0 0\nf 1\n", 2),
        ("v 0 0 0\nf 1 1\n", 2),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\n\nf 1 2 x\n", 5),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/1/1/1 2 3\n", 4),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n", 4),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 4\n", 4),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf -4 1 2\n", 4),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/1 2 3\n", 4),
        ("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1//1 2 3\n", 4),
    ];
    for (text, line) in bad {
        assert_eq!(
            line_of(text).err(),
            Some(ConvertError::MeshSyntax(line)),
            "{text:?}"
        );
    }
}

#[test]
fn text_that_is_not_utf8_is_a_syntax_error_on_its_line() {
    let mut bytes = b"v 0 0 0\n".to_vec();
    bytes.extend_from_slice(&[b'v', b' ', 0xFF, 0xFE, b'\n']);
    assert_eq!(parse(&bytes).err(), Some(ConvertError::MeshSyntax(2)));
}

#[test]
fn a_comment_that_is_not_utf8_is_skipped() {
    // Latin-1 text in a comment, as an old exporter writes the name of its author.
    let mut bytes = b"# Exporteur: Ren".to_vec();
    bytes.extend_from_slice(&[0xE9, b'\n']);
    bytes.extend_from_slice(b"v 0 0 0\n  # indented \xE9 too\nv 1 0 0\n");
    let obj = must(parse(&bytes));
    assert_eq!(obj.positions.len(), 2);
}

#[test]
fn text_that_is_not_utf8_in_a_statement_is_still_refused() {
    let mut bytes = b"v 0 0 0\no Ren".to_vec();
    bytes.extend_from_slice(&[0xE9, b'\n']);
    assert_eq!(parse(&bytes).err(), Some(ConvertError::MeshSyntax(2)));
}

#[test]
fn an_empty_file_has_no_faces_and_no_error() {
    let obj = must(parse(b""));
    assert!(obj.faces.is_empty() && obj.positions.is_empty());
}

#[test]
fn a_byte_order_mark_is_skipped_and_costs_no_vertex() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(
        b"v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3
",
    );
    let obj = must(parse(&bytes));
    assert_eq!(obj.positions.len(), 3);
    assert_eq!(obj.faces.len(), 1);
}

#[test]
fn a_face_may_not_name_an_element_defined_below_it() {
    let text = "v 0 0 0
v 1 0 0
f 1 2 3
v 0 1 0
";
    assert_eq!(line_of(text).err(), Some(ConvertError::MeshSyntax(3)));
}
