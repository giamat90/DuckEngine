//! The `dmesh` v0 runtime mesh format, its validating reader and its writer (card 8-16; design:
//! `wiki/architecture/phase8-3d-v0.md`, the `dmesh` paragraph).
//!
//! One indexed triangle mesh: interleaved vertices of position, normal and texture coordinate (the
//! 32-byte vertex the 3D mesh frontend of the render crate stages for the GPU), then the indices.
//! All integers and floats little-endian.
//!
//! | offset | size | field |
//! |---|---|---|
//! | 0 | 4 | magic `DMSH` |
//! | 4 | 2 | version (0) |
//! | 6 | 1 | vertex format (0 = position 3 x f32, normal 3 x f32, uv 2 x f32) |
//! | 7 | 1 | index type (0 = u16, 1 = u32) |
//! | 8 | 4 | vertex count |
//! | 12 | 4 | index count (a whole number of triangles) |
//! | 16 | 32 x vertex count | the vertices, tightly packed |
//! | ... | 2 or 4 x index count | the indices, tightly packed |
//!
//! The file length must equal the header plus both sections exactly. Every index must name a vertex
//! and every float must be finite; the reader checks both, so a view it returns can be drawn as it
//! is. The reader borrows the bytes and never allocates.

use core::fmt;

/// Size of the fixed header in bytes.
pub const HEADER_LEN: usize = 16;
/// Bytes of one vertex: position, normal and uv, eight floats.
pub const VERTEX_STRIDE: usize = 32;
/// Most vertices a file may hold.
pub const MAX_VERTICES: usize = 1 << 20;
/// Most indices a file may hold.
pub const MAX_INDICES: usize = 1 << 22;
/// Most vertices that 16-bit indices can address.
pub const MAX_VERTICES_U16: usize = 1 << 16;
/// Floats of one vertex: position, normal and uv.
const FLOATS_PER_VERTEX: usize = 8;
/// Indices of one triangle.
const TRIANGLE: usize = 3;
/// Bytes of one float.
const FLOAT_BYTES: usize = 4;

const MAGIC: [u8; 4] = *b"DMSH";
const VERSION: u16 = 0;
const FORMAT_POS_NORMAL_UV: u8 = 0;

/// The width of the indices of a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexType {
    /// 16-bit indices, for meshes of at most 65,536 vertices.
    U16,
    /// 32-bit indices.
    U32,
}

impl IndexType {
    fn code(self) -> u8 {
        match self {
            Self::U16 => 0,
            Self::U32 => 1,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::U16),
            1 => Some(Self::U32),
            _ => None,
        }
    }

    /// Bytes of one index.
    #[must_use]
    pub fn bytes(self) -> usize {
        match self {
            Self::U16 => 2,
            Self::U32 => 4,
        }
    }
}

/// Why a file was refused, or an encode call was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmeshError {
    /// Fewer bytes than the header or the sections need.
    Truncated,
    /// The first four bytes are not `DMSH`.
    BadMagic,
    /// A version this reader does not know.
    UnsupportedVersion(u16),
    /// A vertex format this reader does not know.
    UnsupportedFormat(u8),
    /// An index type this reader does not know.
    UnsupportedIndexType(u8),
    /// No vertices or no indices, too many of either, an index count that is not whole triangles,
    /// or more vertices than 16-bit indices can address.
    BadCounts,
    /// An index names no vertex.
    BadIndex,
    /// A position, normal or uv value is not finite.
    BadVertex,
    /// Bytes remain after the last index.
    TrailingData,
}

impl fmt::Display for DmeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated"),
            Self::BadMagic => f.write_str("bad magic"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported version {v}"),
            Self::UnsupportedFormat(v) => write!(f, "unsupported vertex format {v}"),
            Self::UnsupportedIndexType(v) => write!(f, "unsupported index type {v}"),
            Self::BadCounts => f.write_str("bad vertex or index count"),
            Self::BadIndex => f.write_str("index outside the vertices"),
            Self::BadVertex => f.write_str("vertex value is not finite"),
            Self::TrailingData => f.write_str("trailing data"),
        }
    }
}

impl std::error::Error for DmeshError {}

/// One vertex as the file holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    /// Model-space position.
    pub position: [f32; 3],
    /// Model-space normal.
    pub normal: [f32; 3],
    /// Texture coordinate.
    pub uv: [f32; 2],
}

impl Vertex {
    fn floats(&self) -> [f32; FLOATS_PER_VERTEX] {
        let [px, py, pz] = self.position;
        let [nx, ny, nz] = self.normal;
        let [u, v] = self.uv;
        [px, py, pz, nx, ny, nz, u, v]
    }

    fn from_floats(f: [f32; FLOATS_PER_VERTEX]) -> Self {
        Self {
            position: [f[0], f[1], f[2]],
            normal: [f[3], f[4], f[5]],
            uv: [f[6], f[7]],
        }
    }
}

/// Whether a mesh of these counts and this index type can be a file.
fn check_counts(
    vertex_count: usize,
    index_count: usize,
    index_type: IndexType,
) -> Result<(), DmeshError> {
    let vertices_ok = (1..=MAX_VERTICES).contains(&vertex_count)
        && (index_type == IndexType::U32 || vertex_count <= MAX_VERTICES_U16);
    let indices_ok =
        (1..=MAX_INDICES).contains(&index_count) && index_count.is_multiple_of(TRIANGLE);
    if vertices_ok && indices_ok {
        Ok(())
    } else {
        Err(DmeshError::BadCounts)
    }
}

fn body_len(vertex_count: usize, index_count: usize, index_type: IndexType) -> usize {
    vertex_count * VERTEX_STRIDE + index_count * index_type.bytes()
}

/// Total file length of a mesh with these counts.
///
/// # Errors
/// [`DmeshError::BadCounts`] for counts the format cannot hold.
pub fn encoded_len(
    vertex_count: usize,
    index_count: usize,
    index_type: IndexType,
) -> Result<usize, DmeshError> {
    check_counts(vertex_count, index_count, index_type)?;
    Ok(HEADER_LEN + body_len(vertex_count, index_count, index_type))
}

fn counts_u32(vertex_count: usize, index_count: usize) -> Result<(u32, u32), DmeshError> {
    let to_u32 = |n: usize| u32::try_from(n).map_err(|_| DmeshError::BadCounts);
    Ok((to_u32(vertex_count)?, to_u32(index_count)?))
}

fn write_header(head: &mut [u8], index_type: IndexType, counts: (u32, u32)) {
    head[0..4].copy_from_slice(&MAGIC);
    head[4..6].copy_from_slice(&VERSION.to_le_bytes());
    head[6] = FORMAT_POS_NORMAL_UV;
    head[7] = index_type.code();
    head[8..12].copy_from_slice(&counts.0.to_le_bytes());
    head[12..16].copy_from_slice(&counts.1.to_le_bytes());
}

/// Writes the file for `vertices` and `indices` into `out`; returns the bytes written. Never
/// allocates.
///
/// # Errors
/// [`DmeshError::BadCounts`] as for [`encoded_len`], [`DmeshError::BadVertex`] for a value that is
/// not finite, [`DmeshError::BadIndex`] for an index that names no vertex,
/// [`DmeshError::Truncated`] when `out` is too small.
pub fn encode_into(
    out: &mut [u8],
    vertices: &[Vertex],
    indices: &[u32],
    index_type: IndexType,
) -> Result<usize, DmeshError> {
    let total = encoded_len(vertices.len(), indices.len(), index_type)?;
    let counts = counts_u32(vertices.len(), indices.len())?;
    if vertices
        .iter()
        .any(|v| v.floats().iter().any(|f| !f.is_finite()))
    {
        return Err(DmeshError::BadVertex);
    }
    // With 16-bit indices the vertex count is at most 65,536 (`check_counts`), so an index that
    // names a vertex always fits.
    if indices.iter().any(|&i| i >= counts.0) {
        return Err(DmeshError::BadIndex);
    }
    let dst = out.get_mut(..total).ok_or(DmeshError::Truncated)?;
    let (head, body) = dst.split_at_mut(HEADER_LEN);
    write_header(head, index_type, counts);
    let (vertex_bytes, index_bytes) = body.split_at_mut(vertices.len() * VERTEX_STRIDE);
    for (slot, vertex) in vertex_bytes.chunks_exact_mut(VERTEX_STRIDE).zip(vertices) {
        for (bytes, value) in slot.chunks_exact_mut(FLOAT_BYTES).zip(vertex.floats()) {
            bytes.copy_from_slice(&value.to_le_bytes());
        }
    }
    for (slot, &index) in index_bytes
        .chunks_exact_mut(index_type.bytes())
        .zip(indices)
    {
        let bytes = index.to_le_bytes();
        slot.copy_from_slice(&bytes[..index_type.bytes()]);
    }
    Ok(total)
}

fn le_u32(h: &[u8; HEADER_LEN], at: usize) -> u32 {
    u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]])
}

/// The floats of one packed vertex.
fn decode_vertex(chunk: &[u8]) -> [f32; FLOATS_PER_VERTEX] {
    let mut floats = [0.0f32; FLOATS_PER_VERTEX];
    for (value, bytes) in floats.iter_mut().zip(chunk.chunks_exact(FLOAT_BYTES)) {
        *value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    floats
}

fn decode_index(bytes: &[u8]) -> u32 {
    match *bytes {
        [a, b] => u32::from(u16::from_le_bytes([a, b])),
        [a, b, c, d] => u32::from_le_bytes([a, b, c, d]),
        _ => u32::MAX,
    }
}

/// A validated view over a `dmesh` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mesh<'a> {
    index_type: IndexType,
    vertex_count: u32,
    index_count: u32,
    vertices: &'a [u8],
    indices: &'a [u8],
}

impl<'a> Mesh<'a> {
    /// Validates `bytes` completely (header, sizes against the length, every index, every float) and
    /// returns a view.
    ///
    /// # Errors
    /// The first problem found, see [`DmeshError`]. Hostile input yields an error, never a panic.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, DmeshError> {
        let head = bytes
            .first_chunk::<HEADER_LEN>()
            .ok_or(DmeshError::Truncated)?;
        if head[0..4] != MAGIC {
            return Err(DmeshError::BadMagic);
        }
        let version = u16::from_le_bytes([head[4], head[5]]);
        if version != VERSION {
            return Err(DmeshError::UnsupportedVersion(version));
        }
        if head[6] != FORMAT_POS_NORMAL_UV {
            return Err(DmeshError::UnsupportedFormat(head[6]));
        }
        let index_type =
            IndexType::from_code(head[7]).ok_or(DmeshError::UnsupportedIndexType(head[7]))?;
        let (vertex_count, index_count) = (le_u32(head, 8), le_u32(head, 12));
        let counts = (
            usize::try_from(vertex_count).map_err(|_| DmeshError::BadCounts)?,
            usize::try_from(index_count).map_err(|_| DmeshError::BadCounts)?,
        );
        check_counts(counts.0, counts.1, index_type)?;
        let body = bytes.get(HEADER_LEN..).ok_or(DmeshError::Truncated)?;
        let expected = body_len(counts.0, counts.1, index_type);
        match body.len().cmp(&expected) {
            core::cmp::Ordering::Less => return Err(DmeshError::Truncated),
            core::cmp::Ordering::Greater => return Err(DmeshError::TrailingData),
            core::cmp::Ordering::Equal => {}
        }
        let (vertices, indices) = body.split_at(counts.0 * VERTEX_STRIDE);
        let mesh = Self {
            index_type,
            vertex_count,
            index_count,
            vertices,
            indices,
        };
        mesh.check_content()?;
        Ok(mesh)
    }

    fn check_content(&self) -> Result<(), DmeshError> {
        let finite = self
            .vertices
            .chunks_exact(VERTEX_STRIDE)
            .all(|chunk| decode_vertex(chunk).iter().all(|f| f.is_finite()));
        if !finite {
            return Err(DmeshError::BadVertex);
        }
        let named = self
            .indices
            .chunks_exact(self.index_type.bytes())
            .all(|bytes| decode_index(bytes) < self.vertex_count);
        if named {
            Ok(())
        } else {
            Err(DmeshError::BadIndex)
        }
    }

    /// Number of vertices (at least one).
    #[must_use]
    pub fn vertex_count(&self) -> u32 {
        self.vertex_count
    }

    /// Number of indices (a whole number of triangles, at least one).
    #[must_use]
    pub fn index_count(&self) -> u32 {
        self.index_count
    }

    /// The width of the indices.
    #[must_use]
    pub fn index_type(&self) -> IndexType {
        self.index_type
    }

    /// Vertex `i`, or `None` past the last.
    #[must_use]
    pub fn vertex(&self, i: u32) -> Option<Vertex> {
        let at = usize::try_from(i).ok()?;
        let chunk = self.vertices.chunks_exact(VERTEX_STRIDE).nth(at)?;
        Some(Vertex::from_floats(decode_vertex(chunk)))
    }

    /// Index `i`, or `None` past the last.
    #[must_use]
    pub fn index(&self, i: u32) -> Option<u32> {
        let at = usize::try_from(i).ok()?;
        let bytes = self.indices.chunks_exact(self.index_type.bytes()).nth(at)?;
        Some(decode_index(bytes))
    }

    /// The vertex section as it sits in the file, ready for a vertex buffer.
    #[must_use]
    pub fn vertex_bytes(&self) -> &'a [u8] {
        self.vertices
    }

    /// The index section as it sits in the file, ready for an index buffer.
    #[must_use]
    pub fn index_bytes(&self) -> &'a [u8] {
        self.indices
    }
}

#[cfg(test)]
mod tests;
