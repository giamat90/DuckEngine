use super::*;
use platform::window::{Action, WindowId};

fn window() -> WindowId {
    WindowId::from_raw(0, 0)
}

fn scancode(key: KeyCode) -> u32 {
    (0..=0x1FF)
        .find(|code| KeyMap::host().key(*code) == Some(key))
        .unwrap_or(u32::MAX)
}

fn key(key: KeyCode, action: Action) -> Event {
    Event::Key {
        window: window(),
        scancode: scancode(key),
        action,
        mods: 0,
    }
}

fn press(code: KeyCode) -> Event {
    key(code, Action::Press)
}

fn button(button: u8, action: Action) -> Event {
    Event::MouseButton {
        window: window(),
        button,
        action,
    }
}

fn motion(x: f32, y: f32) -> Event {
    Event::MouseMove {
        window: window(),
        x,
        y,
    }
}

fn frame(controls: &mut Controls, events: &[Event]) -> Requests {
    controls.begin_frame();
    for event in events {
        controls.apply(event);
    }
    controls.requests()
}

fn controls() -> Controls {
    Controls::new().unwrap_or_else(|e| unreachable!("{e:?}"))
}

#[test]
fn a_quiet_frame_asks_for_nothing() {
    assert_eq!(frame(&mut controls(), &[]), Requests::default());
}

#[test]
fn space_and_the_primary_button_fire() {
    let mut controls = controls();
    assert!(frame(&mut controls, &[press(KeyCode::Space)]).fire);
    assert!(
        !frame(&mut controls, &[]).fire,
        "a press counts for one frame"
    );
    assert!(frame(&mut controls, &[button(0, Action::Press)]).fire);
}

#[test]
fn r_resets_for_one_frame() {
    let mut controls = controls();
    assert!(frame(&mut controls, &[press(KeyCode::R)]).reset);
    assert!(!frame(&mut controls, &[]).reset);
}

#[test]
fn the_arrows_turn_and_lift_while_held() {
    let mut controls = controls();
    let held = frame(&mut controls, &[press(KeyCode::Left), press(KeyCode::Up)]);
    assert!((held.turn - 1.0).abs() < f32::EPSILON && (held.lift - 1.0).abs() < f32::EPSILON);
    let still = frame(&mut controls, &[]);
    assert!(
        (still.turn - 1.0).abs() < f32::EPSILON,
        "a held key keeps asking"
    );
    let released = frame(
        &mut controls,
        &[
            key(KeyCode::Left, Action::Release),
            key(KeyCode::Up, Action::Release),
        ],
    );
    assert!(released.turn.abs() < f32::EPSILON && released.lift.abs() < f32::EPSILON);
    let right_down = frame(
        &mut controls,
        &[press(KeyCode::Right), press(KeyCode::Down)],
    );
    assert!(
        (right_down.turn + 1.0).abs() < f32::EPSILON
            && (right_down.lift + 1.0).abs() < f32::EPSILON
    );
}

#[test]
fn opposite_keys_cancel() {
    let mut controls = controls();
    let both = frame(
        &mut controls,
        &[press(KeyCode::Left), press(KeyCode::Right)],
    );
    assert!(both.turn.abs() < f32::EPSILON);
}

#[test]
fn e_adds_power_and_q_takes_it_off() {
    let mut controls = controls();
    assert!((frame(&mut controls, &[press(KeyCode::E)]).power - 1.0).abs() < f32::EPSILON);
    let mut controls = self::controls();
    assert!((frame(&mut controls, &[press(KeyCode::Q)]).power + 1.0).abs() < f32::EPSILON);
}

#[test]
fn a_secondary_drag_orbits_and_a_free_move_does_not() {
    let mut controls = controls();
    let free = frame(&mut controls, &[motion(10.0, 10.0), motion(30.0, 25.0)]);
    assert_eq!(free.orbit, Vec2::ZERO);
    let _ = frame(&mut controls, &[button(1, Action::Press)]);
    let drag = frame(&mut controls, &[motion(40.0, 30.0)]);
    assert!(drag.orbit != Vec2::ZERO);
}

#[test]
fn escape_and_a_closed_window_quit() {
    let mut controls = controls();
    assert!(!controls.quit());
    let _ = frame(&mut controls, &[press(KeyCode::Escape)]);
    assert!(controls.quit());
    let mut closed = self::controls();
    closed.apply(&Event::CloseRequested { window: window() });
    assert!(closed.quit());
}
