//! Someone to play against when you are the only one here: a marble that hunts the nearest other,
//! winds up when it is close, and keeps off what is about to fall. It sees only the simulation
//! and answers with a command like any hand's, so a game with bots runs the same everywhere. It
//! errs as people do: it rolls a little slower than it could and can burst straight off the edge.

use glam::Vec2;

use crate::arena;
use crate::sim::{Command, Sim};

/// How far off it starts to wind up, metres.
const NEAR: f32 = 3.2;
/// How hard it pushes when it is only chasing.
const CHASE: f32 = 0.72;

pub fn command(sim: &Sim, who: usize) -> Command {
    let (at, v) = (sim.marble(who).at.truncate(), sim.velocity(who).truncate());
    let state = sim.state(who);
    if state.falling() {
        return Command::default();
    }
    let home = (-at).normalize_or_zero();
    // The floor where it will be shortly must be there, and stay a while.
    let safe = |p: Vec2| arena::under(p).is_some_and(|t| sim.tile_left(t) > 70);
    if !safe(at + v * 0.5) || !safe(at) {
        return Command::new(home, false);
    }
    let others = (0..sim.players()).filter(|o| *o != who && !sim.state(*o).falling());
    let place = |o: usize| (sim.marble(o).at + sim.velocity(o) * 0.25).truncate();
    let far = |o: &usize| place(*o).distance(at);
    let Some(prey) = others.min_by(|a, b| far(a).total_cmp(&far(b))) else {
        return Command::new(home * 0.5, false);
    };
    let way = (place(prey) - at).normalize_or_zero();
    let near = far(&prey) < NEAR;
    // Each winds up on its own beat and for its own while.
    let beat = (state.tick + who as u32 * 37) % 130 < 12;
    let full = 22 + (who as u32 % 4) * 5;
    let winding = state.wind > 0 && state.wind < full;
    if near && (winding || (state.wind == 0 && beat)) {
        return Command::new(way, true);
    }
    // Between bursts it chases, leaning toward the middle.
    let push = if state.wind > 0 {
        way
    } else {
        (way + home * at.length() * 0.12) * CHASE
    };
    Command::new(push, false)
}
