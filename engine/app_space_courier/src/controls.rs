//! The controls: the keyboard and the window, so far only the request to leave (Escape or closing
//! the window). The flight keys come with card S4c.

use input::{ActionId, ActionKind, Binding, Input, InputError, InputMap, KeyCode, KeyMap};
use platform::window::Event;

/// The input of the game.
#[derive(Clone, Debug)]
pub struct Controls {
    input: Input,
    quit: ActionId,
    asked: bool,
}

fn build_map() -> Result<(InputMap, ActionId), InputError> {
    let mut map = InputMap::new();
    let play = map.add_context("play")?;
    let quit = map.add_action("quit", ActionKind::Button)?;
    map.bind(play, quit, Binding::Key(KeyCode::Escape))?;
    Ok((map, quit))
}

impl Controls {
    /// The controls with their bindings, for the keyboard of this machine.
    ///
    /// # Errors
    /// [`InputError`] when the bindings cannot be made.
    pub fn new() -> Result<Self, InputError> {
        let (map, quit) = build_map()?;
        Ok(Self {
            input: Input::new(map, KeyMap::host()),
            quit,
            asked: false,
        })
    }

    /// Starts a frame: what was pressed since the last one is forgotten.
    pub fn begin_frame(&mut self) {
        self.asked |= self.input.pressed(self.quit);
        self.input.begin_frame();
    }

    /// Takes in one window event.
    pub fn apply(&mut self, event: &Event) {
        self.input.apply(event);
    }

    /// Whether the player asked to leave (Escape, or the window was closed).
    #[must_use]
    pub fn quit(&self) -> bool {
        self.asked || self.input.quit_requested() || self.input.pressed(self.quit)
    }
}
