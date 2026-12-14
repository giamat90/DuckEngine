//! Card 9-171: the map view and the time compression. The bodies and their scaled stand-ins, the
//! game clock, the keys, and the session switching between the flight and the map on the Null
//! device.

use app_sandbox3d::renderer::LIT_GLSL;
use app_sandbox3d::sandbox::STEP_TICKS;
use app_space_courier::bodies::{AU, Body, Vec3d, place_distance, position, ship, stand_in};
use app_space_courier::clock::{GameClock, LEVELS};
use app_space_courier::controls::Controls;
use app_space_courier::replay::Replay;
use app_space_courier::session::{Mode, Session, Source};
use assets::dshd::Program;
use base::alloc::{CountingAllocator, count_allocations};
use input::{KeyCode, KeyMap};
use platform::window::{Action, Event, WindowId};
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::null::NullDevice;
use std::alloc::System;
use std::fmt::Debug;

#[global_allocator]
static ALLOCATOR: CountingAllocator<System> = CountingAllocator::new(System);

const VIEW: (u32, u32) = (800, 450);
/// One frame of the Null device, in seconds.
const FRAME_SECONDS: f64 = 0.016_666_667;
const DAY: f64 = 86_400.0;

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

fn near(a: f64, b: f64, relative: f64) -> bool {
    (a - b).abs() <= relative * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}

// ---- the bodies ----

#[test]
fn the_sun_stays_at_the_origin_and_the_planets_keep_their_orbit_radius() {
    for days in [0.0, 1.0, 100.0, 365.0, 1000.0] {
        let t = days * DAY;
        assert!(position(Body::Sun, t).length() < f64::MIN_POSITIVE);
        assert!(
            near(position(Body::Earth, t).length(), AU, 1.0e-9),
            "{days}"
        );
        assert!(
            near(position(Body::Mars, t).length(), 1.524 * AU, 1.0e-9),
            "{days}"
        );
        // The ecliptic is the x-z plane of the scene (y is up).
        assert!(position(Body::Earth, t).y.abs() < 1.0e-6);
        assert!(position(Body::Mars, t).y.abs() < 1.0e-6);
        assert!(position(Body::Moon, t).y.abs() < 1.0e-6);
    }
}

#[test]
fn the_moon_circles_the_earth_at_its_distance_in_its_period() {
    for days in [0.0, 3.3, 10.0, 200.0] {
        let t = days * DAY;
        let from_earth = position(Body::Moon, t).minus(position(Body::Earth, t));
        assert!(near(from_earth.length(), 3.844e8, 1.0e-9), "{days}");
    }
    let period = Body::Moon.period();
    assert!(near(period / DAY, 27.321_661, 1.0e-6));
    let from_earth = |t: f64| position(Body::Moon, t).minus(position(Body::Earth, t));
    let (a, b) = (from_earth(5.0e5), from_earth(5.0e5 + period));
    assert!(a.minus(b).length() < 1.0e3, "{}", a.minus(b).length());
}

#[test]
fn a_planet_is_back_after_its_period_and_not_before() {
    for body in [Body::Earth, Body::Mars] {
        let (start, later) = (position(body, 0.0), position(body, body.period()));
        assert!(start.minus(later).length() < 1.0e3, "{body:?}");
        let half = position(body, body.period() / 2.0);
        assert!(start.minus(half).length() > AU, "{body:?}");
    }
    assert!(near(Body::Earth.period() / DAY, 365.256, 1.0e-6));
    assert!(near(Body::Mars.period() / DAY, 686.98, 1.0e-6));
}

#[test]
fn earth_and_mars_come_as_close_as_half_an_au_and_as_far_as_two_and_a_half() {
    let (mut least, mut most) = (f64::MAX, 0.0_f64);
    for day in 0..3000 {
        let t = f64::from(day) * DAY;
        let d = position(Body::Earth, t)
            .minus(position(Body::Mars, t))
            .length()
            / AU;
        least = least.min(d);
        most = most.max(d);
    }
    assert!((0.524..0.56).contains(&least), "{least}");
    assert!((2.49..=2.524 + 1.0e-9).contains(&most), "{most}");
}

#[test]
fn the_ship_stays_with_the_earth_near_it() {
    for days in [0.0, 50.0, 300.0] {
        let t = days * DAY;
        let d = ship(t).minus(position(Body::Earth, t)).length();
        assert!(near(d, 5.0e7, 1.0e-9), "{d}");
    }
}

// ---- the stand-ins ----

fn unit(v: Vec3d) -> Vec3d {
    let l = v.length();
    Vec3d::new(v.x / l, v.y / l, v.z / l)
}

fn length32(v: base::math::Vec3) -> f64 {
    f64::from(v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

#[test]
fn a_stand_in_lies_on_the_line_to_the_body_and_has_its_exact_angular_size() -> Result<(), String> {
    for days in [0.0, 40.0, 400.0] {
        let t = days * DAY;
        let eye = ship(t);
        for body in Body::ALL {
            let to = position(body, t).minus(eye);
            let s = stand_in(eye, body, t).ok_or("inside the body")?;
            let (u, p) = (unit(to), s.position);
            let place = length32(p);
            assert!((f64::from(p.x) / place - u.x).abs() < 1.0e-6, "{body:?} x");
            assert!((f64::from(p.y) / place - u.y).abs() < 1.0e-6, "{body:?} y");
            assert!((f64::from(p.z) / place - u.z).abs() < 1.0e-6, "{body:?} z");
            // The sine of the angular radius is radius over distance for the body and for the
            // stand-in.
            let truth = body.radius() / to.length();
            let drawn = f64::from(s.radius) / place;
            assert!(
                near(truth, drawn, 1.0e-5),
                "{body:?}: {truth} against {drawn}"
            );
            assert!(near(place, place_distance(to.length()), 1.0e-5), "{body:?}");
        }
    }
    Ok(())
}

#[test]
fn nearer_bodies_are_drawn_nearer() -> Result<(), String> {
    for days in [0.0, 100.0, 380.0, 700.0] {
        let t = days * DAY;
        let eye = ship(t);
        let mut seen = Vec::new();
        for body in Body::ALL {
            let s = stand_in(eye, body, t).ok_or("inside the body")?;
            seen.push((position(body, t).minus(eye).length(), length32(s.position)));
        }
        for (a, b) in seen.iter().flat_map(|a| seen.iter().map(move |b| (a, b))) {
            assert_eq!(a.0 < b.0, a.1 < b.1, "{seen:?}");
        }
    }
    Ok(())
}

#[test]
fn the_stand_in_keeps_its_precision_far_from_the_origin() -> Result<(), String> {
    // An eye a thousand AU out, and another a million km to the side of it: the Earth must show
    // in places that differ by the angle between them (about 6.7e-4 units at 100), which f32
    // positions measured from the origin could not resolve.
    let eye = Vec3d::new(1.0e3 * AU, 0.0, 0.0);
    let one = stand_in(eye, Body::Earth, 0.0).ok_or("inside")?;
    let other = stand_in(Vec3d::new(1.0e3 * AU, 0.0, 1.0e9), Body::Earth, 0.0).ok_or("inside")?;
    let shift = f64::from(one.position.z - other.position.z);
    assert!(near(shift, 100.0 * 1.0e9 / (1.0e3 * AU), 2.0e-2), "{shift}");
    assert!(one.radius > 0.0 && one.radius.is_finite());
    assert!(length32(one.position) > 49.0 && length32(one.position) <= 100.0);
    Ok(())
}

#[test]
fn an_eye_inside_a_body_gets_no_stand_in() {
    let at_earth = position(Body::Earth, 0.0);
    assert!(stand_in(at_earth, Body::Earth, 0.0).is_none());
    let inside = Vec3d::new(at_earth.x + 1.0e6, at_earth.y, at_earth.z);
    assert!(stand_in(inside, Body::Earth, 0.0).is_none());
    assert!(stand_in(ship(0.0), Body::Earth, f64::NAN).is_none());
}

// ---- the clock ----

#[test]
fn the_clock_runs_at_the_chosen_rate_and_refuses_what_makes_no_sense() {
    assert!(
        LEVELS
            .iter()
            .zip([1.0, 60.0, 3600.0, 86_400.0, 604_800.0])
            .all(|(a, b)| near(*a, b, 1e-12))
    );
    let mut clock = GameClock::new();
    assert!(near(clock.rate(), 1.0, 1e-12) && clock.seconds().abs() < 1e-12);
    clock.advance(2.0);
    assert!(near(clock.seconds(), 2.0, 1.0e-12));
    assert!(clock.set_level(3));
    assert!(near(clock.rate(), 86_400.0, 1e-12));
    clock.advance(1.0);
    assert!(near(clock.days(), 1.0 + 2.0 / DAY, 1.0e-9));
    assert!(!clock.set_level(5));
    assert!(
        near(clock.rate(), 86_400.0, 1e-12),
        "a level that is not there changes nothing"
    );
    let before = clock.seconds();
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        clock.advance(bad);
    }
    assert!(near(clock.seconds(), before, 1e-15));
}

// ---- the keys ----

fn key(code: KeyCode, action: Action) -> Event {
    let scancode = (0..=0x1FF)
        .find(|n| KeyMap::host().key(*n) == Some(code))
        .unwrap_or(u32::MAX);
    Event::Key {
        window: WindowId::from_raw(0, 0),
        scancode,
        action,
        mods: 0,
    }
}

fn down(code: KeyCode) -> Event {
    key(code, Action::Press)
}

fn up(code: KeyCode) -> Event {
    key(code, Action::Release)
}

#[test]
fn m_digits_and_tab_are_the_keys_of_the_map() -> Result<(), String> {
    let mut controls = ok(Controls::new())?;
    controls.begin_frame();
    controls.apply(&down(KeyCode::M));
    controls.apply(&down(KeyCode::Tab));
    controls.apply(&down(KeyCode::Digit3));
    let first = controls.requests();
    assert!(first.map.toggle && first.map.next_focus);
    assert_eq!(first.map.compression, Some(2));
    controls.begin_frame();
    let second = controls.requests();
    assert!(!second.map.toggle && !second.map.next_focus);
    assert_eq!(second.map.compression, None, "pressed once, not held");
    for (n, code) in [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
    ]
    .into_iter()
    .enumerate()
    {
        controls.begin_frame();
        controls.apply(&up(KeyCode::Digit3));
        controls.apply(&down(code));
        assert_eq!(controls.requests().map.compression, Some(n));
        controls.apply(&up(code));
    }
    Ok(())
}

// ---- the session ----

fn session(device: &mut NullDevice, source: Source) -> Result<Session, String> {
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    }))?;
    let program = ok(Program::parse(LIT_GLSL))?;
    ok(Session::new(device, &program, (surface, VIEW), source))
}

fn frame(device: &mut NullDevice, session: &mut Session, events: &[Event]) -> Result<(), String> {
    for event in events {
        session.apply(event);
    }
    ok(session.frame(device, STEP_TICKS))?;
    Ok(())
}

fn frames(device: &mut NullDevice, session: &mut Session, n: u32) -> Result<(), String> {
    for _ in 0..n {
        frame(device, session, &[])?;
    }
    Ok(())
}

#[test]
fn m_switches_to_the_map_and_back_and_the_flight_waits() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    assert_eq!(s.mode(), Mode::Flight);
    frame(&mut device, &mut s, &[down(KeyCode::W)])?;
    frames(&mut device, &mut s, 29)?;
    assert_eq!(s.steps(), 30);
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    assert_eq!(s.mode(), Mode::Map);
    let steps = s.steps();
    frame(&mut device, &mut s, &[up(KeyCode::M)])?;
    frames(&mut device, &mut s, 98)?;
    assert_eq!(s.steps(), steps, "the flight does not run in the map");
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    assert_eq!(s.mode(), Mode::Flight);
    assert_eq!(
        s.steps(),
        steps + 1,
        "the frame that comes back runs a step"
    );
    Ok(())
}

#[test]
fn a_flight_with_a_map_interlude_ends_where_the_same_flight_without_it_ends() -> Result<(), String>
{
    let mut device = NullDevice::with_capacity(1024);
    let mut with_map = session(&mut device, Source::Player)?;
    frame(&mut device, &mut with_map, &[down(KeyCode::W)])?;
    frames(&mut device, &mut with_map, 29)?;
    frame(
        &mut device,
        &mut with_map,
        &[down(KeyCode::M), up(KeyCode::M)],
    )?;
    frames(&mut device, &mut with_map, 100)?;
    frame(&mut device, &mut with_map, &[down(KeyCode::M)])?;
    frames(&mut device, &mut with_map, 29)?;
    let steps = with_map.steps();
    let mut other = NullDevice::with_capacity(1024);
    let mut straight = session(&mut other, Source::Player)?;
    frame(&mut other, &mut straight, &[down(KeyCode::W)])?;
    frames(&mut other, &mut straight, steps - 1)?;
    assert_eq!(straight.steps(), steps);
    assert_eq!(with_map.eva().state_hash(), straight.eva().state_hash());
    // And it replays: the map left no trace in the recording.
    let replay: Replay = with_map.recorded().ok_or("not recorded")?;
    let mut third = NullDevice::with_capacity(1024);
    let mut again = session(&mut third, Source::Player)?;
    ok(again.start_replay(replay))?;
    while !again.replay_finished() {
        frame(&mut third, &mut again, &[])?;
    }
    assert!(again.verdict().ok_or("no verdict")?.agrees());
    Ok(())
}

#[test]
fn the_game_clock_runs_in_the_map_at_the_rate_of_the_key() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    frame(
        &mut device,
        &mut s,
        &[up(KeyCode::M), down(KeyCode::Digit4)],
    )?;
    frames(&mut device, &mut s, 58)?;
    // The first frame ran at 1x, the other 59 at one day a second.
    let expected = FRAME_SECONDS * (1.0 + 59.0 * 86_400.0);
    assert!(
        near(s.map().clock().seconds(), expected, 1.0e-6),
        "{}",
        s.map().clock().seconds()
    );
    assert!(near(s.map().clock().rate(), 86_400.0, 1e-12));
    Ok(())
}

fn direction_to(s: &Session, body: Body) -> Vec3d {
    let t = s.map().clock().seconds();
    unit(position(body, t).minus(ship(t)))
}

fn looked_at(s: &Session) -> Vec3d {
    let camera = s.view().scene().camera();
    let d = camera.target - camera.position;
    unit(Vec3d::new(f64::from(d.x), f64::from(d.y), f64::from(d.z)))
}

#[test]
fn tab_cycles_the_focus_and_the_camera_looks_at_it() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    let mut seen = Vec::new();
    for _ in 0..5 {
        let (want, got) = (direction_to(&s, s.map().focus()), looked_at(&s));
        assert!((want.x - got.x).abs() < 1.0e-5, "{:?}", s.map().focus());
        assert!((want.y - got.y).abs() < 1.0e-5, "{:?}", s.map().focus());
        assert!((want.z - got.z).abs() < 1.0e-5, "{:?}", s.map().focus());
        seen.push(s.map().focus());
        frame(&mut device, &mut s, &[down(KeyCode::Tab)])?;
        frame(&mut device, &mut s, &[up(KeyCode::Tab)])?;
    }
    assert_eq!(
        seen,
        vec![Body::Earth, Body::Moon, Body::Mars, Body::Sun, Body::Earth]
    );
    assert_eq!(s.view().scene().camera().position, base::math::Vec3::ZERO);
    Ok(())
}

#[test]
fn the_map_draws_four_stand_ins_a_marker_on_each_small_one_and_the_text() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    // The Earth fills the view, so only the Sun, the Moon and Mars get a marker.
    assert_eq!(s.view().scene().instances().len(), 7);
    let text = s.view().overlay().ok_or("no overlay")?.instances().len();
    assert!(text > 40, "{text} glyph quads of text");
    Ok(())
}

#[test]
fn the_light_travels_from_the_sun_to_the_ship() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    let to_sun = direction_to(&s, Body::Sun);
    let light = s.view().scene().light().direction;
    let along = to_sun.x * f64::from(light.x)
        + to_sun.y * f64::from(light.y)
        + to_sun.z * f64::from(light.z);
    assert!(
        along < -0.999,
        "{along}: the light must come from the Sun's side"
    );
    Ok(())
}

#[test]
fn the_same_keys_draw_the_same_map() -> Result<(), String> {
    let mut drawn = Vec::new();
    for _ in 0..2 {
        let mut device = NullDevice::with_capacity(1024);
        let mut s = session(&mut device, Source::Player)?;
        frame(&mut device, &mut s, &[down(KeyCode::M)])?;
        frame(
            &mut device,
            &mut s,
            &[up(KeyCode::M), down(KeyCode::Digit5)],
        )?;
        frames(&mut device, &mut s, 30)?;
        frame(&mut device, &mut s, &[down(KeyCode::Tab)])?;
        drawn.push((
            s.view().scene().instances().to_vec(),
            s.view().overlay().map(|o| o.instances().to_vec()),
        ));
    }
    assert_eq!(drawn[0], drawn[1]);
    Ok(())
}

#[test]
fn a_frame_of_the_map_makes_no_allocator_call() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut s = session(&mut device, Source::Player)?;
    frame(&mut device, &mut s, &[down(KeyCode::M)])?;
    frame(
        &mut device,
        &mut s,
        &[up(KeyCode::M), down(KeyCode::Digit4)],
    )?;
    for n in 0..120 {
        let (result, counts) = count_allocations(|| s.frame(&mut device, STEP_TICKS));
        ok(result)?;
        assert_eq!(counts.calls(), 0, "frame {n}");
    }
    Ok(())
}
