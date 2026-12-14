//! Layer 4 game (card 9-166, S4a of the space courier game, design note `space-courier-game-v0`):
//! the headless core of the astronaut flight. One `physics::d3` body in zero gravity, pushed and
//! turned by thrusters that fire for a share of each step, a gas tank, an automatic attitude hold
//! and a dock to deliver a parcel to. No window and no render in this card.

pub mod eva;
pub mod hold;
pub mod thrusters;
