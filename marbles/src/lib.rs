//! Marbles, the game: glass marbles raced over a toy-box course, by one player with their own
//! hands or by up to eight in a room, a phone each, on one big screen. The simulation runs in
//! numbered ticks fed by small whole-number commands (`sim`), so the same commands give the same
//! run on every machine.
//!
//! - `course`: what a course is, as data; `courses`: each of them; `course_look`: drawn, and `course_set`:
//!   as much of that as is near.
//!   `toys`: what moves on them, in the physics.
//! - `sim`: the marble on the course (`roads`: its surface in the physics; `physics`: what everything in it is made with) or in the arena, one tick at a
//!   time; `rolling`: how a marble answers its player; `knocks`: what meeting does; `saved`: a tick to go back to.
//! - `arena`: the Knockout floor, as data; `floor`: the same in the physics; `arena_look`: drawn.
//! - `knockout`: a match, round by round. `bot`: who one player alone plays it with.
//!   `scoreboard`: the points and words over it.
//! - `pitch`: where two teams play, as data and in the physics; `pitch_rules`: Core Heist and
//!   Marble Football on it; `pitch_look`: drawn. `teams`: a match of either. `team_bot`: who fills
//!   the teams up.
//! - `gremlin`: what a player who is out steers, and its tricks.
//! - `power`: the tokens that make a marble steel, rubber, ghost or magnet for a while;
//!   `power_look`: drawn.
//! - `bench`: what saving, restoring and replaying the simulation costs on this device.
//! - `hands`: tilt, stick, swipe, keys and gamepad, each turned into the same push and button.
//! - `run`: the session around the simulation: choosing, playing, finishing; a seat for
//!   each player. `told`: what it makes of each thing that happens, for `heard`: the ear and the hand. `record`: how often each game was played here, and the best times.
//! - `ghost`: a lone player's best run of a course, to race against.
//! - `party`: phones as controllers, the big screen's end; `controller`: the phone's; `wire`: what
//!   they say to each other. `lobby`: the big screen while they gather; `timing`: how late it is.
//! - `pack`: a race of five or more on one picture, which leaves nobody behind.
//! - `hill`: what The Big One is pushed up; `climb`: the ball, its bridges and what rolls down at it;
//!   `climb_look` draws them.
//! - `net`: a game with friends, each on their own screen, as gfg-net has it: that has the room
//!   they meet in (`online`), what they tell each other, and going on without the host. `ticking`: a session's frames and ticks.
//! - `night`: party night, five rounds of different games; `night_look`: its big screen.
//! - `level`: a long course written as a list of pieces; `levels`: all of them.
//! - `music`: a tune for each world, as text.
//! - `mode`: the games there are. `picker`: the board every game is picked from.
//! - `look`: the 3D picture of a run. `signs`: the solid lettering and buttons over it. `hud`:
//!   where the buttons are, and the small print. `pad`: a phone as the controller. `view`: the
//!   widget, and which of these a screen shows.

pub use gfg_net::online;

pub mod arena;
mod arena_look;
pub mod bench;
pub mod bot;
pub mod climb;
mod climb_look;
pub mod controller;
pub mod course;
mod course_look;
mod course_set;
pub mod courses;
mod floor;
pub mod fuse;
mod fuse_bot;
pub mod ghost;
pub mod gremlin;
pub mod hands;
pub mod heard;
pub mod hill;
mod hud;
pub mod knockout;
mod knocks;
pub mod level;
pub mod levels;
mod lobby;
pub mod look;
pub mod mode;
pub mod music;
pub mod net;
pub mod night;
mod night_look;
pub mod pack;
pub mod pad;
pub mod paint;
mod painting;
pub mod party;
mod physics;
pub mod picker;
pub mod pitch;
mod pitch_look;
mod pitch_rules;
pub mod power;
mod power_look;
pub mod record;
mod roads;
mod rolling;
pub mod run;
mod saved;
mod scoreboard;
pub mod signs;
pub mod sim;
pub mod state;
pub mod steel;
mod steel_look;
mod team_bot;
pub mod teams;
pub mod tether;
mod ticking;
pub mod timing;
mod together;
mod told;
mod toys;
pub mod view;
pub(crate) mod windup;
mod windup_look;
pub mod wire;
