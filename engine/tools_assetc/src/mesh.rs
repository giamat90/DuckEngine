//! OBJ bytes in, `dmesh` bytes out (card 8-16).
//!
//! Faces become triangles. A polygon is cut as a fan from its first corner, so it must be convex; a
//! quad is the exception (card 9-43): when the fan winds a triangle against the corner normals, or
//! against the other triangle when the corners have no normals, it is cut along its other diagonal
//! if that agrees better, so a bent or concave quad is not cut through its outside.
//! A corner that names a normal becomes a vertex shared by every face that names the same position,
//! uv and normal; a corner without one becomes a vertex of its own carrying the flat normal of its
//! triangle (counter-clockwise seen from the front; a triangle with no area gets the up normal).
//! The v of a texture coordinate is flipped (`1 - v`) because OBJ images start at the bottom and the
//! engine's at the top; a corner without a uv gets (0, 0). Indices are 16 bit when the mesh has at
//! most 65,536 vertices, else 32 bit.

use crate::obj::{self, Corner, Obj};
use crate::{ConvertError, ConvertError::NoTriangles};
use assets::dmesh::{IndexType, MAX_VERTICES_U16, Vertex, encode_into, encoded_len};
use std::collections::BTreeMap;

/// The normal of a triangle with no area.
const UP: [f32; 3] = [0.0, 1.0, 0.0];

type Key = (usize, Option<usize>, usize);

#[derive(Default)]
struct Builder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    shared: BTreeMap<Key, u32>,
}

fn at<T: Copy + Default>(list: &[T], i: usize) -> T {
    list.get(i).copied().unwrap_or_default()
}

fn sub(from: [f32; 3], to: [f32; 3]) -> [f32; 3] {
    [to[0] - from[0], to[1] - from[1], to[2] - from[2]]
}

/// The unit normal of the triangle (counter-clockwise front), or [`UP`] when it has no area.
fn flat_normal(corners: [[f32; 3]; 3]) -> [f32; 3] {
    let [first, second, third] = corners;
    let (along, across) = (sub(first, second), sub(first, third));
    let cross = [
        along[1] * across[2] - along[2] * across[1],
        along[2] * across[0] - along[0] * across[2],
        along[0] * across[1] - along[1] * across[0],
    ];
    let length = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    if length > 0.0 {
        cross.map(|c| c / length)
    } else {
        UP
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `v` scaled to length one, or the zero vector when it has no length.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length > 0.0 {
        v.map(|c| c / length)
    } else {
        [0.0; 3]
    }
}

/// The unit normal of a triangle, front counter-clockwise (zero for a triangle with no area).
fn facing(obj: &Obj, triangle: [Corner; 3]) -> [f32; 3] {
    let [first, second, third] = triangle.map(|corner| at(&obj.positions, corner.position));
    unit(cross(sub(first, second), sub(first, third)))
}

/// How well the two triangles of a cut agree: with the sum of their own corner normals when all
/// four corners have one (the worse of the two), else with each other.
fn agreement(obj: &Obj, cut: [[Corner; 3]; 2]) -> f32 {
    let has_normals = cut.iter().flatten().all(|corner| corner.normal.is_some());
    if !has_normals {
        return dot(facing(obj, cut[0]), facing(obj, cut[1]));
    }
    cut.map(|triangle| {
        let sum = triangle
            .iter()
            .filter_map(|corner| corner.normal)
            .fold([0.0; 3], |sum, i| {
                let n = at(&obj.normals, i);
                [sum[0] + n[0], sum[1] + n[1], sum[2] + n[2]]
            });
        dot(facing(obj, triangle), unit(sum))
    })
    .into_iter()
    .fold(f32::INFINITY, f32::min)
}

/// The triangles of a face: a fan from the first corner, except that a quad whose fan disagrees
/// with its normals (score below zero) takes the other diagonal when that agrees better.
fn cut(obj: &Obj, face: &[Corner]) -> Vec<[Corner; 3]> {
    if let [a, b, c, d] = *face {
        let fan = [[a, b, c], [a, c, d]];
        let other = [[a, b, d], [b, c, d]];
        let fan_score = agreement(obj, fan);
        if fan_score < 0.0 && agreement(obj, other) > fan_score {
            return other.to_vec();
        }
        return fan.to_vec();
    }
    face.windows(2)
        .skip(1)
        .map(|pair| [face[0], pair[0], pair[1]])
        .collect()
}

impl Builder {
    fn push(&mut self, vertex: Vertex) -> u32 {
        let index = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
        self.vertices.push(vertex);
        index
    }

    fn corner(&mut self, obj: &Obj, corner: Corner, flat: [f32; 3]) -> u32 {
        let uv = corner.uv.map_or([0.0, 0.0], |i| {
            let [u, v] = at(&obj.uvs, i);
            [u, 1.0 - v]
        });
        let vertex = Vertex {
            position: at(&obj.positions, corner.position),
            normal: corner.normal.map_or(flat, |i| at(&obj.normals, i)),
            uv,
        };
        let Some(normal) = corner.normal else {
            return self.push(vertex);
        };
        let key = (corner.position, corner.uv, normal);
        if let Some(&known) = self.shared.get(&key) {
            return known;
        }
        let index = self.push(vertex);
        self.shared.insert(key, index);
        index
    }

    fn triangle(&mut self, obj: &Obj, corners: [Corner; 3]) {
        let flat = flat_normal(corners.map(|corner| at(&obj.positions, corner.position)));
        for corner in corners {
            let index = self.corner(obj, corner, flat);
            self.indices.push(index);
        }
    }
}

/// Converts OBJ text to `dmesh` bytes.
///
/// # Errors
/// The source is malformed or has no faces ([`ConvertError`]), or the writer refused the result
/// (too many vertices or indices, a value that is not finite).
pub fn convert_obj(source: &[u8]) -> Result<Vec<u8>, ConvertError> {
    let obj = obj::parse(source)?;
    if obj.faces.is_empty() {
        return Err(NoTriangles);
    }
    let mut builder = Builder::default();
    for face in &obj.faces {
        for triangle in cut(&obj, face) {
            builder.triangle(&obj, triangle);
        }
    }
    let index_type = if builder.vertices.len() <= MAX_VERTICES_U16 {
        IndexType::U16
    } else {
        IndexType::U32
    };
    let len = encoded_len(builder.vertices.len(), builder.indices.len(), index_type)?;
    let mut out = vec![0u8; len];
    encode_into(&mut out, &builder.vertices, &builder.indices, index_type)?;
    Ok(out)
}

#[cfg(test)]
mod tests;
