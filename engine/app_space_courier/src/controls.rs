//! The controls: the keyboard turned into what the pilot asks for in one frame.
//!
//! Push (along the body axes of the astronaut: x forward, y up, z right): W and S forward and
//! back, Space and Left Shift up and down, D and A right and left. Turn: the Left and Right arrows
//! yaw, Up and Down pitch, E and Q roll. H switches the attitude hold on or off, R starts the
//! flight again, Escape or closing the window ends the game.

use crate::thrusters::Keys;
use input::{ActionId, ActionKind, Binding, Input, InputError, InputMap, KeyCode, KeyMap};
use platform::window::Event;

/// What the pilot asked for in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    /// The thruster keys held.
    pub keys: Keys,
    /// Start the flight again.
    pub reset: bool,
    /// Switch the attitude hold on or off.
    pub toggle_hold: bool,
}

/// A pair of keys: the first is positive, the second negative.
type Pair = (ActionId, ActionId);

#[derive(Clone, Copy, Debug)]
struct Actions {
    push: [Pair; 3],
    turn: [Pair; 3],
    hold: ActionId,
    reset: ActionId,
    quit: ActionId,
}

/// The input of the game.
#[derive(Clone, Debug)]
pub struct Controls {
    input: Input,
    actions: Actions,
    asked: bool,
}

/// The two keys of each axis, push then turn: (positive, negative) for x, y, z.
const PUSH_KEYS: [(KeyCode, KeyCode); 3] = [
    (KeyCode::W, KeyCode::S),
    (KeyCode::Space, KeyCode::LeftShift),
    (KeyCode::D, KeyCode::A),
];
const TURN_KEYS: [(KeyCode, KeyCode); 3] = [
    (KeyCode::E, KeyCode::Q),
    (KeyCode::Left, KeyCode::Right),
    (KeyCode::Up, KeyCode::Down),
];

fn build_map() -> Result<(InputMap, Actions), InputError> {
    let mut map = InputMap::new();
    let play = map.add_context("play")?;
    let mut button = |name: &str, key: KeyCode| -> Result<ActionId, InputError> {
        let action = map.add_action(name, ActionKind::Button)?;
        map.bind(play, action, Binding::Key(key))?;
        Ok(action)
    };
    let mut pair = |names: (&str, &str), keys: (KeyCode, KeyCode)| -> Result<Pair, InputError> {
        Ok((button(names.0, keys.0)?, button(names.1, keys.1)?))
    };
    let push = [
        pair(("forward", "back"), PUSH_KEYS[0])?,
        pair(("up", "down"), PUSH_KEYS[1])?,
        pair(("right", "left"), PUSH_KEYS[2])?,
    ];
    let turn = [
        pair(("roll right", "roll left"), TURN_KEYS[0])?,
        pair(("yaw left", "yaw right"), TURN_KEYS[1])?,
        pair(("pitch up", "pitch down"), TURN_KEYS[2])?,
    ];
    let actions = Actions {
        push,
        turn,
        hold: button("hold", KeyCode::H)?,
        reset: button("reset", KeyCode::R)?,
        quit: button("quit", KeyCode::Escape)?,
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
            asked: false,
        })
    }

    /// Starts a frame: what was pressed since the last one is forgotten (the request to leave is
    /// not).
    pub fn begin_frame(&mut self) {
        self.asked |= self.input.pressed(self.actions.quit);
        self.input.begin_frame();
    }

    /// Takes in one window event.
    pub fn apply(&mut self, event: &Event) {
        self.input.apply(event);
    }

    /// Whether the player asked to leave (Escape, or the window was closed). `asked` keeps an
    /// Escape of a frame that was cleared before it was read; `pressed` covers the frame the
    /// event came in.
    #[must_use]
    pub fn quit(&self) -> bool {
        self.asked || self.input.quit_requested() || self.input.pressed(self.actions.quit)
    }

    /// Whether a key is down, or was pressed and let go again within the frame (a tap still
    /// fires once).
    fn active(&self, action: ActionId) -> bool {
        self.input.held(action) || self.input.pressed(action)
    }

    /// An axis from two keys: the first is positive, the second negative, both cancel.
    fn axis(&self, (positive, negative): Pair) -> i8 {
        i8::from(self.active(positive)) - i8::from(self.active(negative))
    }

    /// The requests of this frame; call it after the events were applied and before
    /// [`Self::begin_frame`].
    #[must_use]
    pub fn requests(&self) -> Requests {
        let actions = self.actions;
        Requests {
            keys: Keys {
                push: actions.push.map(|pair| self.axis(pair)),
                turn: actions.turn.map(|pair| self.axis(pair)),
            },
            reset: self.input.pressed(actions.reset),
            toggle_hold: self.input.pressed(actions.hold),
        }
    }
}
