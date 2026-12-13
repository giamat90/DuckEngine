use super::*;
use crate::mesh::BOX;
use base::math::Vec3;
use render::camera::PerspectiveCamera;
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::MeshRef;
use render::null::NullDevice;

const VIEW: (u32, u32) = (64, 64);

type Failure = Box<dyn std::error::Error>;

fn camera(x: f32) -> PerspectiveCamera {
    PerspectiveCamera {
        position: Vec3::new(x, 4.0, 10.0),
        target: Vec3::ZERO,
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y: 0.96,
        aspect: 1.0,
        near: 0.1,
        far: 100.0,
    }
}

fn light() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(-0.4, -1.0, -0.3),
        colour: [1.0, 1.0, 1.0],
        ambient: [0.2, 0.2, 0.2],
    }
}

/// A renderer of room for `objects` objects on a Null device with room for all of them.
fn renderer(objects: usize) -> Result<(NullDevice, Renderer), Failure> {
    let mut device = NullDevice::with_capacity(1024);
    let surface = device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    })?;
    let program = Program::parse(LIT_GLSL)?;
    let renderer = Renderer::with_capacity(&mut device, &program, (surface, VIEW), None, objects)?;
    Ok((device, renderer))
}

/// A scene of `count` boxes along x, the `moved`th one a little higher, seen from `eye_x`.
fn scene(
    renderer: &Renderer,
    count: usize,
    moved: Option<usize>,
    eye_x: f32,
) -> Result<MeshScene, Failure> {
    let mut scene =
        MeshScene::new(count.max(1), camera(eye_x), light()).map_err(|e| format!("{e:?}"))?;
    for n in 0..count {
        let lift = if moved == Some(n) { 0.5 } else { 0.0 };
        let along = f32::from(u16::try_from(n).unwrap_or(0));
        let at = Vec3::new(along * 2.0 - 3.0, lift, 0.0);
        scene
            .push(MeshInstance {
                mesh: MeshRef(BOX),
                model: Mat4::from_translation(at),
                material: Material {
                    colour: [0.5, 0.5, 0.5, 1.0],
                },
                texture: renderer.texture(),
            })
            .map_err(|e| format!("{e:?}"))?;
    }
    Ok(scene)
}

/// What the buffers must hold for `scene`: the cache has to say exactly this for every instance
/// that was drawn (the cache is what the device was last given).
fn cache_matches(renderer: &Renderer, scene: &MeshScene) -> bool {
    let Some(view_projection) = scene.view_projection() else {
        return false;
    };
    scene
        .instances()
        .iter()
        .take(renderer.objects.len())
        .enumerate()
        .all(|(index, instance)| {
            renderer
                .object_draw(
                    (renderer.pipeline, renderer.light),
                    instance,
                    renderer.objects[index],
                    &view_projection,
                )
                .is_some_and(|(_, block)| renderer.written[index] == Some(block))
        })
}

#[test]
fn the_first_draw_writes_every_object_and_a_repeat_writes_none() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let scene = scene(&renderer, 3, None, 0.0)?;
    renderer.draw(&mut device, &scene)?;
    assert_eq!(renderer.uploads(), 3);
    renderer.draw(&mut device, &scene)?;
    assert_eq!(renderer.uploads(), 0);
    assert_eq!(
        renderer.stats().draws,
        3,
        "an object that is not written is still drawn"
    );
    Ok(())
}

#[test]
fn only_the_object_that_moved_is_written_again() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    renderer.draw(&mut device, &scene(&renderer, 3, None, 0.0)?)?;
    let changed = scene(&renderer, 3, Some(1), 0.0)?;
    renderer.draw(&mut device, &changed)?;
    assert_eq!(renderer.uploads(), 1);
    assert!(cache_matches(&renderer, &changed));
    Ok(())
}

#[test]
fn a_camera_move_changes_every_block_and_writes_them_all() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    renderer.draw(&mut device, &scene(&renderer, 3, None, 0.0)?)?;
    let moved_eye = scene(&renderer, 3, None, 2.0)?;
    renderer.draw(&mut device, &moved_eye)?;
    assert_eq!(renderer.uploads(), 3);
    assert!(cache_matches(&renderer, &moved_eye));
    Ok(())
}

#[test]
fn a_smaller_scene_and_then_a_larger_one_leave_no_stale_block() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    renderer.draw(&mut device, &scene(&renderer, 4, None, 0.0)?)?;
    let small = scene(&renderer, 2, Some(0), 0.0)?;
    renderer.draw(&mut device, &small)?;
    assert_eq!(renderer.stats().draws, 2);
    assert!(cache_matches(&renderer, &small));
    // Objects 2 and 3 were not part of that frame; their buffers still hold their old blocks, and
    // the cache says so, so a scene that has them again as before writes nothing for them.
    let large = scene(&renderer, 4, Some(0), 0.0)?;
    renderer.draw(&mut device, &large)?;
    assert_eq!(renderer.uploads(), 0);
    assert!(cache_matches(&renderer, &large));
    Ok(())
}

#[test]
fn instances_past_the_capacity_are_not_drawn() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let scene = scene(&renderer, 6, None, 0.0)?;
    renderer.draw(&mut device, &scene)?;
    assert_eq!(renderer.stats().draws, 4);
    assert_eq!(renderer.uploads(), 4);
    Ok(())
}

#[test]
fn a_renderer_made_the_old_way_holds_the_sandbox_number_of_objects() -> Result<(), Failure> {
    let mut device = NullDevice::with_capacity(1024);
    let surface = device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    })?;
    let program = Program::parse(LIT_GLSL)?;
    let renderer = Renderer::new(&mut device, &program, surface, VIEW)?;
    assert_eq!(renderer.objects.len(), MAX_OBJECTS);
    Ok(())
}

#[test]
fn a_scene_larger_than_the_sandbox_fits_the_stream_without_growing_it() -> Result<(), Failure> {
    let count = MAX_OBJECTS * 2;
    let (mut device, mut renderer) = renderer(count)?;
    let capacity = renderer.stream.capacity();
    let scene = scene(&renderer, count, None, 0.0)?;
    renderer.draw(&mut device, &scene)?;
    assert_eq!(renderer.stats().draws as usize, count);
    assert_eq!(
        renderer.stream.capacity(),
        capacity,
        "the stream was sized for the objects"
    );
    Ok(())
}

// The overlay: flat draws over the scene, in the same pass (card 9-20).

fn quad() -> crate::mesh::MeshData {
    use render::mesh::MeshVertex;
    let vertex = |x: f32, y: f32| MeshVertex {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [0.5, 0.5],
    };
    crate::mesh::MeshData {
        vertices: vec![
            vertex(0.0, 0.0),
            vertex(1.0, 0.0),
            vertex(0.0, 1.0),
            vertex(1.0, 1.0),
        ],
        indices: vec![0, 1, 2, 2, 1, 3],
    }
}

fn overlay_scene(
    renderer: &Renderer,
    first: u32,
    count: usize,
    x: f32,
) -> Result<MeshScene, Failure> {
    let camera = PerspectiveCamera {
        position: Vec3::ZERO,
        target: Vec3::new(0.0, 0.0, -1.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y: core::f32::consts::FRAC_PI_2,
        aspect: 1.0,
        near: 0.1,
        far: 10.0,
    };
    let flat = DirectionalLight {
        direction: Vec3::new(0.0, 0.0, -1.0),
        colour: [0.0, 0.0, 0.0],
        ambient: [1.0, 1.0, 1.0],
    };
    let mut scene = MeshScene::new(count.max(1), camera, flat).map_err(|e| format!("{e:?}"))?;
    for n in 0..count {
        let along = f32::from(u16::try_from(n).unwrap_or(0));
        scene
            .push(MeshInstance {
                mesh: MeshRef(first),
                model: Mat4::from_translation(Vec3::new(x + along * 0.1, 0.0, -1.0)),
                material: Material {
                    colour: [1.0, 1.0, 1.0, 1.0],
                },
                texture: renderer.overlay_texture().ok_or("no overlay")?,
            })
            .map_err(|e| format!("{e:?}"))?;
    }
    Ok(scene)
}

#[test]
fn the_overlay_meshes_come_after_the_others_and_the_overlay_has_a_texture() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    assert!(renderer.overlay_texture().is_none());
    let before = renderer.meshes.len();
    let program = Program::parse(LIT_GLSL)?;
    let first = renderer.enable_overlay(&mut device, &program, &[quad(), quad()], 8)?;
    assert_eq!(first as usize, before);
    assert_eq!(renderer.meshes.len(), before + 2);
    assert!(renderer.overlay_texture().is_some());
    Ok(())
}

#[test]
fn the_overlay_is_drawn_with_the_scene_and_again_until_it_is_replaced() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let program = Program::parse(LIT_GLSL)?;
    let first = renderer.enable_overlay(&mut device, &program, &[quad()], 8)?;
    let main = scene(&renderer, 2, None, 0.0)?;
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 3, -0.5)?)?;
    renderer.draw(&mut device, &main)?;
    assert_eq!(
        renderer.stats().draws,
        5,
        "two boxes and three overlay quads"
    );
    // Drawing again without a new overlay shows the same overlay again.
    renderer.draw(&mut device, &main)?;
    assert_eq!(renderer.stats().draws, 5);
    Ok(())
}

#[test]
fn an_empty_overlay_draws_nothing_and_a_missing_one_is_refused() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let main = scene(&renderer, 2, None, 0.0)?;
    let early = MeshScene::new(1, camera(0.0), light()).map_err(|e| format!("{e:?}"))?;
    assert!(
        renderer.set_overlay(&mut device, &early).is_err(),
        "no overlay was enabled"
    );
    let program = Program::parse(LIT_GLSL)?;
    let first = renderer.enable_overlay(&mut device, &program, &[quad()], 8)?;
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 0, 0.0)?)?;
    renderer.draw(&mut device, &main)?;
    assert_eq!(renderer.stats().draws, 2);
    Ok(())
}

#[test]
fn an_overlay_object_is_written_only_when_it_changes_and_never_past_the_capacity()
-> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let program = Program::parse(LIT_GLSL)?;
    let first = renderer.enable_overlay(&mut device, &program, &[quad()], 3)?;
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 5, 0.0)?)?;
    assert_eq!(renderer.overlay_uploads(), 3, "the capacity is 3");
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 5, 0.0)?)?;
    assert_eq!(
        renderer.overlay_uploads(),
        0,
        "the same overlay writes nothing"
    );
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 5, 0.2)?)?;
    assert_eq!(renderer.overlay_uploads(), 3);
    Ok(())
}

#[test]
fn a_smaller_overlay_draws_less_and_a_refused_one_does_not_spoil_the_next() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(4)?;
    let program = Program::parse(LIT_GLSL)?;
    let first = renderer.enable_overlay(&mut device, &program, &[quad()], 8)?;
    let main = scene(&renderer, 2, None, 0.0)?;
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 5, 0.0)?)?;
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 2, 0.0)?)?;
    renderer.draw(&mut device, &main)?;
    assert_eq!(
        renderer.stats().draws,
        4,
        "two boxes and two overlay quads, none left over"
    );
    renderer.set_overlay(&mut device, &overlay_scene(&renderer, first, 1, 0.0)?)?;
    renderer.draw(&mut device, &main)?;
    assert_eq!(renderer.stats().draws, 3);
    assert!(
        renderer
            .enable_overlay(&mut device, &program, &[quad()], 8)
            .is_err(),
        "only once"
    );
    Ok(())
}

/// The colour the first pass of the last frame clears to.
fn cleared_to(renderer: &Renderer) -> Option<[f32; 4]> {
    renderer
        .stream()
        .commands()
        .filter_map(Result::ok)
        .find_map(|command| match command {
            render::stream::Command::BeginPass(pass) => pass.clear_color,
            _ => None,
        })
}

#[test]
fn the_frame_is_cleared_to_the_colour_set_and_to_the_dark_blue_before() -> Result<(), Failure> {
    let (mut device, mut renderer) = renderer(2)?;
    let scene = scene(&renderer, 1, None, 0.0)?;
    renderer.draw(&mut device, &scene)?;
    assert_eq!(cleared_to(&renderer), Some(CLEAR));
    let sky = [0.5, 0.7, 0.9, 1.0];
    renderer.set_clear_colour(sky);
    renderer.draw(&mut device, &scene)?;
    assert_eq!(cleared_to(&renderer), Some(sky));
    Ok(())
}
