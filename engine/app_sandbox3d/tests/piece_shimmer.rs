//! Shimmer of the sandbox's pieces (card 8-63): a sphere, a box and a capsule with the 8 texel
//! checker, seen under a small orbit, drawn by the renderer of the sample on a real device with the
//! chain of mip levels it makes and with the same checker as one level.
//!
//! A frame-to-frame pixel statistic cannot tell a flicker from an edge that moves (card 8-62). The
//! measure here is the deviation from a reference: the same view drawn with four times the pixels
//! on each side and averaged down, which has the true picture's motion and little aliasing. For
//! the pixels inside the piece (not on its outline, whose crawl is another effect) the error of a
//! frame is the frame minus the reference; the *excess change* of two frames is the change of that
//! error: the part of the frame-to-frame change that the true picture does not have. A texture
//! that moves smoothly has little of it; a flicker has a lot.
//!
//! The test needs GLFW, a display and an OpenGL 4.5 or Vulkan driver; without them it prints
//! `not run: device not set up (...)` and passes. `DUCK_REQUIRE_GL=1` and `DUCK_REQUIRE_VK=1`
//! make a missing device a failure.

use adapter_render_gl::GlDevice;
use adapter_render_vk::VulkanDevice;
use app_sandbox3d::mesh::{BOX, CAPSULE, SPHERE};
use app_sandbox3d::orbit::OrbitCamera;
use app_sandbox3d::renderer::{LIT_GLSL, LIT_SPIRV, Renderer};
use app_sprite_sample::app::Opened;
use app_sprite_sample::backend::Backend;
use app_sprite_sample::cli::RunError;
use app_sprite_sample::scene::{CHECKER_SIDE, checker_pixels};
use assets::dshd::Program;
use base::math::{Mat4, Vec3};
use render::desc::{Rect, SurfaceDesc, TextureDesc, TextureFormat};
use render::device::IRenderDevice;
use render::ids::TextureId;
use render::lit::{DirectionalLight, Material};
use render::mesh_scene::{MeshInstance, MeshRef, MeshScene};
use render::mips::{level_size, mip_chain};

/// GLFW is one per process: the tests open their windows one after the other.
static ONE_WINDOW: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Side of the offscreen image, in pixels.
const SIDE: u32 = 720;
/// The reference has this many times the pixels on each side.
const SUPER: u32 = 3;
/// Frames of an orbit and the yaw step between two of them, radians.
const FRAMES: usize = 16;
const YAW_STEP: f32 = 0.004;
const START_YAW: f32 = 0.6;
const PITCH: f32 = 0.55;
/// Only the middle `CROP` by `CROP` pixels of the picture are compared (the pieces are smaller).
const CROP: usize = 160;
/// Where the crop starts, in pixels, on each axis.
const ORIGIN: usize = (SIDE as usize - CROP) / 2;
/// Side of the smoothed checker, in texels.
const SMOOTH_SIDE: u32 = 64;
/// Distances of the camera from the piece, metres: the start of the sandbox, in between, the far
/// end of the orbit.
const DISTANCES: [f32; 2] = [18.0, 40.0];

fn device_required(variable: &str) -> bool {
    std::env::var(variable).is_ok_and(|value| !value.is_empty() && value != "0")
}

/// A texture of `side` by `side` texels from `pixels`, with the whole chain of levels or with the
/// first level only.
fn texture_of(device: &mut dyn IRenderDevice, side: u32, pixels: &[u8], chain: bool) -> TextureId {
    let levels = mip_chain(pixels, side, side).unwrap_or_else(|| panic!("pixels"));
    let used = if chain { levels.len() } else { 1 };
    let texture = device
        .create_texture(TextureDesc {
            width: side,
            height: side,
            mip_count: u32::try_from(used).unwrap_or(1),
            format: TextureFormat::Rgba8,
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    for (level, texels) in (0..).zip(levels.iter().take(used)) {
        let (width, height) = level_size(side, side, level);
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        device
            .write_texture_level(texture, level, area, texels)
            .unwrap_or_else(|e| panic!("{e:?}"));
    }
    texture
}

/// Smooth texels per checker texel on each axis.
const RATIO: usize = (SMOOTH_SIDE / CHECKER_SIDE) as usize;
/// The weights of the bilinear mean are whole sixteenths.
const SIXTEENTH: usize = 16;

/// One texel of the smoothed checker: the bilinear mean of the four checker texels round the point
/// `(x, y)` of the smoothed grid (the checker repeats), in integers (weights in sixteenths).
fn smooth_texel(source: &[u8], x: usize, y: usize) -> [u8; 4] {
    let small = CHECKER_SIDE as usize;
    let texel = |col: usize, row: usize, channel: usize| {
        usize::from(source[((row % small) * small + col % small) * 4 + channel])
    };
    // The place of the centre of the smooth texel in the checker, in sixteenths of a texel from
    // the centre of the first one, shifted by one period so that it is never negative.
    let place =
        |at: usize| (SIXTEENTH * (2 * at + 1)) / (2 * RATIO) + SIXTEENTH * small - SIXTEENTH / 2;
    let (px, py) = (place(x), place(y));
    let (cx, cy) = (px / SIXTEENTH, py / SIXTEENTH);
    let (tx, ty) = (px % SIXTEENTH, py % SIXTEENTH);
    [0, 1, 2, 3].map(|channel| {
        let mix = |a: usize, b: usize, t: usize| a * (SIXTEENTH - t) + b * t;
        let top = mix(texel(cx, cy, channel), texel(cx + 1, cy, channel), tx);
        let bottom = mix(
            texel(cx, cy + 1, channel),
            texel(cx + 1, cy + 1, channel),
            tx,
        );
        let whole = mix(top, bottom, ty);
        let mean = (whole + SIXTEENTH * SIXTEENTH / 2) / (SIXTEENTH * SIXTEENTH);
        u8::try_from(mean).unwrap_or(u8::MAX)
    })
}

/// The checker of the sandbox smoothed to `SMOOTH_SIDE` texels a side: each texel of the result is
/// the bilinear mean of the four checker texels round it, so drawing it with nearest
/// magnification looks like drawing the checker with linear magnification, to within a step of one
/// smooth texel.
fn smooth_checker() -> Vec<u8> {
    let (side, source) = (SMOOTH_SIDE as usize, checker_pixels());
    (0..side * side)
        .flat_map(|at| smooth_texel(&source, at % side, at / side))
        .collect()
}

/// What is drawn: a mesh of the sandbox, its scale and its texture.
#[derive(Clone, Copy)]
struct Piece {
    mesh: u32,
    scale: f32,
    texture: TextureId,
}

/// One size of picture: a renderer and the texture it draws into.
struct Rig {
    renderer: Renderer,
    target: TextureId,
    side: u32,
}

impl Rig {
    fn new(
        device: &mut dyn IRenderDevice,
        surface: render::ids::SurfaceId,
        program: &Program<'_>,
        side: u32,
    ) -> Self {
        let target = device
            .create_texture(TextureDesc {
                width: side,
                height: side,
                mip_count: 1,
                format: TextureFormat::Rgba8,
            })
            .unwrap_or_else(|e| panic!("{e:?}"));
        let mut renderer =
            Renderer::new(device, program, surface, (side, side)).unwrap_or_else(|e| panic!("{e}"));
        renderer.set_target(target);
        Self {
            renderer,
            target,
            side,
        }
    }

    /// The piece at the origin, drawn from `view`.
    fn piece(
        &mut self,
        device: &mut dyn IRenderDevice,
        piece: Piece,
        view: OrbitCamera,
    ) -> Vec<u8> {
        let light = DirectionalLight {
            direction: Vec3::new(-1.0, -1.0, -0.5),
            colour: [1.0; 3],
            ambient: [0.3; 3],
        };
        let mut scene =
            MeshScene::new(1, view.camera(1.0), light).unwrap_or_else(|e| panic!("{e:?}"));
        scene
            .push(MeshInstance {
                mesh: MeshRef(piece.mesh),
                model: Mat4::from_scale(Vec3::splat(piece.scale)),
                material: Material { colour: [1.0; 4] },
                texture: piece.texture,
            })
            .unwrap_or_else(|e| panic!("{e:?}"));
        self.renderer
            .draw(device, &scene)
            .unwrap_or_else(|e| panic!("{e}"));
        let mut image = vec![0u8; (self.side * self.side * 4) as usize];
        device
            .read_back(self.target, &mut image)
            .unwrap_or_else(|e| panic!("{e:?}"));
        image
    }
}

/// What was measured for one piece at one distance with one texture.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// Pixels inside the piece in every frame.
    inside: usize,
    /// Root mean square of the error against the reference (0 to 255 per channel), over the frames.
    error: f64,
    /// Root mean square of the change of the error between two frames: the excess change.
    excess: f64,
    /// Root mean square of the change of the reference between two frames: the true change.
    truth: f64,
}

/// The crop of the picture `small` as RGBA pixels.
fn cropped(small: &[u8]) -> Vec<[u8; 4]> {
    let side = SIDE as usize;
    (0..CROP * CROP)
        .map(|at| {
            let (x, y) = (ORIGIN + at % CROP, ORIGIN + at / CROP);
            let i = (y * side + x) * 4;
            [small[i], small[i + 1], small[i + 2], small[i + 3]]
        })
        .collect()
}

/// The mean colour of the `SUPER` by `SUPER` block of the reference that is the pixel `(x, y)`, and
/// whether the whole block is drawn (not the clear colour `clear`).
fn block_mean(big: &[u8], clear: &[u8], x: usize, y: usize) -> ([f32; 3], bool) {
    let (side, factor) = ((SIDE * SUPER) as usize, SUPER as usize);
    let pixels: Vec<&[u8]> = (0..factor * factor)
        .map(|k| {
            let i = ((y * factor + k / factor) * side + x * factor + k % factor) * 4;
            &big[i..i + 4]
        })
        .collect();
    let share = 1.0 / f32::from(u8::try_from(factor * factor).unwrap_or(u8::MAX));
    let mean = [0, 1, 2].map(|c| pixels.iter().map(|p| f32::from(p[c])).sum::<f32>() * share);
    (mean, pixels.iter().all(|p| *p != clear))
}

/// The crop of the reference downsampled, and where it is drawn.
fn downsample(big: &[u8]) -> (Vec<[f32; 3]>, Vec<bool>) {
    let clear = &big[..4];
    (0..CROP * CROP)
        .map(|at| block_mean(big, clear, ORIGIN + at % CROP, ORIGIN + at / CROP))
        .unzip()
}

/// Whether the pixel and its eight neighbours are all set in `mask`.
fn eroded(mask: &[bool]) -> Vec<bool> {
    let side = CROP;
    (0..mask.len())
        .map(|at| {
            let (x, y) = (at % side, at / side);
            x > 0
                && y > 0
                && x + 1 < side
                && y + 1 < side
                && (y - 1..=y + 1).all(|row| (x - 1..=x + 1).all(|col| mask[row * side + col]))
        })
        .collect()
}

/// Running sums of the squares of the error, of its change and of the true change.
#[derive(Default)]
struct Sums {
    error: f64,
    excess: f64,
    truth: f64,
    errors: u32,
    changes: u32,
}

/// One frame as measured: its error against the reference, the reference, and the interior.
struct Frame {
    error: Vec<[f32; 3]>,
    reference: Vec<[f32; 3]>,
    inside: Vec<bool>,
}

fn square(x: f32) -> f64 {
    f64::from(x) * f64::from(x)
}

/// The sum of the squares of the differences of two colours.
fn change(now: &[f32; 3], then: &[f32; 3]) -> f64 {
    now.iter().zip(then).map(|(n, t)| square(n - t)).sum()
}

impl Sums {
    /// Adds the error of `frame` where it is inside the piece.
    fn add_error(&mut self, frame: &Frame) {
        for (error, _) in frame
            .error
            .iter()
            .zip(&frame.inside)
            .filter(|(_, set)| **set)
        {
            self.error += error.iter().map(|c| square(*c)).sum::<f64>();
            self.errors += 3;
        }
    }

    /// Adds the changes from `before` to `frame` where both are inside the piece.
    fn add_change(&mut self, before: &Frame, frame: &Frame) {
        for at in (0..frame.inside.len()).filter(|at| frame.inside[*at] && before.inside[*at]) {
            self.excess += change(&frame.error[at], &before.error[at]);
            self.truth += change(&frame.reference[at], &before.reference[at]);
            self.changes += 3;
        }
    }
}

/// The picture of one frame and its reference, compared.
fn frame_of(
    rigs: &mut [Rig; 2],
    device: &mut dyn IRenderDevice,
    piece: Piece,
    view: OrbitCamera,
) -> Frame {
    let small = rigs[0].piece(device, piece, view);
    let big = rigs[1].piece(device, piece, view);
    let (reference, full) = downsample(&big);
    let clear = [small[0], small[1], small[2], small[3]];
    let small = cropped(&small);
    let drawn: Vec<bool> = small
        .iter()
        .zip(&full)
        .map(|(pixel, full)| *full && *pixel != clear)
        .collect();
    let error = small
        .iter()
        .zip(&reference)
        .map(|(pixel, truth)| [0, 1, 2].map(|c| f32::from(pixel[c]) - truth[c]))
        .collect();
    Frame {
        error,
        reference,
        inside: eroded(&drawn),
    }
}

fn measure(
    rigs: &mut [Rig; 2],
    device: &mut dyn IRenderDevice,
    piece: Piece,
    distance: f32,
) -> Seen {
    let mut sums = Sums::default();
    let mut before: Option<Frame> = None;
    let mut inside = 0;
    for frame in 0..FRAMES {
        let yaw = START_YAW + YAW_STEP * f32::from(u8::try_from(frame).unwrap_or(u8::MAX));
        let view = OrbitCamera::new(Vec3::ZERO, yaw, PITCH, distance);
        let now = frame_of(rigs, device, piece, view);
        sums.add_error(&now);
        if let Some(before) = &before {
            sums.add_change(before, &now);
        } else {
            inside = now.inside.iter().filter(|set| **set).count();
        }
        before = Some(now);
    }
    let rms = |sum: f64, n: u32| {
        if n == 0 {
            0.0
        } else {
            (sum / f64::from(n)).sqrt()
        }
    };
    Seen {
        inside,
        error: rms(sums.error, sums.errors),
        excess: rms(sums.excess, sums.changes),
        truth: rms(sums.truth, sums.changes),
    }
}

/// The four textures of a measurement: the checker as the renderer makes it (all levels), the checker
/// with one level, the smoothed checker with all levels and with one.
const TEXTURES: [&str; 4] = [
    "checker+chain",
    "checker 1 level",
    "smooth+chain",
    "smooth 1 level",
];

/// One piece at one distance measured with each of the four textures.
fn with_each(
    rigs: &mut [Rig; 2],
    device: &mut dyn IRenderDevice,
    textures: &[TextureId; 4],
    (mesh, scale): (u32, f32),
    distance: f32,
) -> [Seen; 4] {
    textures.map(|texture| {
        let piece = Piece {
            mesh,
            scale,
            texture,
        };
        measure(rigs, device, piece, distance)
    })
}

/// Every piece at every distance with each texture; `None` after saying why not when there is no
/// device.
fn all_pieces<D: Backend>(
    asset: &[u8],
    title: &'static str,
    variable: &str,
) -> Option<Vec<(&'static str, f32, [Seen; 4])>> {
    let _only = ONE_WINDOW
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut opened = match Opened::<D>::open_with(title) {
        Ok(opened) => opened,
        Err(RunError::NoDevice(reason)) => {
            assert!(
                !device_required(variable),
                "a device is required here but is not set up: {reason}"
            );
            eprintln!("not run: device not set up ({reason})");
            return None;
        }
        Err(other) => panic!("{other}"),
    };
    let token = opened.token.0;
    let device = &mut opened.device;
    let program = Program::parse(asset).unwrap_or_else(|e| panic!("{e:?}"));
    let surface = device
        .create_surface(SurfaceDesc {
            native_token: token,
            width: SIDE,
            height: SIDE,
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    let mut rigs = [
        Rig::new(device, surface, &program, SIDE),
        Rig::new(device, surface, &program, SIDE * SUPER),
    ];
    let smooth = smooth_checker();
    let textures = [
        rigs[0].renderer.texture(),
        texture_of(device, CHECKER_SIDE, &checker_pixels(), false),
        texture_of(device, SMOOTH_SIDE, &smooth, true),
        texture_of(device, SMOOTH_SIDE, &smooth, false),
    ];
    let mut rows = Vec::new();
    for (name, mesh, scale) in [
        ("sphere", SPHERE, 0.45),
        ("box", BOX, 0.45),
        ("capsule", CAPSULE, 1.0),
    ] {
        for distance in DISTANCES {
            let seen = with_each(&mut rigs, device, &textures, (mesh, scale), distance);
            rows.push((name, distance, seen));
        }
    }
    device.check().unwrap_or_else(|e| panic!("{e}"));
    Some(rows)
}

fn print(rows: &[(&'static str, f32, [Seen; 4])]) {
    for (name, distance, seen) in rows {
        eprint!(
            "{name:8} {distance:4} m inside {:5} true {:5.2}",
            seen[0].inside, seen[0].truth
        );
        for (label, one) in TEXTURES.iter().zip(seen) {
            eprint!(" | {label}: err {:5.2} exc {:5.2}", one.error, one.excess);
        }
        eprintln!();
    }
}

/// What the numbers of one piece at one distance must show (card 8-63; the measured values are in
/// the wiki). `seen` is in the order of [`TEXTURES`].
fn check(name: &str, distance: f32, seen: &[Seen; 4]) {
    let [checker, checker_level, smooth, _] = seen;
    let at = format!("{name} at {distance} m");
    assert!(
        checker.inside > 50,
        "{at}: only {} pixels inside",
        checker.inside
    );
    // The checker flickers: the change of its error is about twice the true change of the picture
    // (measured 1.9 to 2.2 times).
    assert!(
        checker.excess > 1.6 * checker.truth,
        "{at}: excess {} against true {}",
        checker.excess,
        checker.truth
    );
    // The chain of levels changes nothing: the texels are not minified at this window height.
    assert!(
        (checker.excess - checker_level.excess).abs() < 0.02 * checker.excess,
        "{at}: with the chain {} and without {}",
        checker.excess,
        checker_level.excess
    );
    // The same checker smoothed (linear magnification) has a small part of that excess (measured
    // 0.09 to 0.13 of it; what is left is of the size of the rounding of 8-bit colours).
    assert!(
        smooth.excess < 0.25 * checker.excess,
        "{at}: smooth excess {} against {}",
        smooth.excess,
        checker.excess
    );
}

fn check_all(rows: &[(&'static str, f32, [Seen; 4])]) {
    print(rows);
    for (name, distance, seen) in rows {
        check(name, *distance, seen);
    }
}

#[test]
fn the_pieces_flicker_from_the_nearest_magnification_and_not_from_missing_levels_on_the_gl_device()
{
    let title = "DuckEngine 8-63: pieces (GL)";
    if let Some(rows) = all_pieces::<GlDevice>(LIT_GLSL, title, "DUCK_REQUIRE_GL") {
        check_all(&rows);
    }
}

#[test]
fn the_pieces_flicker_from_the_nearest_magnification_and_not_from_missing_levels_on_the_vulkan_device()
 {
    let title = "DuckEngine 8-63: pieces (VK)";
    if let Some(rows) = all_pieces::<VulkanDevice>(LIT_SPIRV, title, "DUCK_REQUIRE_VK") {
        check_all(&rows);
    }
}
