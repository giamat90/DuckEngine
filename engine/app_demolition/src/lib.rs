//! Layer 4 game (card 9-144, W2 of the demolition game, design note `demolition-game-v0`): a tower
//! of 300 boxes, a cannon that is aimed and fired, reset and an orbit camera. The parts that
//! decide what happens are plain code over a render device passed in as a trait object, so the
//! tests run the whole game on the Null device. The renderer, the orbit camera and the mesh numbers
//! are those of `app_sandbox3d`.

pub mod aim;
pub mod app;
pub mod cannon;
pub mod cli;
pub mod controls;
pub mod font;
pub mod game;
pub mod guide;
pub mod hud;
pub mod impact;
pub mod level;
pub mod pendulum;
pub mod replay;
pub mod script;
pub mod session;
pub mod sound;
