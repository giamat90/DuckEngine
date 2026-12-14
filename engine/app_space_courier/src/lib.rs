//! Layer 4 game (cards 9-166 and 9-167, S4a and S4b of the space courier game, design note
//! `space-courier-game-v0`): the astronaut flight over one `physics::d3` body in zero gravity,
//! pushed and turned by thrusters that fire for a share of each step, with a gas tank, an
//! automatic attitude hold and a dock to deliver a parcel to; and its picture: a lit scene drawn
//! through the render port with a third-person camera and a text overlay. The parts that decide
//! what happens are plain code over a render device passed in as a trait object, so the tests run
//! the whole game on the Null device. The renderer is that of `app_sandbox3d`; the text overlay
//! is copied from `app_demolition` (choice C6a of the note).

pub mod app;
pub mod bodies;
pub mod cli;
pub mod clock;
pub mod controls;
pub mod delivery;
pub mod demo;
pub mod ephemeris;
pub mod eva;
pub mod font;
pub mod game;
pub mod game_text;
pub mod hold;
pub mod hud;
pub mod imagery;
pub mod map;
pub mod planner;
pub mod recording;
pub mod replay;
pub mod session;
pub mod thrusters;
pub mod view;
