//! Reader for the subset of Wavefront OBJ that `dmesh` needs: positions (`v`, with an optional `w` or
//! vertex colour that is dropped), texture coordinates
//! (`vt`), normals (`vn`) and faces (`f`) with corners of the forms `v`, `v/vt`, `v//vn` and
//! `v/vt/vn`, indices counted from 1 or, when negative, back from the latest element. Everything
//! else (`o`, `g`, `s`, `usemtl`, `mtllib`, `l`, comments) is skipped. A face may name only elements
//! defined above it, and every line that is not a comment must be UTF-8 text (a leading byte order
//! mark is skipped; a comment may hold any bytes). Polygons are kept whole;
//! `crate::mesh` cuts them into triangles.

use crate::ConvertError;
use core::str::SplitWhitespace;

/// The UTF-8 byte order mark.
const BYTE_ORDER_MARK: &[u8] = &[0xEF, 0xBB, 0xBF];

/// One corner of a face, as zero-based indices into the lists of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    /// Index of the position.
    pub position: usize,
    /// Index of the texture coordinate, if the corner names one.
    pub uv: Option<usize>,
    /// Index of the normal, if the corner names one.
    pub normal: Option<usize>,
}

/// What the file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obj {
    /// The `v` statements (a fourth coordinate or a vertex colour is dropped).
    pub positions: Vec<[f32; 3]>,
    /// The `vt` statements (a third coordinate is dropped, a missing second is 0).
    pub uvs: Vec<[f32; 2]>,
    /// The `vn` statements.
    pub normals: Vec<[f32; 3]>,
    /// The faces, three corners or more each.
    pub faces: Vec<Vec<Corner>>,
}

/// The most numbers a `v` statement may carry: `x y z r g b`, the colour extension of several
/// exporters.
const VERTEX_COLOUR_WORDS: usize = 6;

/// The numbers after a statement keyword, at least `least` and at most `most` of them.
fn numbers(words: SplitWhitespace<'_>, least: usize, most: usize) -> Option<Vec<f32>> {
    let list: Vec<f32> = words.map(str::parse).collect::<Result<_, _>>().ok()?;
    (least..=most).contains(&list.len()).then_some(list)
}

/// Resolves a 1-based or negative OBJ index against a list of `len` elements.
fn resolve(text: &str, len: usize) -> Option<usize> {
    let number: i64 = text.parse().ok()?;
    let len = i64::try_from(len).ok()?;
    let zero_based = match number {
        1.. => number - 1,
        0 => return None,
        _ => len + number,
    };
    if (0..len).contains(&zero_based) {
        usize::try_from(zero_based).ok()
    } else {
        None
    }
}

/// An optional part of a corner: absent or empty gives `None`, a bad one gives `Err`.
fn part(text: Option<&str>, len: usize) -> Result<Option<usize>, ()> {
    match text {
        None | Some("") => Ok(None),
        Some(t) => resolve(t, len).map(Some).ok_or(()),
    }
}

fn corner(obj: &Obj, word: &str) -> Option<Corner> {
    let mut parts = word.split('/');
    let position = resolve(parts.next()?, obj.positions.len())?;
    let uv = part(parts.next(), obj.uvs.len()).ok()?;
    let normal = part(parts.next(), obj.normals.len()).ok()?;
    parts.next().is_none().then_some(Corner {
        position,
        uv,
        normal,
    })
}

fn face(obj: &Obj, words: SplitWhitespace<'_>) -> Option<Vec<Corner>> {
    let corners: Vec<Corner> = words.map(|w| corner(obj, w)).collect::<Option<_>>()?;
    (corners.len() >= 3).then_some(corners)
}

/// Applies one statement; `None` when it is malformed.
fn statement(obj: &mut Obj, text: &str) -> Option<()> {
    let mut words = text.split_whitespace();
    match words.next()? {
        "v" => {
            let n = numbers(words, 3, VERTEX_COLOUR_WORDS)?;
            // Three numbers are a position, four add `w`, six add a colour; five fit none.
            (n.len() != 5).then_some(())?;
            obj.positions.push([n[0], n[1], n[2]]);
        }
        "vt" => {
            let n = numbers(words, 1, 3)?;
            obj.uvs.push([n[0], n.get(1).copied().unwrap_or(0.0)]);
        }
        "vn" => {
            let n = numbers(words, 3, 3)?;
            obj.normals.push([n[0], n[1], n[2]]);
        }
        "f" => {
            let corners = face(obj, words)?;
            obj.faces.push(corners);
        }
        _ => {}
    }
    Some(())
}

/// Reads an OBJ file.
///
/// # Errors
/// [`ConvertError::MeshSyntax`] with the 1-based line of the first malformed statement, a line
/// that is not UTF-8 text, or an index that names nothing.
pub fn parse(source: &[u8]) -> Result<Obj, ConvertError> {
    let mut obj = Obj::default();
    // A byte order mark that some Windows exporters write is not part of the first statement.
    let source = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    for (n, raw) in source.split(|&b| b == b'\n').enumerate() {
        let line = n + 1;
        // A comment is skipped as bytes: an old exporter may write its text in Latin-1 (card 9-42).
        if raw.trim_ascii_start().starts_with(b"#") {
            continue;
        }
        let text = core::str::from_utf8(raw).map_err(|_| ConvertError::MeshSyntax(line))?;
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        statement(&mut obj, text).ok_or(ConvertError::MeshSyntax(line))?;
    }
    Ok(obj)
}

#[cfg(test)]
mod tests;
