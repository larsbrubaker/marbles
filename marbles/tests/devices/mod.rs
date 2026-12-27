//! Friends' devices for tests: gfg-net's, with real sessions at every end.
#![allow(dead_code)] // each test file uses its own share of it

use gfg_net::kit::devices::Devices;
use glam::Vec2;
use marbles::mode::Mode;
use marbles::run::{Action, Session};

/// A hand as the screen has it.
pub type Shown = (Vec2, bool);
pub type Game = Devices<Session, Shown>;

/// The host, 0, in the lobby with these friends.
pub fn game(friends: &[usize]) -> Game {
    let mut host = Session::new();
    host.mode = Mode::Knockout;
    let mut game = Devices::new(host, friends, |s: &mut Session, hand: Shown| {
        let color = s.net.online;
        if let Some(own) = s.seats.get_mut(s.me).filter(|s| Some(s.color) == color) {
            own.hand = hand;
        }
    });
    // Its cameras and words too: a result has to have been up a while.
    game.step = |session| drop(session.step());
    game
}

pub fn play(game: &mut Game, mode: Mode) {
    game.host.act(Action::Mode(mode));
    game.run(40, |_, _| still());
    game.host.act(Action::Go);
}

pub fn still() -> (Vec2, bool) {
    (Vec2::ZERO, false)
}

/// Somebody who changes their mind three times a second.
pub fn wild(color: usize, now: u32) -> (Vec2, bool) {
    let n = (now / 20 + color as u32 * 977).wrapping_mul(2_654_435_761);
    let axis = |shift: u32| ((n >> shift) & 0xFF) as f32 / 127.5 - 1.0;
    (
        Vec2::new(axis(24), axis(16)).clamp_length_max(1.0),
        n >> 13 & 3 == 0,
    )
}
