//! Card 8-138: a `dmesh` is drawn by the mesh sample. On the Null device (it checks handles,
//! bindings and index ranges, whichever the index width): a mesh with 16-bit indices replaces the
//! cube, a mesh of more than 65,536 vertices is drawn with 32-bit indices, and the mesh is moved
//! and scaled to the cube's size round the origin whatever its own size and place. No GPU needed.

use app_mesh_sample::mesh_sample::fit_for;
use app_mesh_sample::{MESH_GLSL, MeshSample};
use assets::dmesh::{self, IndexType as FileIndex, Mesh, Vertex};
use assets::dshd::Program;
use base::math::Vec3;
use render::desc::{IndexType, SurfaceDesc};
use render::device::IRenderDevice;
use render::dump::dump;
use render::mesh::CUBE_INDEX_COUNT;
use render::null::NullDevice;
use support::{WIDE_SIDE, grid_file};

mod support;

const SIZE: (u32, u32) = (640, 360);
/// A grid of 289 vertices: 16-bit indices are enough.
const NARROW_SIDE: u32 = 17;

fn sample() -> (NullDevice, MeshSample) {
    let mut device = NullDevice::new();
    let surface = device
        .create_surface(SurfaceDesc {
            native_token: 1,
            width: SIZE.0,
            height: SIZE.1,
        })
        .unwrap_or_else(|_| unreachable!());
    let program = Program::parse(MESH_GLSL).unwrap_or_else(|_| unreachable!());
    let sample = MeshSample::new(&mut device, &program, surface, SIZE);
    assert_eq!(sample.as_ref().err(), None);
    (device, sample.unwrap_or_else(|_| unreachable!()))
}

fn parse(bytes: &[u8]) -> Mesh<'_> {
    let mesh = Mesh::parse(bytes);
    assert_eq!(mesh.as_ref().err(), None);
    mesh.unwrap_or_else(|_| unreachable!())
}

#[test]
fn the_cube_is_the_default_and_has_16_bit_indices() {
    let (_, sample) = sample();
    assert_eq!(sample.index_count(), CUBE_INDEX_COUNT);
    assert_eq!(sample.index_type(), IndexType::U16);
}

#[test]
fn a_dmesh_with_16_bit_indices_replaces_the_cube_and_is_drawn() {
    let (mut device, mut sample) = sample();
    let file = grid_file(NARROW_SIDE, FileIndex::U16);
    assert_eq!(sample.set_mesh(&mut device, &parse(&file)), Ok(()));
    assert_eq!(
        sample.index_count(),
        (NARROW_SIDE - 1) * (NARROW_SIDE - 1) * 6
    );
    assert_eq!(sample.index_type(), IndexType::U16);
    let stats = sample.draw(&mut device, 0);
    assert_eq!(stats.as_ref().err(), None);
    assert_eq!(stats.map_or(0, |s| s.draws), 1);
}

#[test]
fn a_dmesh_of_more_than_65536_vertices_is_drawn_with_32_bit_indices() {
    let (mut device, mut sample) = sample();
    let file = grid_file(WIDE_SIDE, FileIndex::U32);
    let mesh = parse(&file);
    assert!(mesh.vertex_count() > 65_536);
    assert_eq!(sample.set_mesh(&mut device, &mesh), Ok(()));
    assert_eq!(sample.index_type(), IndexType::U32);
    assert_eq!(sample.index_count(), mesh.index_count());
    for frame in 0..3 {
        let stats = sample.draw(&mut device, frame);
        assert_eq!(stats.as_ref().err(), None);
        assert_eq!(stats.map_or(0, |s| s.draws), 1);
    }
}

#[test]
fn a_mesh_can_be_replaced_again_and_the_new_one_is_drawn() {
    let (mut device, mut sample) = sample();
    let wide = grid_file(WIDE_SIDE, FileIndex::U32);
    let narrow = grid_file(NARROW_SIDE, FileIndex::U16);
    assert_eq!(sample.set_mesh(&mut device, &parse(&wide)), Ok(()));
    assert_eq!(sample.set_mesh(&mut device, &parse(&narrow)), Ok(()));
    assert_eq!(sample.index_type(), IndexType::U16);
    assert_eq!(sample.draw(&mut device, 0).err(), None);
}

/// The size of the box of the grid after the fit, per axis.
fn fitted_box(file: &[u8]) -> (Vec3, Vec3) {
    let mesh = parse(file);
    let fit = fit_for(&mesh);
    let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for i in 0..mesh.vertex_count() {
        let p = mesh.vertex(i).map_or(Vec3::ZERO, |v| {
            fit.transform_point3(Vec3::new(v.position[0], v.position[1], v.position[2]))
        });
        low = Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
        high = Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
    }
    (low, high)
}

#[test]
fn a_mesh_is_moved_to_the_origin_and_its_longest_side_is_the_cubes_edge() {
    let (low, high) = fitted_box(&grid_file(NARROW_SIDE, FileIndex::U16));
    // The grid is flat (no extent in y) and square: x and z each span the edge of the cube.
    assert!((high.x - low.x - 1.0).abs() < 1e-5, "{low:?} {high:?}");
    assert!((high.z - low.z - 1.0).abs() < 1e-5, "{low:?} {high:?}");
    assert!((high.y - low.y).abs() < 1e-6);
    for centre in [low.x + high.x, low.y + high.y, low.z + high.z] {
        assert!(centre.abs() < 1e-5, "{centre}");
    }
}

#[test]
fn a_mesh_with_no_extent_is_only_moved() {
    let vertices = [Vertex {
        position: [7.0, 8.0, 9.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.0, 0.0],
    }; 3];
    let mut bytes = vec![0u8; dmesh::encoded_len(3, 3, FileIndex::U16).unwrap_or(0)];
    assert!(dmesh::encode_into(&mut bytes, &vertices, &[0, 1, 2], FileIndex::U16).is_ok());
    let mesh = parse(&bytes);
    let at = fit_for(&mesh).transform_point3(Vec3::new(7.0, 8.0, 9.0));
    assert!(
        at.x.abs() < 1e-6 && at.y.abs() < 1e-6 && at.z.abs() < 1e-6,
        "{at:?}"
    );
}

#[test]
fn the_fitted_mesh_is_inside_the_view_at_every_turn() {
    // The fitted box is centred and its longest side is 1, so every point is within the corner
    // radius of the cube from the origin, whatever the turn; the camera must see that far, up and
    // down and (for the sample's aspect) to the sides, and the near plane must be in front of it.
    // A window much taller than wide would clip the sides, the cube too.
    let camera = app_mesh_sample::mesh_sample::camera_for(SIZE).unwrap_or_else(|_| unreachable!());
    let (low, high) = fitted_box(&grid_file(NARROW_SIDE, FileIndex::U16));
    let corner = |v: Vec3| v.length();
    let radius = [
        low,
        high,
        Vec3::new(low.x, 0.0, high.z),
        Vec3::new(high.x, 0.0, low.z),
    ]
    .into_iter()
    .map(corner)
    .fold(0.0_f32, f32::max);
    assert!(radius <= 0.5 * 3.0_f32.sqrt() + 1e-5, "{radius}");
    let distance = (camera.position - camera.target).length();
    let half_height = distance * (camera.fov_y * 0.5).tan();
    assert!(
        radius < half_height.min(half_height * camera.aspect),
        "{radius}"
    );
    assert!(distance - radius > camera.near);
    assert!(distance + radius < camera.far);
}

/// A mesh of one triangle whose vertices are at the given positions.
fn triangle_at(positions: [[f32; 3]; 3]) -> Vec<u8> {
    let vertices = positions.map(|position| Vertex {
        position,
        normal: [0.0, 1.0, 0.0],
        uv: [0.0, 0.0],
    });
    let mut bytes = vec![0u8; dmesh::encoded_len(3, 3, FileIndex::U16).unwrap_or(0)];
    assert!(dmesh::encode_into(&mut bytes, &vertices, &[0, 1, 2], FileIndex::U16).is_ok());
    bytes
}

fn all_finite(matrix: &base::math::Mat4) -> bool {
    matrix
        .cols
        .iter()
        .all(|c| [c.x, c.y, c.z, c.w].iter().all(|v| v.is_finite()))
}

#[test]
fn a_mesh_of_huge_coordinates_is_fitted_without_overflow() {
    let file = triangle_at([[-3.0e38, 0.0, 0.0], [3.0e38, 0.0, 0.0], [0.0, 1.0e38, 0.0]]);
    let fit = fit_for(&parse(&file));
    assert!(all_finite(&fit), "{fit:?}");
    let (x, _) = on_screen_of(&fit, [3.0e38, 0.0, 0.0]);
    assert!((x - 0.5).abs() < 1e-3, "{x}");
}

#[test]
fn a_mesh_of_a_tiny_extent_is_fitted_without_a_poisoned_matrix() {
    let file = triangle_at([[0.0, 0.0, 0.0], [1.0e-40, 0.0, 0.0], [0.0, 1.0e-40, 0.0]]);
    assert!(all_finite(&fit_for(&parse(&file))));
}

/// `point` through the affine `matrix`, as its x and y.
fn on_screen_of(matrix: &base::math::Mat4, point: [f32; 3]) -> (f32, f32) {
    let p = matrix.transform_point3(Vec3::new(point[0], point[1], point[2]));
    (p.x, p.y)
}
/// One triangle with 16-bit indices: smaller than the cube's 36 indices.
fn triangle_file() -> Vec<u8> {
    let vertices = [Vertex::default(); 3];
    let mut bytes = vec![0u8; dmesh::encoded_len(3, 3, FileIndex::U16).unwrap_or(0)];
    assert!(dmesh::encode_into(&mut bytes, &vertices, &[0, 1, 2], FileIndex::U16).is_ok());
    bytes
}

#[test]
fn a_mesh_smaller_than_the_cube_is_drawn_by_its_own_index_count() {
    // The Null device refuses a draw of more indices than the index buffer holds, so a frame that
    // still drew the cube's 36 indices would fail here.
    let (mut device, mut sample) = sample();
    let file = triangle_file();
    assert_eq!(sample.set_mesh(&mut device, &parse(&file)), Ok(()));
    assert_eq!(sample.draw(&mut device, 0).err(), None);
}

#[test]
fn the_frame_draws_the_indices_of_the_mesh_with_their_width() {
    let (mut device, mut sample) = sample();
    assert_eq!(sample.draw(&mut device, 0).err(), None);
    let cube = dump(sample.stream());
    assert!(
        cube.contains("type=u16") && cube.contains("draw_indexed indices=36 "),
        "{cube}"
    );
    let file = grid_file(WIDE_SIDE, FileIndex::U32);
    let mesh = parse(&file);
    assert_eq!(sample.set_mesh(&mut device, &mesh), Ok(()));
    assert_eq!(sample.draw(&mut device, 1).err(), None);
    let wide = dump(sample.stream());
    assert!(
        wide.contains("type=u32") && !wide.contains("type=u16"),
        "{wide}"
    );
    let want = format!("draw_indexed indices={} ", mesh.index_count());
    assert!(wide.contains(&want), "{wide}");
}

#[test]
fn replacing_the_mesh_over_and_over_frees_the_old_buffers() {
    // A pool of the Null device holds 256 resources; replacing the mesh 300 times would run it
    // out of room if the old vertex and index buffers were kept.
    let (mut device, mut sample) = sample();
    let file = triangle_file();
    for _ in 0..300 {
        assert_eq!(sample.set_mesh(&mut device, &parse(&file)), Ok(()));
    }
    assert_eq!(sample.draw(&mut device, 0).err(), None);
}

/// The point `(x, y, z)` through `matrix`, as normalised device x and y.
fn on_screen(matrix: &base::math::Mat4, point: [f32; 3]) -> (f32, f32) {
    let [x, y, z] = point;
    let clip = matrix.cols[0] * x + matrix.cols[1] * y + matrix.cols[2] * z + matrix.cols[3];
    (clip.x / clip.w, clip.y / clip.w)
}

#[test]
fn the_centre_of_a_mesh_far_from_the_origin_is_in_the_middle_of_the_view() {
    // The grid is centred on (132, 0, 32), about 136 from the origin and so far outside the view
    // unless the fit moves it; the fit puts it on the axis the camera looks along, at every turn.
    let (mut device, mut sample) = sample();
    let file = grid_file(NARROW_SIDE, FileIndex::U16);
    assert_eq!(sample.set_mesh(&mut device, &parse(&file)), Ok(()));
    let centre = [132.0, 0.0, 32.0];
    for frame in [0, 1, 57, 1000] {
        let matrix = sample.mvp_for(frame).unwrap_or_else(|_| unreachable!());
        let (x, y) = on_screen(&matrix, centre);
        assert!(x.abs() < 1e-4 && y.abs() < 1e-4, "frame {frame}: {x} {y}");
    }
}
