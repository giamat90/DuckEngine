//! What the sRGB lit shader does on a real device (card 9-25): a texel is decoded to linear light
//! when it is sampled, lit in linear light, and written back as an sRGB code. A box that fills the
//! middle of the picture is lit by ambient light only (so its turn does not matter) with a texture
//! of one known code, and the middle pixel is read back and compared with the curve of
//! `render::srgb`.
//!
//! The test needs GLFW, a display and an OpenGL 4.5 or Vulkan driver; without them it prints
//! `not run: device not set up (...)` and passes. `DUCK_REQUIRE_GL=1` and `DUCK_REQUIRE_VK=1`
//! make a missing device a failure.

use adapter_render_gl::GlDevice;
use adapter_render_vk::VulkanDevice;
use app_sandbox3d::mesh::BOX;
use app_sandbox3d::renderer::{LIT_SRGB_GLSL, LIT_SRGB_SPIRV, Renderer};
use app_sprite_sample::app::Opened;
use app_sprite_sample::backend::Backend;
use app_sprite_sample::cli::RunError;
use assets::dshd::Program;
use base::math::{Mat4, Vec3};
use render::camera::PerspectiveCamera;
use render::desc::{Rect, SurfaceDesc, TextureDesc, TextureFormat};
use render::device::IRenderDevice;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use render::srgb::{byte_from_linear, linear_from_byte};

/// GLFW is one per process: the tests open their windows one after the other.
static ONE_WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Side of the offscreen image, in pixels.
const SIDE: u32 = 64;
/// The code of every texel of the test texture, and the light it is shown under.
const CODE: u8 = 128;
/// Distance of the eye from the box (half size 1) and the field of view: the box fills the middle.
const EYE: f32 = 4.0;
const FOV: f32 = 1.0;
/// One code of rounding between the device and the CPU curve.
const TOLERANCE: u8 = 1;

fn device_required(variable: &str) -> bool {
    std::env::var(variable).is_ok_and(|value| !value.is_empty() && value != "0")
}

/// A 2 by 2 texture of format `format` with every texel `[CODE, CODE, CODE, 255]`.
fn texture_of(device: &mut dyn IRenderDevice, format: TextureFormat) -> TextureId {
    let texture = device
        .create_texture(TextureDesc {
            width: 2,
            height: 2,
            mip_count: 1,
            format,
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    let whole = Rect {
        x: 0,
        y: 0,
        width: 2,
        height: 2,
    };
    let pixels: Vec<u8> = (0..4).flat_map(|_| [CODE, CODE, CODE, 255]).collect();
    device
        .write_texture(texture, whole, &pixels)
        .unwrap_or_else(|e| panic!("{e:?}"));
    texture
}

/// The box seen from the front, lit by ambient light `ambient` (linear) only, with `texture`.
fn box_scene(texture: TextureId, ambient: f32) -> MeshScene {
    let camera = PerspectiveCamera {
        position: Vec3::new(0.0, 0.0, EYE),
        target: Vec3::new(0.0, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y: FOV,
        aspect: 1.0,
        near: 0.1,
        far: 50.0,
    };
    let light = DirectionalLight {
        direction: Vec3::new(0.0, 0.0, -1.0),
        colour: [0.0; 3],
        ambient: [ambient; 3],
    };
    let mut scene = MeshScene::new(1, camera, light).unwrap_or_else(|e| panic!("{e:?}"));
    scene
        .push(MeshInstance {
            mesh: MeshRef(BOX),
            model: Mat4::from_scale(Vec3::new(1.0, 1.0, 1.0)),
            material: Material { colour: [1.0; 4] },
            texture,
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    scene
}

/// A window and its device, or `None` after saying why not when there is no device.
fn open<D: Backend>(title: &'static str, variable: &str) -> Option<Opened<D>> {
    match Opened::<D>::open_with(title) {
        Ok(opened) => Some(opened),
        Err(RunError::NoDevice(reason)) => {
            assert!(
                !device_required(variable),
                "a device is required here but is not set up: {reason}"
            );
            eprintln!("not run: device not set up ({reason})");
            None
        }
        Err(other) => panic!("{other}"),
    }
}

/// The middle pixel of the box lit by ambient light `ambient` (linear) with `format` texels, for
/// the shader of `asset`; `None` after saying why not when there is no device.
fn middle_pixel<D: Backend>(
    asset: &[u8],
    title: &'static str,
    variable: &str,
    format: TextureFormat,
    ambient: f32,
) -> Option<[u8; 4]> {
    let _only = ONE_WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut opened = open::<D>(title, variable)?;
    let token = opened.token.0;
    let device = &mut opened.device;
    let size = SurfaceDesc {
        native_token: token,
        width: SIDE,
        height: SIDE,
    };
    let surface = device
        .create_surface(size)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let program = Program::parse(asset).unwrap_or_else(|e| panic!("{e:?}"));
    let target = device
        .create_texture(TextureDesc {
            width: SIDE,
            height: SIDE,
            mip_count: 1,
            format: TextureFormat::Rgba8,
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    let mut renderer =
        Renderer::new(device, &program, surface, (SIDE, SIDE)).unwrap_or_else(|e| panic!("{e}"));
    renderer.set_target(target);
    let scene = box_scene(texture_of(device, format), ambient);
    renderer
        .draw(device, &scene)
        .unwrap_or_else(|e| panic!("{e}"));
    let mut image = vec![0u8; (SIDE * SIDE * 4) as usize];
    device
        .read_back(target, &mut image)
        .unwrap_or_else(|e| panic!("{e:?}"));
    device.check().unwrap_or_else(|e| panic!("{e}"));
    let middle = ((SIDE / 2 * SIDE + SIDE / 2) * 4) as usize;
    image[middle..middle + 4].try_into().ok()
}

fn near(got: u8, want: u8) -> bool {
    got.abs_diff(want) <= TOLERANCE
}

/// Every check of the card on one device.
fn checks<D: Backend>(asset: &[u8], title: &'static str, variable: &str) {
    let pixel = |format, ambient| middle_pixel::<D>(asset, title, variable, format, ambient);
    let Some(full) = pixel(TextureFormat::Rgba8Srgb, 1.0) else {
        return;
    };
    // Full light: the code comes back as it went in.
    assert!(
        full[..3].iter().all(|c| near(*c, CODE)) && full[3] == 255,
        "full light: {full:?}"
    );
    // Half the light, in linear light: the code of half the linear value, not half the code.
    let want = byte_from_linear(linear_from_byte(CODE) * 0.5);
    let Some(half) = pixel(TextureFormat::Rgba8Srgb, 0.5) else {
        return;
    };
    assert!(
        half[..3].iter().all(|c| near(*c, want)),
        "half light: {half:?}, expected {want}"
    );
    // The same bytes in a plain texture are read as linear light: the format is what decides.
    let Some(plain) = pixel(TextureFormat::Rgba8, 1.0) else {
        return;
    };
    let plain_want = byte_from_linear(f32::from(CODE) / 255.0);
    assert!(
        plain[..3].iter().all(|c| near(*c, plain_want)),
        "plain texture: {plain:?}, expected {plain_want}"
    );
    assert!(
        plain_want.abs_diff(CODE) > 20,
        "the two cases are far apart"
    );
}

#[test]
fn a_known_srgb_texel_is_lit_in_linear_light_and_written_back_as_a_code_on_the_gl_device() {
    checks::<GlDevice>(
        LIT_SRGB_GLSL,
        "DuckEngine 9-25: sRGB (GL)",
        "DUCK_REQUIRE_GL",
    );
}

#[test]
fn a_known_srgb_texel_is_lit_in_linear_light_and_written_back_as_a_code_on_the_vulkan_device() {
    checks::<VulkanDevice>(
        LIT_SRGB_SPIRV,
        "DuckEngine 9-25: sRGB (VK)",
        "DUCK_REQUIRE_VK",
    );
}
