//! The controls: keys and the pointer turned into the [`Requests`] of one frame.
//!
//! Arrow keys turn and lift the cannon, Q and E take power off and add it, Space or the primary
//! button fires, R starts the level again, N goes on to the next level once one is won, a drag with the secondary button orbits the camera, the
//! wheel zooms, Escape or closing the window ends the game.

use crate::aim::Aim;
use base::math::Vec2;
use input::{ActionId, ActionKind, Binding, Input, InputError, InputMap, KeyCode, KeyMap};
use platform::window::Event;

const PRIMARY: u8 = 0;
const SECONDARY: u8 = 1;

/// What the player asked for in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Requests {
    /// Start the level again.
    pub reset: bool,
    /// Go on to the next level (only a won level has one).
    pub next: bool,
    /// Fire the cannon.
    pub fire: bool,
    /// Turn to the left (positive) or right, as an axis from -1 to 1.
    pub turn: f32,
    /// Lift (positive) or lower, as an axis from -1 to 1.
    pub lift: f32,
    /// Add power (positive) or take it off, as an axis from -1 to 1.
    pub power: f32,
    /// Set the aim outright before anything else (a script or a replay, never the keys).
    pub aim_to: Option<Aim>,
    /// The pointer movement of a camera drag, pixels.
    pub orbit: Vec2,
    /// Wheel notches, forward positive.
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug)]
struct Actions {
    left: ActionId,
    right: ActionId,
    up: ActionId,
    down: ActionId,
    more: ActionId,
    less: ActionId,
    fire: ActionId,
    look: ActionId,
    zoom: ActionId,
    reset: ActionId,
    next: ActionId,
    quit: ActionId,
}

/// The input of the game.
#[derive(Clone, Debug)]
pub struct Controls {
    input: Input,
    actions: Actions,
    quit: bool,
}

fn build_map() -> Result<(InputMap, Actions), InputError> {
    let mut map = InputMap::new();
    let play = map.add_context("play")?;
    let mut button = |name: &str, binding: Binding| -> Result<ActionId, InputError> {
        let action = map.add_action(name, ActionKind::Button)?;
        map.bind(play, action, binding)?;
        Ok(action)
    };
    let left = button("left", Binding::Key(KeyCode::Left))?;
    let right = button("right", Binding::Key(KeyCode::Right))?;
    let up = button("up", Binding::Key(KeyCode::Up))?;
    let down = button("down", Binding::Key(KeyCode::Down))?;
    let more = button("more", Binding::Key(KeyCode::E))?;
    let less = button("less", Binding::Key(KeyCode::Q))?;
    let fire = button("fire", Binding::Key(KeyCode::Space))?;
    let reset = button("reset", Binding::Key(KeyCode::R))?;
    let next = button("next", Binding::Key(KeyCode::N))?;
    let quit = button("quit", Binding::Key(KeyCode::Escape))?;
    let look = button("look", Binding::MouseButton(SECONDARY))?;
    map.bind(play, fire, Binding::MouseButton(PRIMARY))?;
    let zoom = map.add_action("zoom", ActionKind::Axis)?;
    map.bind(play, zoom, Binding::scroll_y())?;
    let actions = Actions {
        left,
        right,
        up,
        down,
        more,
        less,
        fire,
        look,
        zoom,
        reset,
        next,
        quit,
    };
    Ok((map, actions))
}

impl Controls {
    /// The controls with their bindings, for the keyboard of this machine.
    ///
    /// # Errors
    /// [`InputError`] when the bindings cannot be made.
    pub fn new() -> Result<Self, InputError> {
        let (map, actions) = build_map()?;
        Ok(Self {
            input: Input::new(map, KeyMap::host()),
            actions,
            quit: false,
        })
    }

    /// Starts a frame: what was pressed since the last one is forgotten.
    pub fn begin_frame(&mut self) {
        self.input.begin_frame();
    }

    /// Takes in one window event.
    pub fn apply(&mut self, event: &Event) {
        self.input.apply(event);
    }

    /// Whether the player asked to leave (Escape, or the window was closed).
    #[must_use]
    pub fn quit(&self) -> bool {
        self.quit || self.input.quit_requested() || self.input.pressed(self.actions.quit)
    }

    /// An axis from two keys: the first held is positive, the second negative.
    fn pair(&self, positive: ActionId, negative: ActionId) -> f32 {
        f32::from(u8::from(self.input.held(positive)))
            - f32::from(u8::from(self.input.held(negative)))
    }

    /// The requests of this frame; call it after the events were applied.
    pub fn requests(&mut self) -> Requests {
        let actions = self.actions;
        self.quit |= self.input.pressed(actions.quit);
        let input = &self.input;
        Requests {
            reset: input.pressed(actions.reset),
            next: input.pressed(actions.next),
            fire: input.pressed(actions.fire),
            turn: self.pair(actions.left, actions.right),
            lift: self.pair(actions.up, actions.down),
            power: self.pair(actions.more, actions.less),
            aim_to: None,
            orbit: if input.held(actions.look) {
                input.pointer_delta()
            } else {
                Vec2::ZERO
            },
            zoom: input.axis(actions.zoom),
        }
    }
}

#[cfg(test)]
mod tests;
