//! Mesh to physics hull points (card 9-44).
//!
//! The physics hull keeps at most [`MAX_CORNERS`] corners and takes at most 64 points, so a model
//! is reduced before it reaches it: the exact convex hull of the points that a face uses
//! (own code, no dependency), and when that has more corners than the limit, the inner greedy
//! selection of card 9-15: start from the extreme corners and add, one at a time, the corner that
//! adds the most volume. The result lies inside the model, so a body is a little smaller than its
//! picture; the volume it loses is reported in the first line of the output. Points within a
//! hundred-thousandth of the model's size of a face of the hull are not corners.
//!
//! The output is text: a `#` report line and one `v x y z` line per corner.

use crate::ConvertError;
use crate::obj;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The most corners the physics hull keeps (`MAX_HULL_VERTICES` of the physics crate).
pub const MAX_CORNERS: usize = 32;

/// A point or a vector.
type Vec3 = [f64; 3];

/// A point within this fraction of the model's size of a face is not a corner.
const REACH: f64 = 1.0e-5;

/// The axis extremes that seed the greedy selection: two per axis.
const SEED_MAX: usize = 6;

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

/// A triangle of the hull, wound counter-clockwise seen from outside, with its plane.
#[derive(Clone, Copy)]
struct Face {
    corners: [usize; 3],
    normal: Vec3,
    offset: f64,
}

impl Face {
    /// The face through three points, wound to look away from `inside`; `None` with no area.
    fn through(points: &[Vec3], [a, b, c]: [usize; 3], inside: Vec3) -> Option<Self> {
        let normal = cross(sub(points[b], points[a]), sub(points[c], points[a]));
        let corners = if dot(normal, sub(inside, points[a])) > 0.0 {
            [a, c, b]
        } else {
            [a, b, c]
        };
        Self::wound(points, corners, inside)
    }

    /// The face on three corners in this order, its plane facing away from `inside`; `None` with
    /// no area. The order is kept even when the three points are so close to a line that the
    /// winding disagrees with the side, which a sliver of a flat surface can do: the surface stays
    /// closed and the sliver has almost no volume.
    fn wound(points: &[Vec3], [a, b, c]: [usize; 3], inside: Vec3) -> Option<Self> {
        let normal = cross(sub(points[b], points[a]), sub(points[c], points[a]));
        let size = length(normal);
        if size <= 0.0 {
            return None;
        }
        let normal = normal.map(|n| n / size);
        let flip = if dot(normal, sub(inside, points[a])) > 0.0 {
            -1.0
        } else {
            1.0
        };
        let normal = normal.map(|n| n * flip);
        Some(Self {
            corners: [a, b, c],
            normal,
            offset: dot(normal, points[a]),
        })
    }

    /// How far `p` is above the plane (positive: outside).
    fn above(&self, p: Vec3) -> f64 {
        dot(self.normal, p) - self.offset
    }

    fn edges(&self) -> [(usize, usize); 3] {
        let [a, b, c] = self.corners;
        [(a, b), (b, c), (c, a)]
    }
}

/// A convex solid: its corners and its volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// The corners, in the order of the input points.
    pub corners: Vec<[f64; 3]>,
    /// The volume.
    pub volume: f64,
}

fn extent(points: &[Vec3]) -> f64 {
    (0..3)
        .map(|axis| {
            let low = points.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
            let high = points
                .iter()
                .map(|p| p[axis])
                .fold(f64::NEG_INFINITY, f64::max);
            high - low
        })
        .fold(0.0, f64::max)
}

/// The index of the point with the largest `score`, the first one when several tie.
fn farthest(points: &[Vec3], score: impl Fn(Vec3) -> f64) -> usize {
    let mut best = 0;
    for (i, &p) in points.iter().enumerate() {
        if score(p) > score(points[best]) {
            best = i;
        }
    }
    best
}

/// Four points that span a volume larger than `eps` can resolve, `None` when there are none.
fn tetrahedron(points: &[Vec3], eps: f64) -> Option<[usize; 4]> {
    if points.len() < 4 {
        return None;
    }
    let a = farthest(points, |p| -p[0]);
    let b = farthest(points, |p| length(sub(p, points[a])));
    let axis = sub(points[b], points[a]);
    if length(axis) <= eps {
        return None;
    }
    let off_line = |p: Vec3| length(cross(sub(p, points[a]), axis)) / length(axis);
    let c = farthest(points, off_line);
    if off_line(points[c]) <= eps {
        return None;
    }
    let normal = cross(axis, sub(points[c], points[a]));
    let off_plane = |p: Vec3| dot(normal, sub(p, points[a])).abs() / length(normal);
    let d = farthest(points, off_plane);
    (off_plane(points[d]) > eps).then_some([a, b, c, d])
}

/// The directed edges of the faces for which `keep` is true, each with the face that holds it.
fn edge_owners(faces: &[Face], keep: impl Fn(usize) -> bool) -> BTreeMap<(usize, usize), usize> {
    faces
        .iter()
        .enumerate()
        .filter(|&(at, _)| keep(at))
        .flat_map(|(at, f)| f.edges().map(move |edge| (edge, at)))
        .collect()
}

/// The part of `seen` that is connected to the face that sits highest above the new point, with
/// the holes filled: a face that is not seen but has a seen face across every edge is taken too.
/// Without this a point that sees two separate patches (possible when the surface is flat to
/// within the reach) would pinch the surface. Only the seen faces and what touches them are
/// looked at, so a new point costs a pass over the faces, not an index of all their edges.
fn visible_region(faces: &[Face], seen: &[bool], top: usize, vertices: usize) -> Vec<bool> {
    let across_seen = edge_owners(faces, |at| seen[at]);
    let mut region = vec![false; faces.len()];
    let mut open = vec![top];
    while let Some(at) = open.pop() {
        if region[at] {
            continue;
        }
        region[at] = true;
        let neighbours = faces[at].edges().map(|(a, b)| across_seen.get(&(b, a)));
        open.extend(neighbours.into_iter().flatten().copied());
    }
    let mut edges = edge_owners(faces, |at| region[at]);
    while fill_holes(faces, &mut region, &mut edges, vertices) || fill_pinches(faces, &mut region) {
        edges = edge_owners(faces, |at| region[at]);
    }
    region
}

/// Takes in every face that is not in `region` but has a face of it across each of its edges
/// (`edges` holds the directed edges of the region). Whether it took any.
fn fill_holes(
    faces: &[Face],
    region: &mut [bool],
    edges: &mut BTreeMap<(usize, usize), usize>,
    vertices: usize,
) -> bool {
    let mut touched = vec![false; vertices];
    for (&(a, b), _) in edges.iter() {
        touched[a] = true;
        touched[b] = true;
    }
    let mut changed = false;
    for (at, face) in faces.iter().enumerate() {
        let enclosed = face.corners.iter().all(|&c| touched[c])
            && face
                .edges()
                .iter()
                .all(|&(a, b)| edges.contains_key(&(b, a)));
        if !region[at] && enclosed {
            region[at] = true;
            changed = true;
            edges.extend(face.edges().map(|edge| (edge, at)));
        }
    }
    changed
}

/// The edges of `region` whose other side is not in it, in the order of the faces.
fn rim(faces: &[Face], region: &[bool]) -> Vec<(usize, usize)> {
    let edges: Vec<(usize, usize)> = faces
        .iter()
        .zip(region)
        .filter(|&(_, &inside)| inside)
        .flat_map(|(f, _)| f.edges())
        .collect();
    let all: BTreeSet<(usize, usize)> = edges.iter().copied().collect();
    edges
        .into_iter()
        .filter(|&(a, b)| !all.contains(&(b, a)))
        .collect()
}

/// A vertex that starts two edges of the rim touches the region twice (the region is pinched
/// there, and the cone from the new point would use it twice): takes in all the faces around
/// such a vertex. Whether it took any.
fn fill_pinches(faces: &[Face], region: &mut [bool]) -> bool {
    let starts: Vec<usize> = rim(faces, region).iter().map(|&(a, _)| a).collect();
    let pinched: Vec<usize> = starts
        .iter()
        .copied()
        .filter(|v| starts.iter().filter(|w| *w == v).count() > 1)
        .collect();
    if pinched.is_empty() {
        return false;
    }
    let mut changed = false;
    for (at, face) in faces.iter().enumerate() {
        if !region[at] && face.corners.iter().any(|c| pinched.contains(c)) {
            region[at] = true;
            changed = true;
        }
    }
    changed
}

/// The seen face that the point is farthest above.
fn farthest_face(faces: &[Face], seen: &[bool], point: Vec3) -> Option<usize> {
    let mut top: Option<usize> = None;
    for (at, _) in seen.iter().enumerate().filter(|&(_, &s)| s) {
        if top.is_none_or(|t| faces[at].above(point) > faces[t].above(point)) {
            top = Some(at);
        }
    }
    top
}

/// The volume of the pyramids from `inside` to the faces of `region`.
fn region_volume(points: &[Vec3], faces: &[Face], region: &[bool], inside: Vec3) -> f64 {
    let taken: Vec<Face> = faces
        .iter()
        .zip(region)
        .filter(|&(_, &in_region)| in_region)
        .map(|(f, _)| *f)
        .collect();
    volume_of_faces(points, &taken, inside)
}

/// A layer of the reach's thickness over the model's largest side squared: a volume that a point
/// within the reach may seem to take away (`eps` is the reach times the size).
fn slack(eps: f64) -> f64 {
    let size = eps / REACH;
    eps * size * size
}

/// Adds point `i` to the hull: the faces it sees are replaced by a cone from it to their rim.
/// A point that no face sees, whose cone would have a flat face, or whose cone would hold less
/// volume than the faces it replaces (the filled region of a point that is only just outside, in a
/// surface that scatters by more than the reach, can swallow a corner), changes nothing.
fn add_point(points: &[Vec3], faces: &mut Vec<Face>, i: usize, inside: Vec3, eps: f64) {
    let seen: Vec<bool> = faces.iter().map(|f| f.above(points[i]) > eps).collect();
    let Some(top) = farthest_face(faces, &seen, points[i]) else {
        return;
    };
    let seen = visible_region(faces, &seen, top, points.len());
    let cone: Option<Vec<Face>> = rim(faces, &seen)
        .into_iter()
        .map(|(a, b)| Face::wound(points, [a, b, i], inside))
        .collect();
    let Some(cone) = cone else {
        return;
    };
    if volume_of_faces(points, &cone, inside)
        < region_volume(points, faces, &seen, inside) - slack(eps)
    {
        return;
    }
    let mut keep = seen.iter().map(|s| !s);
    faces.retain(|_| keep.next().unwrap_or(true));
    faces.extend(cone);
}

/// Whether two faces lie in one plane: each has all its corners within `eps` of the other's plane.
fn coplanar(points: &[Vec3], one: &Face, other: &Face, eps: f64) -> bool {
    let near = |face: &Face, by: &Face| {
        face.corners
            .iter()
            .all(|&k| by.above(points[k]).abs() <= eps)
    };
    near(one, other) && near(other, one)
}

/// How many different planes the given faces lie on.
fn planes_of(points: &[Vec3], around: &[&Face], eps: f64) -> usize {
    let mut planes: Vec<&Face> = Vec::new();
    for &face in around {
        if !planes.iter().any(|seen| coplanar(points, seen, face, eps)) {
            planes.push(face);
        }
    }
    planes.len()
}

/// Whether `vertex` lies inside the hull of the corners that share a face with it, to within the
/// reach (the middle of a straight edge, or a bump of a millionth that rounding of the file made):
/// then it is no corner. Only the faces around it are looked at.
fn enclosed_by_neighbours(points: &[Vec3], vertex: usize, around: &[&Face], eps: f64) -> bool {
    let mut ring: Vec<usize> = around
        .iter()
        .flat_map(|f| f.corners)
        .filter(|&k| k != vertex)
        .collect();
    ring.sort_unstable();
    ring.dedup();
    let ring_points: Vec<Vec3> = ring.iter().map(|&k| points[k]).collect();
    let with_vertex: Vec<Vec3> = ring_points
        .iter()
        .copied()
        .chain([points[vertex]])
        .collect();
    volume_of(&with_vertex, eps) - volume_of(&ring_points, eps) <= slack(eps) / 100.0
}

/// The corners of the solid: the vertices of the faces that lie on at least three different
/// planes. A vertex on one plane, or on the edge between two, is only a point of the surface that
/// the triangulation happens to use (it was outside the hull when it was added).
fn real_corners(points: &[Vec3], faces: &[Face], eps: f64) -> Vec<usize> {
    let mut around: BTreeMap<usize, Vec<&Face>> = BTreeMap::new();
    for face in faces {
        for corner in face.corners {
            around.entry(corner).or_default().push(face);
        }
    }
    around
        .into_iter()
        .filter(|(_, faces_here)| planes_of(points, faces_here, eps) >= 3)
        .filter(|&(vertex, ref faces_here)| {
            !enclosed_by_neighbours(points, vertex, faces_here, eps)
        })
        .map(|(vertex, _)| vertex)
        .collect()
}

/// The convex hull of the points; `None` when they have no volume that `eps` can resolve.
#[must_use]
pub fn convex_hull(points: &[[f64; 3]], eps: f64) -> Option<Solid> {
    let (faces, inside) = surface(points, eps)?;
    let used = real_corners(points, &faces, eps);
    Some(Solid {
        corners: used.into_iter().map(|k| points[k]).collect(),
        volume: volume_of_faces(points, &faces, inside),
    })
}

/// The volume inside the faces, as the sum of the pyramids from `inside` to each.
fn volume_of_faces(points: &[Vec3], faces: &[Face], inside: Vec3) -> f64 {
    faces
        .iter()
        .map(|f| {
            let [p, q, r] = f.corners.map(|k| sub(points[k], inside));
            dot(p, cross(q, r)) / 6.0
        })
        .sum()
}

/// The triangles of the hull surface and a point inside it.
fn surface(points: &[Vec3], eps: f64) -> Option<(Vec<Face>, Vec3)> {
    let seed = tetrahedron(points, eps)?;
    let inside = seed.map(|i| points[i]).iter().fold([0.0; 3], |sum, p| {
        [
            sum[0] + p[0] / 4.0,
            sum[1] + p[1] / 4.0,
            sum[2] + p[2] / 4.0,
        ]
    });
    let mut faces: Vec<Face> = [[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]]
        .into_iter()
        .filter_map(|side| Face::through(points, side.map(|k| seed[k]), inside))
        .collect();
    for i in (0..points.len()).filter(|i| !seed.contains(i)) {
        add_point(points, &mut faces, i, inside, eps);
    }
    Some((faces, inside))
}

/// The volume of the hull of the points, 0 when they have none.
fn volume_of(points: &[Vec3], eps: f64) -> f64 {
    surface(points, eps).map_or(0.0, |(faces, inside)| {
        volume_of_faces(points, &faces, inside)
    })
}

/// Corners to start the selection from: the extremes of each axis (they may lie flat; the first
/// corner that adds volume then comes from the selection itself).
fn seed(corners: &[Vec3]) -> Vec<usize> {
    let mut chosen: Vec<usize> = Vec::with_capacity(SEED_MAX);
    let directions = (0..3).flat_map(|axis| [(axis, -1.0), (axis, 1.0)]);
    for (axis, sign) in directions {
        push_new(&mut chosen, farthest(corners, |p| sign * p[axis]));
    }
    chosen
}

fn push_new(list: &mut Vec<usize>, i: usize) {
    if !list.contains(&i) {
        list.push(i);
    }
}

/// The corner of `corners` outside `chosen` that adds the most volume to them (the first when
/// several tie).
fn best_addition(corners: &[Vec3], chosen: &[usize], eps: f64) -> Option<usize> {
    let mut picked: Vec<Vec3> = chosen.iter().map(|&k| corners[k]).collect();
    let mut best: Option<(usize, f64)> = None;
    for i in (0..corners.len()).filter(|i| !chosen.contains(i)) {
        picked.push(corners[i]);
        let volume = volume_of(&picked, eps);
        picked.pop();
        if best.is_none_or(|(_, top)| volume > top) {
            best = Some((i, volume));
        }
    }
    best.map(|(i, _)| i)
}

/// Greedy selection of `limit` corners of `exact`: each step adds the corner that gains the most
/// volume.
fn greedy(exact: &Solid, limit: usize, eps: f64) -> Option<Solid> {
    let corners = &exact.corners;
    let mut chosen = seed(corners);
    while chosen.len() < limit.min(corners.len()) {
        chosen.push(best_addition(corners, &chosen, eps)?);
    }
    let picked: Vec<Vec3> = chosen.iter().map(|&k| corners[k]).collect();
    convex_hull(&picked, eps)
}

/// What the reduction made.
#[derive(Clone, Debug, PartialEq)]
pub struct Reduction {
    /// The corners kept.
    pub corners: Vec<[f32; 3]>,
    /// The corners of the exact hull.
    pub exact_corners: usize,
    /// Volume of the kept hull over volume of the exact hull (1 when nothing was dropped).
    pub volume_ratio: f64,
}

/// The input point that `corner` is a widened copy of.
fn original(points: &[[f32; 3]], corner: Vec3) -> Option<[f32; 3]> {
    let bits = corner.map(f64::to_bits);
    points
        .iter()
        .copied()
        .find(|p| p.map(|x| f64::from(x).to_bits()) == bits)
}

/// Reduces points to a hull of at most `limit` corners (at least [`SEED_MAX`]); `None` when they
/// have no volume.
#[must_use]
pub fn reduce(input: &[[f32; 3]], limit: usize) -> Option<Reduction> {
    let points: Vec<Vec3> = input.iter().map(|p| p.map(f64::from)).collect();
    let eps = REACH * extent(&points);
    let exact = convex_hull(&points, eps)?;
    let exact_corners = exact.corners.len();
    let kept = if exact_corners <= limit {
        exact.clone()
    } else {
        greedy(&exact, limit.max(SEED_MAX), eps)?
    };
    Some(Reduction {
        corners: kept
            .corners
            .iter()
            .map(|&c| original(input, c))
            .collect::<Option<_>>()?,
        exact_corners,
        volume_ratio: kept.volume / exact.volume,
    })
}

/// The distinct points that a face of the file uses, in a fixed order (by their bits).
fn used_points(source: &[u8]) -> Result<Vec<[f32; 3]>, ConvertError> {
    let file = obj::parse(source)?;
    let mut used: Vec<[f32; 3]> = file
        .faces
        .iter()
        .flatten()
        .filter_map(|c| file.positions.get(c.position))
        .map(|p| p.map(|x| x + 0.0))
        .collect();
    if used.is_empty() {
        return Err(ConvertError::NoTriangles);
    }
    if used.iter().flatten().any(|x| !x.is_finite()) {
        return Err(ConvertError::NotFinite);
    }
    used.sort_by(|a, b| a.map(f32::to_bits).cmp(&b.map(f32::to_bits)));
    used.dedup();
    Ok(used)
}

/// OBJ bytes in, hull points as text out: a `#` report line, then one `v x y z` per corner.
///
/// # Errors
/// [`ConvertError::MeshSyntax`] for a malformed OBJ, [`ConvertError::NoTriangles`] when no face
/// names a point, [`ConvertError::NoVolume`] when the points of the faces lie flat.
pub fn convert_obj_hull(source: &[u8]) -> Result<Vec<u8>, ConvertError> {
    let points = used_points(source)?;
    let reduction = reduce(&points, MAX_CORNERS).ok_or(ConvertError::NoVolume)?;
    let mut text = String::new();
    let _ = writeln!(
        text,
        "# assetc hull: {} points, exact hull {} corners, {} kept, volume ratio {:.4}",
        points.len(),
        reduction.exact_corners,
        reduction.corners.len(),
        reduction.volume_ratio
    );
    for [x, y, z] in &reduction.corners {
        let _ = writeln!(text, "v {x} {y} {z}");
    }
    Ok(text.into_bytes())
}

#[cfg(test)]
mod tests;
