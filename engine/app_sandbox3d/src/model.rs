//! A model from a file, ready to drop (card 9-47): the mesh of a `dmesh` and the physics hull of a
//! `.hull` file (written by `assetc`, card 9-44), made to coincide.
//!
//! A hull lives in its own principal frame with the centre of mass at the origin, so a body made
//! from it is placed by its centre of mass, not by the origin of the modelling tool. The mesh is
//! therefore baked into that frame once, here: each position goes through the turn and the shift
//! that [`Hull::new`] reports, each normal through the turn. Drawn with the body's own pose, the
//! mesh then lies exactly over the hull.

use crate::mesh::MeshData;
use assets::dmesh::{DmeshError, IndexType, Mesh};
use base::math::Vec3;
use core::fmt;
use physics::d3::{Hull, PhysicsError};
use render::mesh::MeshVertex;

/// A model: the mesh baked into the frame of its hull, and the hull.
#[derive(Clone, Debug)]
pub struct Model {
    /// The mesh, in the principal frame of the hull, with 16-bit indices.
    pub mesh: MeshData,
    /// The hull.
    pub hull: Hull,
}

/// Why a model was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelError {
    /// The `dmesh` file is not valid.
    Mesh(DmeshError),
    /// The mesh has 32-bit indices (more than 65,536 vertices), which the sample does not draw.
    WideIndices,
    /// A line of the hull file, 1-based, is not a comment and not `v x y z`.
    HullSyntax(usize),
    /// The points of the hull file do not make a hull.
    Hull(PhysicsError),
    /// A corner of the hull is farther from the centre of mass than [`MAX_RADIUS`] (a model in
    /// the wrong unit would sink into the floor and the walls).
    TooBig,
    /// The hull file does not describe the model of the mesh: on this axis (`x`, `y` or `z`) its
    /// points leave the box of the mesh by more than [`MAX_OUTSIDE`] of the box, or cover less
    /// than [`MIN_COVER`] of it (card 9-56).
    Mismatch(char),
}

/// The farthest a corner of the hull may be from the centre of mass, in metres: the box is 12 m
/// wide and the model is dropped from 6 m.
pub const MAX_RADIUS: f32 = 4.0;

/// The most the points of the hull file may leave the box of the mesh by, on each axis, as a share
/// of the extent of the box (card 9-56). The corners of a hull written by `assetc` are vertices of
/// the mesh, so a real pair is never outside (the 159 pairs of the two packs: not at all).
pub const MAX_OUTSIDE: f32 = 0.01;

/// The least share of the extent of the mesh that the hull must cover on each axis (card 9-56).
/// A real pair covers 99.9 % or more; a hand-made hull that is much smaller than its mesh is
/// refused rather than drawn away from it.
pub const MIN_COVER: f32 = 0.5;

/// An extent or an overshoot this small, in metres, is no difference: a flat mesh has no extent on
/// one axis. A hull cannot be flat itself, so a flat mesh with a hull that has thickness is
/// refused on that axis.
const FLAT: f32 = 1.0e-5;

/// The axis letters, in the order of the coordinates.
const AXES: [char; 3] = ['x', 'y', 'z'];

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mesh(e) => write!(f, "dmesh: {e}"),
            Self::WideIndices => {
                f.write_str("the mesh has 32-bit indices, which this sample does not draw")
            }
            Self::HullSyntax(line) => {
                write!(f, "hull file, line {line}: expected `v x y z` or a comment")
            }
            Self::TooBig => write!(
                f,
                "the model reaches more than {MAX_RADIUS} m from its centre; the sandbox works in metres"
            ),
            Self::Hull(e) => write!(f, "hull file: the points make no hull ({e:?})"),
            Self::Mismatch(axis) => write!(
                f,
                "the hull file does not belong to the mesh: on the {axis} axis its points leave the box of the mesh or cover less than half of it"
            ),
        }
    }
}

impl std::error::Error for ModelError {}

/// The points of a hull file: one `v x y z` per line; blank lines and lines starting with `#`
/// are skipped.
fn parse_points(text: &str) -> Result<Vec<Vec3>, ModelError> {
    let mut points = Vec::new();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        let numbers: Option<Vec<f32>> = (words.next() == Some("v"))
            .then(|| words.map(|w| w.parse().ok()).collect())
            .flatten();
        match numbers.as_deref() {
            Some(&[x, y, z]) => points.push(Vec3::new(x, y, z)),
            _ => return Err(ModelError::HullSyntax(n + 1)),
        }
    }
    Ok(points)
}

/// The lowest and the highest coordinate of `points` on each axis; `None` for no point.
fn extremes(points: impl Iterator<Item = [f32; 3]>) -> Option<([f32; 3], [f32; 3])> {
    points.fold(None, |found, p| {
        let (low, high) = found.unwrap_or((p, p));
        Some((
            [low[0].min(p[0]), low[1].min(p[1]), low[2].min(p[2])],
            [high[0].max(p[0]), high[1].max(p[1]), high[2].max(p[2])],
        ))
    })
}

/// The first axis on which the box of the hull is not the box of the mesh (card 9-56).
fn mismatched_axis(mesh: ([f32; 3], [f32; 3]), hull: ([f32; 3], [f32; 3])) -> Option<char> {
    (0..3)
        .find(|&a| {
            let extent = mesh.1[a] - mesh.0[a];
            let outside = (mesh.0[a] - hull.0[a]).max(hull.1[a] - mesh.1[a]).max(0.0);
            let covered = hull.1[a] - hull.0[a];
            outside > MAX_OUTSIDE * extent + FLAT || covered < MIN_COVER * extent
        })
        .map(|a| AXES[a])
}

/// A position or a normal of the file as a vector.
fn vec3(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

impl Model {
    /// Reads a model from the bytes of a `dmesh` and the text of a hull file.
    ///
    /// # Errors
    /// [`ModelError`] for a file that is not valid, a mesh with 32-bit indices, or points that
    /// make no hull.
    pub fn load(dmesh: &[u8], hull_text: &str) -> Result<Self, ModelError> {
        let file = Mesh::parse(dmesh).map_err(ModelError::Mesh)?;
        if file.index_type() != IndexType::U16 {
            return Err(ModelError::WideIndices);
        }
        let points = parse_points(hull_text)?;
        let hull = Hull::new(&points).map_err(ModelError::Hull)?;
        if hull.vertices().iter().any(|c| c.length() > MAX_RADIUS) {
            return Err(ModelError::TooBig);
        }
        let mesh_box = extremes(
            (0..file.vertex_count())
                .filter_map(|i| file.vertex(i))
                .map(|v| v.position),
        );
        let hull_box = extremes(points.iter().map(|p| [p.x, p.y, p.z]));
        if let Some(axis) = mesh_box
            .zip(hull_box)
            .and_then(|(m, h)| mismatched_axis(m, h))
        {
            return Err(ModelError::Mismatch(axis));
        }
        let (origin, back) = (hull.origin(), hull.orientation().conjugate());
        let vertices = (0..file.vertex_count())
            .filter_map(|i| file.vertex(i))
            .map(|v| {
                let position = back.rotate(vec3(v.position) - origin);
                let normal = back.rotate(vec3(v.normal));
                MeshVertex {
                    position: [position.x, position.y, position.z],
                    normal: [normal.x, normal.y, normal.z],
                    uv: v.uv,
                }
            })
            .collect();
        let indices = (0..file.index_count())
            .filter_map(|i| file.index(i))
            .filter_map(|i| u16::try_from(i).ok())
            .collect();
        Ok(Self {
            mesh: MeshData { vertices, indices },
            hull,
        })
    }
}

#[cfg(test)]
mod tests;
