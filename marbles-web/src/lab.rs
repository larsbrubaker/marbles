//! Measuring on a phone: `?lab=timberrun&share=0.6&maps=1024,512&taps=5,5&clear=1` plays that game
//! by itself, drawn that well; what is left out is as the device would have it. `full` draws as a
//! computer does, and `lab=pad` is a phone that is someone's controller. Only built with the `lab` feature.

use std::cell::Cell;

use gfg_toy::Quality;
use glam::Vec3;
use marbles::controller::Controller;
use marbles::hands::Steer;
use marbles::mode::Mode;
use marbles::run::{Action, Session};
use marbles::view::State;

thread_local! {
    /// Frames drawn, once a game was asked for.
    static FRAMES: Cell<Option<u32>> = const { Cell::new(None) };
}

pub fn set(state: &mut State, search: &str) {
    let asked = |name: &str| {
        let pairs = search.trim_start_matches('?').split('&');
        let mut of = pairs.map(|p| p.split_once('=').unwrap_or((p, "")));
        of.find(|(k, _)| *k == name).map(|(_, v)| v)
    };
    let two = |name| -> Option<(u32, u32)> {
        let (a, b) = asked(name)?.split_once(',')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    };
    let Some(game) = asked("lab") else {
        return;
    };
    if game == "pad" {
        // No game answers there, so it is a player's pad with nobody's marble.
        state.controller = Controller::join("https://localhost:1", "LAB234");
        if let Some(c) = &mut state.controller {
            c.act(Action::Pick(Steer::Stick));
        }
    }
    let named = |m: &Mode| m.name().replace(' ', "").eq_ignore_ascii_case(game);
    let mode = (0..).map_while(Mode::of).find(named).unwrap_or_default();
    let players = asked("players").and_then(|p| p.parse().ok()).unwrap_or(1);
    let mut session = Session::with(players);
    session.act(Action::Mode(mode));
    session.act(Action::Pick(Steer::Stick));
    state.session = session;
    if asked("full").is_some() {
        state.quality = Quality::FULL;
        state.pace = None;
    }
    if let Some(share) = asked("share").and_then(|s| s.parse().ok()) {
        state.quality.share = share;
        state.pace = None;
    }
    state.quality.maps = two("maps").unwrap_or(state.quality.maps);
    state.quality.taps = two("taps").unwrap_or(state.quality.taps);
    if let Some(clear) = asked("clear") {
        state.quality.clear = clear == "1";
    }
    FRAMES.set(Some(0));
}

/// Down a course from checkpoint to checkpoint, a second at each, as nobody could steer; in an
/// arena a circle.
pub fn drive(state: &mut State) {
    let Some(frame) = FRAMES.get() else {
        return;
    };
    FRAMES.set(Some(frame + 1));
    let session = &mut state.session;
    if let Some(course) = session.mode.course().filter(|_| frame % 60 == 0) {
        let points = &course.checkpoints;
        let at = points[(frame / 60) as usize % points.len()].at;
        for who in 0..session.seats.len() {
            let beside = Vec3::new(0.0, who as f32 * 0.6, 0.6);
            session.place(who, at + beside, Vec3::X * 0.5);
        }
    }
}
