//! Marbles, the game: glass marbles raced over a toy-box course. One player with their own hands
//! today (more when a tool plays them) and no network, but the simulation already runs the way a
//! multiplayer game needs: in numbered ticks fed by small whole-number commands (`sim`), so the
//! same commands give the same run on every machine.
//!
//! - `course`: Timber Run, as data: roads, rails, pegs, the hammer, checkpoints, the finish.
//! - `sim`: the marble on the course, one tick at a time.
//! - `bench`: what saving, restoring and replaying the simulation costs on this device.
//! - `hands`: tilt, stick, swipe, keys and gamepad, each turned into the same push and button.
//! - `run`: the session around the simulation: choosing, playing, finishing, best times; a seat
//!   for each player.
//! - `look`: the 3D picture of a run. `signs`: the solid lettering and buttons over it. `hud`:
//!   where the buttons are, and the small print. `pad`: a phone as the controller. `view`: the
//!   widget, and which of these a screen shows.

pub mod bench;
pub mod course;
pub mod hands;
mod hud;
pub mod look;
pub mod pad;
pub mod run;
pub mod signs;
pub mod sim;
pub mod view;
