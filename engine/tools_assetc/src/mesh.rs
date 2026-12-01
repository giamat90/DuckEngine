//! OBJ bytes in, `dmesh` bytes out (card 8-16).
//!
//! Faces become triangles. A polygon is cut as a fan from its first corner, so it must be convex; a
//! quad is the exception (card 9-43): when the fan winds a triangle against the corner normals, or
//! against the other triangle when the corners have no normals, it is cut along its other diagonal
//! if that agrees better, so a bent or concave quad is not cut through its outside.
//! A polygon of five corners or more whose fan is wound against it (a concave one) is cut by ear
//! clipping (card 9-42).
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

/// The summed outward area vector of a polygon (twice its area along its normal).
fn newell(points: &[[f32; 3]]) -> [f32; 3] {
    let mut sum = [0.0; 3];
    for (i, from) in points.iter().enumerate() {
        let c = cross(*from, points[(i + 1) % points.len()]);
        sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
    }
    sum
}

/// Whether no triangle of the fan from the first point is wound against the polygon.
fn fan_is_sound(points: &[[f32; 3]], normal: [f32; 3]) -> bool {
    points.windows(2).skip(1).all(|pair| {
        let area = cross(sub(points[0], pair[0]), sub(points[0], pair[1]));
        dot(area, normal) >= 0.0
    })
}

type Flat = [f32; 2];

/// Twice the signed area of the triangle `a`, `b`, `c` (positive when counter-clockwise).
fn turn(a: Flat, b: Flat, c: Flat) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// A polygon flattened along the axis its normal points along the most; `sign` is positive when
/// the flattened polygon runs counter-clockwise.
struct Flattened {
    points: Vec<Flat>,
    sign: f32,
}

fn flatten(points: &[[f32; 3]], normal: [f32; 3]) -> Flattened {
    let axis = (0..3).fold(0, |best, i| {
        if normal[i].abs() > normal[best].abs() {
            i
        } else {
            best
        }
    });
    Flattened {
        points: points
            .iter()
            .map(|p| [p[(axis + 1) % 3], p[(axis + 2) % 3]])
            .collect(),
        sign: if normal[axis] < 0.0 { -1.0 } else { 1.0 },
    }
}

impl Flattened {
    /// Whether the corner `at` of the polygon `rest` is an ear: it turns the way the polygon does
    /// and no other corner is inside the triangle it cuts off.
    fn is_ear(&self, rest: &[usize], at: usize) -> bool {
        let n = rest.len();
        let corner = |k: usize| self.points[rest[k % n]];
        let [before, here, after] = [at + n - 1, at, at + 1].map(corner);
        if self.sign * turn(before, here, after) <= 0.0 {
            return false;
        }
        let own = [(at + n - 1) % n, at, (at + 1) % n];
        !(0..n).filter(|k| !own.contains(k)).any(|k| {
            let point = corner(k);
            [
                turn(before, here, point),
                turn(here, after, point),
                turn(after, before, point),
            ]
            .iter()
            .all(|side| self.sign * side > 0.0)
        })
    }
}

/// The triangles of a polygon of at least five corners by ear clipping, or `None` when no ear is
/// found (a polygon that crosses itself).
fn ear_clip(obj: &Obj, face: &[Corner]) -> Option<Vec<[Corner; 3]>> {
    let points: Vec<[f32; 3]> = face
        .iter()
        .map(|corner| at(&obj.positions, corner.position))
        .collect();
    let flat = flatten(&points, newell(&points));
    let mut rest: Vec<usize> = (0..face.len()).collect();
    let mut out = Vec::with_capacity(face.len() - 2);
    while rest.len() > 3 {
        let ear = (0..rest.len()).find(|&k| flat.is_ear(&rest, k))?;
        let n = rest.len();
        out.push([
            face[rest[(ear + n - 1) % n]],
            face[rest[ear]],
            face[rest[(ear + 1) % n]],
        ]);
        rest.remove(ear);
    }
    out.push([face[rest[0]], face[rest[1]], face[rest[2]]]);
    Some(out)
}

/// The triangles of a face: a fan from the first corner, except that a quad whose fan disagrees
/// with its normals (score below zero) takes the other diagonal when that agrees better, and a
/// polygon of five corners or more whose fan is wound against the polygon is ear-clipped.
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
    let fan: Vec<[Corner; 3]> = face
        .windows(2)
        .skip(1)
        .map(|pair| [face[0], pair[0], pair[1]])
        .collect();
    if face.len() > 4 {
        let points: Vec<[f32; 3]> = face
            .iter()
            .map(|corner| at(&obj.positions, corner.position))
            .collect();
        if !fan_is_sound(&points, newell(&points)) {
            return ear_clip(obj, face).unwrap_or(fan);
        }
    }
    fan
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
