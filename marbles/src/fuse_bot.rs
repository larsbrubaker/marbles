//! Someone to play Short Fuse against: lit, it runs down the nearest other; not lit, it keeps out
//! of the lit one's reach without backing itself into the rim. Like every bot it sees only the
//! simulation and errs as people do.

use glam::Vec2;

use crate::arena;
use crate::sim::{Command, Sim};

/// Eight ways to run: written out, so every machine has the same.
const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
const WAYS: [Vec2; 8] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(D, D),
    Vec2::new(0.0, 1.0),
    Vec2::new(-D, D),
    Vec2::new(-1.0, 0.0),
    Vec2::new(-D, -D),
    Vec2::new(0.0, -1.0),
    Vec2::new(D, -D),
];
/// How far off the lit one must be to be no worry, metres.
const EASY: f32 = 4.5;

fn holds(sim: &Sim, at: Vec2) -> bool {
    arena::under(at).is_some_and(|t| sim.tile_left(t) > 60)
}

pub fn command(sim: &Sim, who: usize) -> Command {
    let state = sim.state(who);
    if state.falling() {
        return Command::default();
    }
    let place = |i: usize| (sim.marble(i).at + sim.velocity(i) * 0.25).truncate();
    let (at, v) = (sim.marble(who).at.truncate(), sim.velocity(who).truncate());
    // Whatever else, not over an edge.
    if !holds(sim, at + v * 0.4) {
        return Command::new((-at - v * 0.5).normalize_or_zero(), false);
    }
    // Each has its own idea of things, which changes with the seconds.
    let whim = ((state.tick / 50) as usize * 5 + who * 3) % 8;
    if sim.is_lit(who) {
        let others = (0..sim.players()).filter(|o| *o != who && !sim.state(*o).falling());
        let from = sim.lit().and_then(|l| l.from);
        let far = |o: usize| place(o).distance(at) + if from == Some(o) { 2.0 } else { 0.0 };
        let Some(prey) = others.min_by(|a, b| far(*a).total_cmp(&far(*b))) else {
            return Command::default();
        };
        let way = (place(prey) - at).normalize_or_zero();
        // A burst for the last of the way, now and then.
        let near = place(prey).distance(at) < 2.6;
        let beat = (state.tick + who as u32 * 37) % 110 < 10;
        if near && ((state.wind > 0 && state.wind < 20) || (state.wind == 0 && beat)) {
            return Command::new(way, true);
        }
        return Command::new(way * 0.86, false);
    }
    let danger = sim.lit().map(|l| place(l.who));
    let Some(danger) = danger.filter(|d| d.distance(at) < EASY) else {
        // Nothing to fear: about, near the middle.
        let to = WAYS[whim] * 2.4 - at;
        return Command::new(to.clamp_length_max(1.0) * 0.4, false);
    };
    let worth = |way: Vec2| {
        let to = at + way * 1.6;
        let edge = if holds(sim, at + way * 2.2) { 0.0 } else { 3.0 };
        let crowd = (0..sim.players())
            .filter(|o| *o != who && !sim.state(*o).falling())
            .map(|o| (1.2 - place(o).distance(to)).max(0.0))
            .sum::<f32>();
        to.distance(danger) - edge - crowd - 0.25 * to.length()
            + if way == WAYS[whim] { 0.5 } else { 0.0 }
    };
    let best = (WAYS.into_iter()).max_by(|a, b| worth(*a).total_cmp(&worth(*b)));
    Command::new(best.unwrap_or(Vec2::X) * 0.86, false)
}
