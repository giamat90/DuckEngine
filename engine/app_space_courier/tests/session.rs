//! Card 9-167: the astronaut flight drawn on the Null render device: the scene, the camera, the
//! text, the demo flight, the command line.

use app_sandbox3d::renderer::LIT_GLSL;
use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::app::run_null;
use app_space_courier::cli::{
    Args, ArgsError, EXIT_FAILED, EXIT_NO_DEVICE, EXIT_OK, EXIT_USAGE, MAX_FRAMES, Report,
    RunError, execute,
};
use app_space_courier::controls::Controls;
use app_space_courier::demo;
use app_space_courier::eva::{Eva, GOAL, Outcome, Start};
use app_space_courier::hud::Glyphs;
use app_space_courier::session::{START_GAS, Session, Source};
use app_space_courier::view::{SCENE_OBJECTS, View, follow};
use assets::dshd::Program;
use base::alloc::{CountingAllocator, count_allocations};
use base::math::{Quat, Vec3};
use input::{KeyCode, KeyMap};
use platform::window::{Action, Event, WindowId};
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::ids::TextureId;
use render::null::NullDevice;
use std::alloc::System;
use std::fmt::Debug;
use std::sync::OnceLock;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

const VIEW: (u32, u32) = (800, 450);
/// The demo: 10 s of push, 18.5 s of coast, 10 s of brake, and a little more.
const DEMO_FRAMES: u32 = 2400;
/// The characters of the three lines of key hints (spaces left out).
const KEY_HINTS: usize = 14 + 12 + 15;

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

fn session(device: &mut NullDevice) -> Result<Session, String> {
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    }))?;
    let program = ok(Program::parse(LIT_GLSL))?;
    ok(Session::new(
        device,
        &program,
        (surface, VIEW),
        Source::Demo,
    ))
}

/// The demo run on the Null device, made once for the tests that read its report (2400 frames
/// take a while on a debug build).
fn demo_report() -> Result<Report, String> {
    static REPORT: OnceLock<Result<Report, String>> = OnceLock::new();
    REPORT.get_or_init(|| ok(run_null(DEMO_FRAMES))).clone()
}

/// The same keys on the flight alone, with no drawing.
fn bare_flight(steps: u32) -> Result<Eva, String> {
    let mut eva = ok(Eva::new(&Start {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        gas: START_GAS,
    }))?;
    for step in 0..steps {
        ok(eva.step(demo::keys(step)))?;
    }
    Ok(eva)
}

/// A view with glyphs, on no device.
fn view() -> Result<View, String> {
    let texture = TextureId::from_raw(0, 1);
    let mut view = ok(View::new(texture, VIEW))?;
    view.set_glyphs(Glyphs {
        first_mesh: 0,
        texture,
    });
    Ok(view)
}

#[test]
fn the_demo_flight_on_the_null_device_delivers_the_parcel() -> Result<(), String> {
    let report = demo_report()?;
    assert_eq!(report.frames, DEMO_FRAMES);
    assert_eq!(report.flight, Outcome::Delivered);
    assert!(
        report.gas > 0.0 && report.gas < START_GAS,
        "gas {}",
        report.gas
    );
    Ok(())
}

#[test]
fn the_hash_of_the_drawn_demo_is_the_hash_of_the_flight_alone_every_time() -> Result<(), String> {
    // Drawing changes nothing in the physics, and the same keys give the same hash.
    let drawn = demo_report()?;
    assert_eq!(drawn.state_hash, bare_flight(DEMO_FRAMES)?.state_hash());
    assert_eq!(
        bare_flight(DEMO_FRAMES)?.state_hash(),
        bare_flight(DEMO_FRAMES)?.state_hash()
    );
    Ok(())
}

#[test]
fn a_frame_draws_the_astronaut_the_dock_the_marker_and_the_beacons_and_the_text()
-> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    assert_eq!(ok(session.frame(&mut device, STEP_TICKS))?, 1);
    let scene = session.view().scene();
    // The astronaut is a body, a pack and a visor; then the dock, four marker spheres, 12 beacons.
    assert_eq!(scene.instances().len(), 3 + 1 + 4 + 12);
    assert!(scene.instances().len() <= SCENE_OBJECTS);
    let overlay = session.view().overlay().ok_or("no overlay")?;
    // "GAS 12.0 HOLD", "SPEED 0.00", "GOAL 19.0": each character and its shadow, spaces left out.
    assert_eq!(overlay.instances().len(), 2 * (11 + 9 + 8 + KEY_HINTS));
    Ok(())
}

#[test]
fn the_text_says_how_the_flight_ended() -> Result<(), String> {
    let mut view = view()?;
    let mut flying = bare_flight(1)?;
    view.update(&flying);
    let first = view.overlay().ok_or("no overlay")?.instances().len();
    assert_eq!(first, 2 * (11 + 9 + 8 + KEY_HINTS));
    flying = bare_flight(DEMO_FRAMES)?;
    assert_eq!(flying.outcome(), Outcome::Delivered);
    view.update(&flying);
    // "GAS 9.1 HOLD", "SPEED 0.00", "DELIVERED".
    let last = view.overlay().ok_or("no overlay")?.instances().len();
    assert_eq!(last, 2 * (10 + 9 + 9 + KEY_HINTS));
    Ok(())
}

#[test]
fn the_camera_is_behind_and_above_the_astronaut_and_turns_with_it() {
    let camera = follow(Vec3::new(5.0, 1.0, 0.0), Quat::IDENTITY, 1.5);
    assert!((camera.up - Vec3::new(0.0, 1.0, 0.0)).length() < 1.0e-6);
    assert!(camera.position.x < 5.0 - 4.0 && camera.position.y > 1.0);
    assert!(camera.target.x > 5.0);
    let turned = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::FRAC_PI_2)
        .unwrap_or(Quat::IDENTITY);
    let camera = follow(Vec3::ZERO, turned, 1.5);
    // Turned a quarter about z, "forward" is world +y, so the camera sits at -y.
    assert!(
        camera.position.y < -4.0 && camera.position.x.abs() < 2.0,
        "{:?}",
        camera.position
    );
    assert!((camera.aspect - 1.5).abs() < f32::EPSILON);
}

#[test]
fn the_marker_is_at_the_goal_of_the_flight() -> Result<(), String> {
    let mut view = view()?;
    view.update(&bare_flight(1)?);
    let near_goal = view
        .scene()
        .instances()
        .iter()
        .filter(|i| {
            let at = Vec3::new(i.model.cols[3].x, i.model.cols[3].y, i.model.cols[3].z);
            (at - GOAL).length() < 1.0
        })
        .count();
    assert_eq!(near_goal, 4);
    Ok(())
}

#[test]
fn a_resize_follows_the_view_and_a_zero_side_is_refused() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    ok(session.resize(&mut device, (400, 400)))?;
    assert_eq!(session.size(), (400, 400));
    assert!((session.view().scene().camera().aspect - 1.0).abs() < 1.0e-6);
    assert!(session.resize(&mut device, (0, 400)).is_err());
    Ok(())
}

#[test]
fn closing_the_window_or_escape_asks_to_leave() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    assert!(!controls.quit());
    controls.apply(&Event::CloseRequested {
        window: WindowId::from_raw(0, 0),
    });
    assert!(controls.quit());
    Ok(())
}

#[test]
fn escape_asks_to_leave_and_the_request_survives_the_end_of_the_frame() -> Result<(), String> {
    let scancode = (0..=0x1FF)
        .find(|code| KeyMap::host().key(*code) == Some(KeyCode::Escape))
        .ok_or("no escape key")?;
    let mut controls = ok(Controls::new())?;
    controls.begin_frame();
    controls.apply(&Event::Key {
        window: WindowId::from_raw(0, 0),
        scancode,
        action: Action::Press,
        mods: 0,
    });
    assert!(controls.quit());
    // A frame that is not drawn forgets its events, but not that the player asked to leave.
    controls.begin_frame();
    assert!(controls.quit());
    Ok(())
}

#[test]
fn the_exit_codes_follow_the_error_and_the_frames_have_an_upper_bound() {
    let no_device = execute(words(&[]), |_| {
        Err(RunError::NoDevice("no display".to_owned()))
    });
    assert_eq!(no_device.code, EXIT_NO_DEVICE);
    let failed = execute(words(&[]), |_| Err(RunError::Failed("boom".to_owned())));
    assert_eq!(failed.code, EXIT_FAILED);
    let too_many = (MAX_FRAMES + 1).to_string();
    assert_eq!(
        Args::parse(words(&["--frames", &too_many])),
        Err(ArgsError::BadValue(too_many))
    );
    assert!(Args::parse(words(&["--frames", &MAX_FRAMES.to_string()])).is_ok());
}

#[test]
fn the_text_of_the_end_of_the_flight_makes_no_allocator_call() -> Result<(), String> {
    let mut view = view()?;
    let delivered = bare_flight(DEMO_FRAMES)?;
    view.update(&delivered);
    let ((), counts) = count_allocations(|| view.update(&delivered));
    assert_eq!(counts.calls(), 0);
    let dry = ok(Eva::new(&Start {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        gas: 0.0,
    }))?;
    assert_eq!(dry.outcome(), Outcome::Lost);
    let ((), counts) = count_allocations(|| view.update(&dry));
    assert_eq!(counts.calls(), 0);
    Ok(())
}

#[test]
fn the_command_line_is_read_and_refused() {
    assert_eq!(Args::parse(words(&[])), Ok(Args::default()));
    assert_eq!(
        Args::parse(words(&["--null", "--frames", "5"])),
        Ok(Args {
            frames: Some(5),
            null: true,
            ..Args::default()
        })
    );
    assert_eq!(
        Args::parse(words(&["--null"])),
        Err(ArgsError::NullNeedsFrames)
    );
    assert_eq!(
        Args::parse(words(&["--null", "--vulkan", "--frames", "3"])),
        Err(ArgsError::VulkanWithNull)
    );
    assert_eq!(
        Args::parse(words(&["--frames"])),
        Err(ArgsError::MissingValue)
    );
    assert_eq!(
        Args::parse(words(&["--frames", "0"])),
        Err(ArgsError::BadValue("0".to_owned()))
    );
    assert_eq!(
        Args::parse(words(&["--demo"])),
        Ok(Args {
            demo: true,
            ..Args::default()
        })
    );
    assert_eq!(
        Args::parse(words(&["--fly"])),
        Err(ArgsError::Unknown("--fly".to_owned()))
    );
}

#[test]
fn execute_turns_a_report_into_a_message_and_a_bad_line_into_a_usage_error() {
    let done = execute(words(&["--frames", "4"]), |args| {
        assert_eq!(args.frames, Some(4));
        Ok(Report {
            frames: 4,
            state_hash: 0xAB,
            mean_cpu_ms: 1.5,
            flight: Outcome::Flying,
            gas: 11.0,
            verdict: None,
            delivery: None,
        })
    });
    assert_eq!(done.code, EXIT_OK);
    assert!(done.message.contains("drew 4 frames"), "{}", done.message);
    let refused = execute(words(&["--bogus"]), |_| unreachable_run());
    assert_eq!(refused.code, EXIT_USAGE);
}

fn unreachable_run() -> Result<Report, RunError> {
    Err(RunError::Failed("run must not be called".to_owned()))
}

#[test]
fn every_frame_of_the_demo_with_the_renderer_makes_no_allocator_call() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    ok(session.frame(&mut device, STEP_TICKS))?;
    for frame in 1..300 {
        let (result, counts) = count_allocations(|| session.frame(&mut device, STEP_TICKS));
        ok(result)?;
        assert_eq!(counts.calls(), 0, "frame {frame}");
    }
    assert_eq!(session.steps(), 300);
    Ok(())
}
