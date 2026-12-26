//! Marbles, the game: glass marbles raced over a toy-box course, by one player with their own
//! hands or by up to eight in a room, a phone each, on one big screen. The simulation runs in
//! numbered ticks fed by small whole-number commands (`sim`), so the same commands give the same
//! run on every machine.
//!
//! - `course`: Timber Run, as data: roads, rails, pegs, the hammer, checkpoints, the finish.
//! - `sim`: the marble on the course, one tick at a time.
//! - `bench`: what saving, restoring and replaying the simulation costs on this device.
//! - `hands`: tilt, stick, swipe, keys and gamepad, each turned into the same push and button.
//! - `run`: the session around the simulation: choosing, playing, finishing, best times; a seat
//!   for each player.
//! - `party`: phones as controllers, the big screen's end; `controller`: the phone's; `wire`: what
//!   they say to each other. `lobby`: the big screen while they gather.
//! - `look`: the 3D picture of a run. `signs`: the solid lettering and buttons over it. `hud`:
//!   where the buttons are, and the small print. `pad`: a phone as the controller. `view`: the
//!   widget, and which of these a screen shows.

pub mod bench;
pub mod controller;
pub mod course;
pub mod hands;
mod hud;
mod lobby;
pub mod look;
pub mod pad;
pub mod party;
pub mod run;
pub mod signs;
pub mod sim;
pub mod view;
pub mod wire;
